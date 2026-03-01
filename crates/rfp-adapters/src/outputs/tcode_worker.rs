//! TCode outputs own their transport and sampling state on an I/O thread.

use std::{
    cell::Cell,
    collections::HashMap,
    io,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    task::{Wake, Waker},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use rfp_core::{
    axis::AxisId,
    number::culture::NumberSymbols,
    output::{
        FixedOutputSettings, PolledMotion,
        stats::{FixedUpdateStats, PolledUpdateStats},
    },
    script::ScriptFormat,
    tcode::{TCode, input::Gesture},
};
use tokio::{runtime::Handle, sync::watch};

use crate::{
    outputs::{
        pipe_output::PipeOutputConnection,
        recording::RecordingSession,
        serial::{
            BlockingSerialConnection, FixedSerialError, FixedSerialSession, FlowControl,
            SerialError, SerialSettings,
        },
        stream_output::OutputStream,
        tcode_device::{DeviceInfo, DeviceRequest, STOP_RETRY},
        tcode_ramp::TimedRamp,
        tcode_session::{PolledReadiness, SessionError, TCodeSession, TCodeTransport},
        tcp_output::TcpOutputConnection,
        udp::{UdpConnection, UdpTransport},
        websocket_output::{BlockingWebSocket, WebSocketOutputConnection},
    },
    playback::{PolledEvent, PolledEvents},
};

/// Presentation interval for connected statistics. Counters are shown only in
/// settings popups, so per-write publication would only add redraws.
const STATUS_INTERVAL: Duration = Duration::from_millis(250);
/// How often a waiting fixed update looks for a pause or resume, so `DSTOP`
/// follows promptly even at a long update interval.
const PLAYBACK_POLL_INTERVAL: Duration = Duration::from_millis(10);

#[derive(Clone, Copy, Debug)]
pub struct OutputPacing {
    pub interval: Duration,
    pub precise: bool,
}

impl Default for OutputPacing {
    fn default() -> Self {
        Self {
            interval: Duration::from_millis(10),
            // Final-version defaults enable precise sleep for new outputs.
            precise: true,
        }
    }
}

impl OutputPacing {
    fn delay(self, body: Duration) -> Duration {
        let remaining = self.interval.saturating_sub(body);
        if self.precise {
            remaining
        } else {
            // The original standard sleep waits at least 1 ms. Windows rounds
            // it up to the timer tick, so whole-millisecond truncation would
            // run faster than the configured rate on Linux.
            remaining.max(Duration::from_millis(1))
        }
    }
}

/// Live properties and synchronous gesture publication. Implementors must
/// release settings locks before publishing to observers that can edit them.
pub trait FixedOutputState {
    type Error: std::error::Error;

    fn value(&self, axis: AxisId) -> Result<f64, Self::Error>;
    fn range(&self, axis: AxisId) -> (f64, f64);
    fn enabled(&self, axis: AxisId) -> bool;
    fn publish(&self, gesture: Gesture<'_>) -> Result<(), Self::Error>;
    fn parse_input_integer(&self, text: &str) -> Result<i32, Self::Error>;
    fn update_settings(&self) -> FixedOutputSettings;
    /// Share the worker's ambient symbols without a per-frame allocation.
    fn output_symbols(&self) -> Arc<NumberSymbols>;

    /// Media playback state, used to stop the device when it pauses.
    fn playing(&self) -> bool {
        true
    }
    /// Send `DSTOP` when playback pauses, freezing every axis in place.
    fn stop_on_pause(&self) -> bool {
        false
    }
    /// Whether the user stopped everything. The worker then stops sending
    /// motion and closes, stopping the device.
    fn halted(&self) -> bool {
        false
    }
    /// Send `DSTOP` as the output closes: when stopping on pause, or when
    /// the user stopped everything.
    fn stop_on_close(&self) -> bool {
        self.halted() || self.stop_on_pause()
    }
    /// The axis's value while it moves to its home position, the only
    /// motion a stopped device receives. Both come from one playback state,
    /// so a value from a seek is never taken for homing.
    fn homing(&self, _axis: AxisId) -> Option<f64> {
        None
    }
    /// A device command the user requested since the last call.
    fn take_device_request(&self) -> Option<DeviceRequest> {
        None
    }
    /// Publish what the device reported about itself.
    fn publish_device(&self, _info: &DeviceInfo) {}
}

pub trait OutputWorkerState: FixedOutputState + Send + Sync + 'static {
    /// Complete the motion owner's soft-start reset before the first sample.
    fn synchronize(&self) -> Result<(), Self::Error>;
    fn pacing(&self) -> OutputPacing;
}

pub trait PolledOutputState: OutputWorkerState {
    fn additional_duration_ms(&self) -> f64;
    fn use_cubic_moves(&self) -> bool;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OutputWorkerStatus {
    Connecting,
    Connected {
        bytes: u64,
        updates: u64,
        rate: i32,
        jitter: i32,
        polled_error_centi_ms: Option<i32>,
    },
    Disconnected,
    Failed(Arc<str>),
}

#[derive(Debug)]
pub struct OutputWorker {
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<WorkerExit>>,
    status: watch::Receiver<OutputWorkerStatus>,
}

#[derive(Debug)]
struct WorkerExit {
    opened: bool,
    result: Result<(), Arc<str>>,
}

impl OutputWorker {
    pub fn start<S: OutputWorkerState>(
        settings: SerialSettings,
        axes: Vec<(AxisId, f64)>,
        encoder: TCode,
        state: Arc<S>,
    ) -> io::Result<Self> {
        Self::spawn("rfp-serial", move |worker| {
            let connection =
                match BlockingSerialConnection::open_with_stop(&settings, worker.stop.clone()) {
                    Ok(connection) => connection,
                    Err(SerialError::Stopped) => return Ok(()),
                    Err(error) => return Err(error.to_string()),
                };
            if !worker.connected() {
                return Ok(());
            }
            state.synchronize().map_err(|e| e.to_string())?;
            let session =
                FixedSerialSession::new(connection, axes, encoder).map_err(|e| e.to_string())?;
            worker.run(
                state.as_ref(),
                session,
                |session| session.check_connected().map_err(|e| e.to_string()),
                |session, elapsed| serial_write_result(session.update(elapsed, state.as_ref())),
                |mut session| {
                    session.stop_on_close(state.as_ref());
                    Ok(())
                },
            )
        })
    }

    pub fn start_udp<S: OutputWorkerState>(
        connection: UdpConnection,
        axes: Vec<(AxisId, f64)>,
        encoder: TCode,
        state: Arc<S>,
    ) -> io::Result<Self> {
        let transport = UdpTransport::new(connection);
        Self::start_fixed("rfp-udp", transport, axes, encoder, state)
    }

    pub fn start_polled_serial<S: PolledOutputState>(
        settings: SerialSettings,
        axes: Vec<(AxisId, f64)>,
        encoder: TCode,
        state: Arc<S>,
        mut events: PolledEvents,
    ) -> io::Result<Self> {
        Self::spawn("rfp-serial-polled", move |worker| {
            let connection =
                match BlockingSerialConnection::open_with_stop(&settings, worker.stop.clone()) {
                    Ok(connection) => connection,
                    Err(SerialError::Stopped) => return Ok(()),
                    Err(error) => return Err(error.to_string()),
                };
            if !worker.connected() {
                return Ok(());
            }
            state.synchronize().map_err(|error| error.to_string())?;
            events.discard_pending();
            let mut session = FixedSerialSession::new(connection, axes.iter().copied(), encoder)
                .map_err(|error| error.to_string())?;
            // A paused UART can hold bytes the OS already accepted. With
            // flow control there is no finite arrival bound for cubic origins.
            if state.use_cubic_moves()
                && settings.flow_control == FlowControl::None
                && !settings.combined_flow_control
            {
                session.request_tcode_version();
            }
            let result = worker.run_polled(&mut session, &axes, events, state.as_ref());
            session.stop_on_close(state.as_ref());
            result
        })
    }

    pub fn start_polled_udp<S: PolledOutputState>(
        connection: UdpConnection,
        axes: Vec<(AxisId, f64)>,
        encoder: TCode,
        state: Arc<S>,
        events: PolledEvents,
    ) -> io::Result<Self> {
        let transport = UdpTransport::new(connection);
        Self::start_polled("rfp-udp-polled", transport, axes, encoder, state, events)
    }

    pub fn start_recording<S: OutputWorkerState>(
        directory: PathBuf,
        format: ScriptFormat,
        axes: Vec<(AxisId, f64)>,
        state: Arc<S>,
    ) -> io::Result<Self> {
        Self::spawn("rfp-file", move |worker| {
            if worker.stop.load(Ordering::Acquire) {
                return Ok(());
            }
            let basename = jiff::ZonedDateTime::now()
                .strftime("RustyFunPlayer_%Y%m%dT%H%M%S")
                .to_string();
            let recording =
                RecordingSession::open(&directory, &basename, format, axes, state.as_ref())
                    .map_err(|error| error.to_string())?;
            worker.connected();
            worker.run(
                state.as_ref(),
                recording,
                |_| Ok(()),
                |recording, elapsed| {
                    recording
                        .update(elapsed, state.as_ref())
                        .map(|()| 0)
                        .map_err(|error| error.to_string())
                },
                |recording| recording.finish().map_err(|error| error.to_string()),
            )
        })
    }

    pub fn start_tcp<S: OutputWorkerState>(
        connection: TcpOutputConnection,
        axes: Vec<(AxisId, f64)>,
        encoder: TCode,
        state: Arc<S>,
    ) -> io::Result<Self> {
        let transport = OutputStream::Tcp(connection);
        Self::start_fixed("rfp-tcp", transport, axes, encoder, state)
    }

    pub fn start_pipe<S: OutputWorkerState>(
        connection: PipeOutputConnection,
        axes: Vec<(AxisId, f64)>,
        encoder: TCode,
        state: Arc<S>,
    ) -> io::Result<Self> {
        let transport = OutputStream::Pipe(connection);
        Self::start_fixed("rfp-pipe", transport, axes, encoder, state)
    }

    pub fn start_polled_tcp<S: PolledOutputState>(
        connection: TcpOutputConnection,
        axes: Vec<(AxisId, f64)>,
        encoder: TCode,
        state: Arc<S>,
        events: PolledEvents,
    ) -> io::Result<Self> {
        let transport = OutputStream::Tcp(connection);
        Self::start_polled("rfp-tcp-polled", transport, axes, encoder, state, events)
    }

    pub fn start_polled_pipe<S: PolledOutputState>(
        connection: PipeOutputConnection,
        axes: Vec<(AxisId, f64)>,
        encoder: TCode,
        state: Arc<S>,
        events: PolledEvents,
    ) -> io::Result<Self> {
        let transport = OutputStream::Pipe(connection);
        Self::start_polled("rfp-pipe-polled", transport, axes, encoder, state, events)
    }

    pub fn start_websocket<S: OutputWorkerState>(
        connection: WebSocketOutputConnection,
        axes: Vec<(AxisId, f64)>,
        encoder: TCode,
        state: Arc<S>,
        runtime: Handle,
    ) -> io::Result<Self> {
        let transport = BlockingWebSocket::new(connection, runtime);
        Self::start_fixed("rfp-websocket", transport, axes, encoder, state)
    }

    pub fn start_polled_websocket<S: PolledOutputState>(
        connection: WebSocketOutputConnection,
        axes: Vec<(AxisId, f64)>,
        encoder: TCode,
        state: Arc<S>,
        runtime: Handle,
        events: PolledEvents,
    ) -> io::Result<Self> {
        let transport = BlockingWebSocket::new(connection, runtime);
        Self::start_polled(
            "rfp-websocket-polled",
            transport,
            axes,
            encoder,
            state,
            events,
        )
    }

    fn start_fixed<S: OutputWorkerState, T: TCodeTransport + Send + 'static>(
        name: &str,
        transport: T,
        axes: Vec<(AxisId, f64)>,
        encoder: TCode,
        state: Arc<S>,
    ) -> io::Result<Self> {
        Self::spawn(name, move |worker| {
            let Some(session) = worker.open(transport, axes, encoder, state.as_ref(), || {})?
            else {
                return Ok(());
            };
            let stop = worker.stop;
            worker.run(
                state.as_ref(),
                session,
                |_| Ok(()),
                |session, elapsed| match session.update(elapsed, state.as_ref()) {
                    Ok(bytes) => Ok(bytes),
                    // An orderly peer close ends the worker without an error.
                    Err(SessionError::Transport(error)) if T::is_closed(&error) => {
                        stop.store(true, Ordering::Release);
                        Ok(0)
                    }
                    Err(error) => Err(error.to_string()),
                },
                |mut session| {
                    session.stop_on_close(state.as_ref());
                    session.finish().map_err(|error| error.to_string())
                },
            )
        })
    }

    fn start_polled<S: PolledOutputState, T: TCodeTransport + Send + 'static>(
        name: &str,
        transport: T,
        axes: Vec<(AxisId, f64)>,
        encoder: TCode,
        state: Arc<S>,
        mut events: PolledEvents,
    ) -> io::Result<Self> {
        Self::spawn(name, move |worker| {
            let opened = worker.open(
                transport,
                axes.iter().copied(),
                encoder,
                state.as_ref(),
                || events.discard_pending(),
            )?;
            let Some(mut session) = opened else {
                return Ok(());
            };
            if state.use_cubic_moves() {
                session.negotiate();
            }
            let result = worker.run_polled(&mut session, &axes, events, state.as_ref());
            session.stop_on_close(state.as_ref());
            result.and(session.finish().map_err(|error| error.to_string()))
        })
    }

    fn spawn(
        name: &str,
        run: impl FnOnce(WorkerControl<'_>) -> Result<(), String> + Send + 'static,
    ) -> io::Result<Self> {
        let stop = Arc::new(AtomicBool::new(false));
        let cancel = stop.clone();
        let (sender, status) = watch::channel(OutputWorkerStatus::Connecting);
        let worker = thread::Builder::new().name(name.into()).spawn(move || {
            let opened = Cell::new(false);
            let result = run(WorkerControl {
                stop: &cancel,
                status: &sender,
                opened: &opened,
            })
            .map_err(Arc::<str>::from);
            sender.send_replace(match &result {
                Ok(()) => OutputWorkerStatus::Disconnected,
                Err(error) => OutputWorkerStatus::Failed(error.clone()),
            });
            WorkerExit {
                opened: opened.get(),
                result,
            }
        })?;
        Ok(Self {
            stop,
            worker: Some(worker),
            status,
        })
    }

    pub fn subscribe(&self) -> watch::Receiver<OutputWorkerStatus> {
        self.status.clone()
    }

    /// Call on a shutdown/I/O task, outside GPUI and the motion worker.
    /// Serial finishes an already started line within a bounded grace period.
    pub fn shutdown(mut self) -> io::Result<()> {
        self.join(true)
    }

    /// Serial auto-connect treats only opening failures as unsuccessful scans.
    pub fn shutdown_after_auto_connect(mut self) -> io::Result<()> {
        self.join(false)
    }

    pub fn request_stop(&self) {
        self.stop.store(true, Ordering::Release);
        if let Some(worker) = &self.worker {
            worker.thread().unpark();
        }
    }

    fn join(&mut self, report_open_failure: bool) -> io::Result<()> {
        self.request_stop();
        if let Some(worker) = self.worker.take() {
            let exit = worker
                .join()
                .map_err(|_| io::Error::other("Output worker panicked"))?;
            if report_open_failure || exit.opened {
                exit.result
                    .map_err(|error| io::Error::other(error.to_string()))?;
            }
        }
        Ok(())
    }
}

impl Drop for OutputWorker {
    fn drop(&mut self) {
        // Last-resort ownership guarantee: never detach a device-writing thread.
        let _ = self.join(true);
    }
}

struct WorkerControl<'a> {
    stop: &'a Arc<AtomicBool>,
    status: &'a watch::Sender<OutputWorkerStatus>,
    opened: &'a Cell<bool>,
}

struct OutputWake(thread::Thread);

/// Coalesces presented polled statistics to [`STATUS_INTERVAL`]. The first
/// update is published at once; later ones wait for the interval or a flush.
#[derive(Debug, Default)]
struct StatusCoalescer {
    published: Option<Instant>,
    unpublished: bool,
}

impl StatusCoalescer {
    /// Records an update made at `now`; true when it must be published.
    fn update(&mut self, now: Instant) -> bool {
        let due = self.due(now);
        self.mark(now, due);
        due
    }

    /// True when held counts are due while the worker is idle.
    fn flush(&mut self, now: Instant) -> bool {
        let due = self.unpublished && self.due(now);
        if due {
            self.mark(now, true);
        }
        due
    }

    /// True when the loop ended with counts that were never published.
    fn finish(self) -> bool {
        self.unpublished
    }

    fn due(&self, now: Instant) -> bool {
        self.published
            .is_none_or(|published| now.saturating_duration_since(published) >= STATUS_INTERVAL)
    }

    fn mark(&mut self, now: Instant, published: bool) {
        if published {
            self.published = Some(now);
        }
        self.unpublished = !published;
    }
}

/// Per-event writes of a polled worker.
trait PolledDestination {
    fn ready<S: PolledOutputState>(&mut self, state: &S) -> Result<PolledReadiness, String>;

    /// Write due device commands. Returns when a `DSTOP` that stopped the
    /// device began to be written.
    fn service<S: PolledOutputState>(&mut self, state: &S) -> Result<Option<Instant>, String>;

    /// Hold a stopped axis's ramp at its position bounds.
    fn freeze(&self, _ramp: &mut Option<TimedRamp>, _stopped: Instant) {}

    /// Whether a `DSTOP` awaits its answer. Motion waits meanwhile, so a
    /// resend cannot cut a move short.
    fn stop_pending(&self) -> bool;

    fn write<S: PolledOutputState>(
        &mut self,
        event: PolledEvent,
        motion: PolledMotion,
        ramp: &mut Option<TimedRamp>,
        state: &S,
        is_current: impl Fn() -> bool,
    ) -> Result<usize, String>;
}

impl PolledDestination for FixedSerialSession {
    fn ready<S: PolledOutputState>(&mut self, state: &S) -> Result<PolledReadiness, String> {
        self.check_connected().map_err(|error| error.to_string())?;
        match self.read_input(state) {
            Ok(()) => {}
            Err(FixedSerialError::Serial(SerialError::Stopped)) => {
                return Ok(PolledReadiness::Closed);
            }
            Err(error) => return Err(error.to_string()),
        }
        Ok(self
            .tempest_v04()
            .map_or(PolledReadiness::Pending, |cubic| PolledReadiness::Ready {
                motion: if cubic {
                    PolledMotion::Gradient
                } else {
                    PolledMotion::Linear
                },
            }))
    }

    fn service<S: PolledOutputState>(&mut self, state: &S) -> Result<Option<Instant>, String> {
        match self.service_device(state) {
            Err(SerialError::Stopped) => Ok(None),
            result => result.map_err(|error| error.to_string()),
        }
    }

    fn freeze(&self, ramp: &mut Option<TimedRamp>, stopped: Instant) {
        self.freeze_ramp(ramp, stopped);
    }

    fn stop_pending(&self) -> bool {
        self.device_stop_pending()
    }

    fn write<S: PolledOutputState>(
        &mut self,
        event: PolledEvent,
        motion: PolledMotion,
        ramp: &mut Option<TimedRamp>,
        state: &S,
        is_current: impl Fn() -> bool,
    ) -> Result<usize, String> {
        serial_write_result(self.write_event(event, motion, ramp, state, is_current))
    }
}

/// Unconfirmed transports ignore commanded origins and ramps.
impl<T: TCodeTransport> PolledDestination for TCodeSession<T> {
    fn ready<S: PolledOutputState>(&mut self, state: &S) -> Result<PolledReadiness, String> {
        let readiness = self.poll_ready(state)?;
        if !matches!(readiness, PolledReadiness::Ready { .. }) {
            return Ok(readiness);
        }
        self.receive_replies(state);
        Ok(self
            .motion()
            .map_or(PolledReadiness::Pending, |motion| PolledReadiness::Ready {
                motion,
            }))
    }

    fn service<S: PolledOutputState>(&mut self, state: &S) -> Result<Option<Instant>, String> {
        match self.service_device(state) {
            Err(SessionError::Transport(error)) if T::is_closed(&error) => Ok(None),
            result => result.map_err(|error| error.to_string()),
        }
    }

    fn stop_pending(&self) -> bool {
        self.device_stop_pending()
    }

    fn write<S: PolledOutputState>(
        &mut self,
        event: PolledEvent,
        motion: PolledMotion,
        _ramp: &mut Option<TimedRamp>,
        state: &S,
        is_current: impl Fn() -> bool,
    ) -> Result<usize, String> {
        self.write_event(event, motion, state, is_current)
            .map_err(|error| error.to_string())
    }
}

fn serial_write_result<E: std::error::Error>(
    result: Result<usize, FixedSerialError<E>>,
) -> Result<usize, String> {
    match result {
        Err(FixedSerialError::Serial(SerialError::Stopped)) => Ok(0),
        result => result.map_err(|error| error.to_string()),
    }
}

#[derive(Debug, Default)]
struct PolledAxisState {
    previous_event: Option<Instant>,
    ramp: Option<TimedRamp>,
}

impl Wake for OutputWake {
    fn wake(self: Arc<Self>) {
        self.0.unpark();
    }

    fn wake_by_ref(self: &Arc<Self>) {
        self.0.unpark();
    }
}

impl WorkerControl<'_> {
    fn connected(&self) -> bool {
        if self.stop.load(Ordering::Acquire) {
            return false;
        }
        self.opened.set(true);
        self.status.send_replace(OutputWorkerStatus::Connected {
            bytes: 0,
            updates: 0,
            rate: 0,
            jitter: 0,
            polled_error_centi_ms: None,
        });
        true
    }

    /// Announce the connection, synchronize motion, run `prepare` and build
    /// the session. `None` means the worker stopped before connecting.
    fn open<S: OutputWorkerState, T: TCodeTransport>(
        &self,
        transport: T,
        axes: impl IntoIterator<Item = (AxisId, f64)>,
        encoder: TCode,
        state: &S,
        prepare: impl FnOnce(),
    ) -> Result<Option<TCodeSession<T>>, String> {
        let build = |transport| {
            TCodeSession::new(transport, axes, encoder).map_err(|error| error.to_string())
        };
        if !T::VALIDATE_BEFORE_CONNECTING {
            if !self.connected() {
                return Ok(None);
            }
            state.synchronize().map_err(|error| error.to_string())?;
            prepare();
            return build(transport).map(Some);
        }
        let session = build(transport)?;
        if !self.connected() {
            session.finish().map_err(|error| error.to_string())?;
            return Ok(None);
        }
        if let Err(error) = state.synchronize() {
            let _ = session.finish();
            return Err(error.to_string());
        }
        prepare();
        Ok(Some(session))
    }

    fn run_polled<S: PolledOutputState>(
        self,
        destination: &mut impl PolledDestination,
        axes: &[(AxisId, f64)],
        mut events: PolledEvents,
        state: &S,
    ) -> Result<(), String> {
        let mut stats = PolledUpdateStats::new(axes.iter().map(|&(axis, _)| axis));
        let mut axes_state = axes
            .iter()
            .map(|&(axis, _)| (axis, PolledAxisState::default()))
            .collect::<HashMap<_, _>>();
        let waker = Waker::from(Arc::new(OutputWake(thread::current())));
        let (mut bytes, mut updates) = (0_u64, 0_u64);
        // Statistics are only presented. Publish the first write at once, then
        // coalesce to the fixed loop's status interval; an idle wait flushes
        // the final counts within one wait slice.
        let mut coalescer = StatusCoalescer::default();
        let publish = |bytes, updates, stats: &PolledUpdateStats| {
            self.status.send_replace(OutputWorkerStatus::Connected {
                bytes,
                updates,
                rate: 0,
                jitter: 0,
                polled_error_centi_ms: Some(
                    (stats.average_error_milliseconds() * 100.0).round() as i32
                ),
            });
        };
        while !self.stop.load(Ordering::Acquire) && !state.halted() {
            // Readiness reads the device's replies first, so one that already
            // arrived counts before its request times out.
            let readiness = destination.ready(state)?;
            if let Some(stopped) = destination.service(state)? {
                for (id, axis) in &mut axes_state {
                    if id.as_bytes()[0] == b'V' {
                        // `DSTOP` sets vibration to zero, which no ramp bounds
                        // from its last value: plan the next move from an
                        // unknown origin.
                        axis.ramp = None;
                    } else {
                        destination.freeze(&mut axis.ramp, stopped);
                    }
                }
            }
            // Events stay unread while the output cannot take them, so a wait
            // for events would return at once; a short sleep paces it instead.
            let taking = match readiness {
                PolledReadiness::Closed => break,
                PolledReadiness::Ready { motion } if !destination.stop_pending() => Some(motion),
                _ => None,
            };
            let next = taking.and_then(|motion| events.take().map(|event| (event, motion)));
            let Some((event, motion)) = next else {
                if coalescer.flush(Instant::now()) {
                    publish(bytes, updates, &stats);
                }
                if taking.is_some() {
                    events
                        .wait(&waker, Duration::from_millis(10))
                        .map_err(|_| "Playback stopped; TCode output was stopped".to_owned())?;
                } else {
                    thread::park_timeout(PLAYBACK_POLL_INTERVAL);
                }
                continue;
            };
            if self.stop.load(Ordering::Acquire) || !events.is_current(event) {
                continue;
            }
            // Pausing ends the script move with `DSTOP`; only homing may move a
            // stopped device until playback resumes. Vibration stays silent,
            // since `DSTOP` zeroed it and a homing target above zero would
            // restart it.
            let vibration = event.axis.as_bytes()[0] == b'V';
            if (!event.movement.homing || vibration) && state.stop_on_pause() && !state.playing() {
                continue;
            }
            let now = Instant::now();
            let axis = axes_state
                .get_mut(&event.axis)
                .ok_or_else(|| format!("Unknown TCode output axis {}", event.axis))?;
            let elapsed = axis
                .previous_event
                .replace(now)
                .map_or(0.0, |previous| now.duration_since(previous).as_secs_f64());
            let count = destination.write(event, motion, &mut axis.ramp, state, || {
                !self.stop.load(Ordering::Acquire) && events.is_current(event) && !state.halted()
            })?;
            bytes = bytes.saturating_add(count as u64);
            updates = updates.saturating_add(1);
            stats.update(event.axis, event.movement.duration, elapsed);
            if coalescer.update(now) {
                publish(bytes, updates, &stats);
            }
        }
        if coalescer.finish() {
            publish(bytes, updates, &stats);
        }
        Ok(())
    }

    fn run<S: OutputWorkerState, T>(
        self,
        state: &S,
        mut session: T,
        check: impl Fn(&T) -> Result<(), String>,
        update: impl Fn(&mut T, f64) -> Result<usize, String>,
        finish: impl FnOnce(T) -> Result<(), String>,
    ) -> Result<(), String> {
        let progress = self.update_until_stopped(state, &mut session, check, update);
        let finalized = finish(session);
        progress.and(finalized)
    }

    fn update_until_stopped<S: OutputWorkerState, T>(
        self,
        state: &S,
        session: &mut T,
        check: impl Fn(&T) -> Result<(), String>,
        update: impl Fn(&mut T, f64) -> Result<usize, String>,
    ) -> Result<(), String> {
        let Self { stop, status, .. } = self;
        let mut previous = Instant::now();
        let mut publish = previous;
        let mut stats = FixedUpdateStats::default();
        let (mut bytes, mut updates) = (0_u64, 0_u64);
        // What decides `DSTOP`: stop on pause, and playback while it is on.
        let stop_state = || {
            let stop_on_pause = state.stop_on_pause();
            (stop_on_pause, stop_on_pause && state.playing())
        };
        while !stop.load(Ordering::Acquire) && !state.halted() {
            check(session)?;
            let started = Instant::now();
            let elapsed = started.duration_since(previous).as_secs_f64();
            previous = started;
            // Read before the update, so a change while it runs still ends
            // the wait below.
            let processed = stop_state();
            bytes = bytes.saturating_add(update(session, elapsed)? as u64);
            updates = updates.saturating_add(1);
            let pacing = state.pacing();
            if pacing.interval < Duration::from_millis(1)
                || pacing.interval > Duration::from_secs(1)
            {
                return Err("TCode update interval must be between 1 and 1000 ms".into());
            }
            stats.update(pacing.interval.as_millis() as i32, elapsed);
            if started.duration_since(publish) >= STATUS_INTERVAL {
                status.send_replace(OutputWorkerStatus::Connected {
                    bytes,
                    updates,
                    rate: stats.average_rate(),
                    jitter: stats.jitter(),
                    polled_error_centi_ms: None,
                });
                publish = started;
            }
            let mut delay = pacing.delay(started.elapsed());
            // `DSTOP` must not wait for a long update interval: a change of
            // what decides it ends the wait, and a stopped output updates at
            // least once per retry interval.
            if stop_state() == (true, false) {
                delay = delay.min(STOP_RETRY);
            }
            // No catch-up timer: an overrun begins one next body, never a burst of
            // missed ticks. Unpark makes long configured sleeps promptly cancellable.
            if !stop.load(Ordering::Acquire) && !delay.is_zero() {
                let deadline = Instant::now() + delay;
                while !stop.load(Ordering::Acquire) {
                    let remaining = deadline.saturating_duration_since(Instant::now());
                    if remaining.is_zero() || stop_state() != processed {
                        break;
                    }
                    thread::park_timeout(remaining.min(PLAYBACK_POLL_INTERVAL));
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn polled_statistics_coalesce_and_flush_held_counts() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut coalescer = StatusCoalescer::default();
        assert!(!coalescer.flush(at(0)), "nothing to flush before a write");
        assert!(coalescer.update(at(0)), "the first write publishes at once");
        assert!(!coalescer.update(at(10)));
        assert!(!coalescer.flush(at(249)), "held until the status interval");
        assert!(coalescer.flush(at(250)));
        assert!(!coalescer.flush(at(600)), "a flush publishes once");
        assert!(
            coalescer.update(at(600)),
            "interval elapsed since the flush"
        );
        assert!(!coalescer.update(at(700)));
        assert!(coalescer.finish(), "the loop must publish held counts");

        let mut coalescer = StatusCoalescer::default();
        assert!(coalescer.update(at(0)));
        assert!(!coalescer.finish(), "nothing held after a published write");
    }

    #[test]
    fn explicit_shutdown_returns_the_workers_terminal_error() -> io::Result<()> {
        let worker = OutputWorker::spawn("output-finalization-test", |control| {
            while !control.stop.load(Ordering::Acquire) {
                thread::park();
            }
            Err("recording buffer could not be flushed".into())
        })?;
        let error = worker
            .shutdown()
            .err()
            .ok_or_else(|| io::Error::other("finalization error was lost"))?;
        assert_eq!(error.to_string(), "recording buffer could not be flushed");
        Ok(())
    }

    #[test]
    fn auto_connect_suppresses_only_errors_before_open() -> io::Result<()> {
        let unopened = OutputWorker::spawn("auto-open-missing-test", |_| {
            Err("missing serial port".into())
        })?;
        unopened.shutdown_after_auto_connect()?;

        let (opened, ready) = std::sync::mpsc::channel();
        let worker = OutputWorker::spawn("auto-open-runtime-failure-test", move |control| {
            assert!(control.connected());
            let _ = opened.send(());
            Err("the opened device was lost".into())
        })?;
        ready
            .recv_timeout(Duration::from_secs(1))
            .map_err(io::Error::other)?;
        // Neither observer consumes Connected. Its watch notification can
        // disappear, but the worker's joined result remembers the phase.
        let error = worker
            .shutdown_after_auto_connect()
            .err()
            .ok_or_else(|| io::Error::other("an opened port's failure was suppressed"))?;
        assert_eq!(error.to_string(), "the opened device was lost");
        Ok(())
    }

    #[derive(Default)]
    struct StandardPacing {
        halted: bool,
    }

    impl FixedOutputState for StandardPacing {
        type Error = io::Error;

        fn value(&self, _: AxisId) -> io::Result<f64> {
            Ok(0.5)
        }
        fn range(&self, _: AxisId) -> (f64, f64) {
            (0.0, 1.0)
        }
        fn enabled(&self, _: AxisId) -> bool {
            true
        }
        fn publish(&self, _: Gesture<'_>) -> io::Result<()> {
            Ok(())
        }
        fn parse_input_integer(&self, _: &str) -> io::Result<i32> {
            Ok(0)
        }
        fn update_settings(&self) -> FixedOutputSettings {
            FixedOutputSettings::default()
        }
        fn output_symbols(&self) -> Arc<NumberSymbols> {
            Arc::new(NumberSymbols::default())
        }
        fn halted(&self) -> bool {
            self.halted
        }
    }

    impl OutputWorkerState for StandardPacing {
        fn synchronize(&self) -> io::Result<()> {
            Ok(())
        }
        fn pacing(&self) -> OutputPacing {
            OutputPacing {
                interval: Duration::from_millis(2),
                precise: false,
            }
        }
    }

    #[test]
    fn standard_sleep_never_exceeds_the_configured_rate() -> io::Result<()> {
        const RUN: Duration = Duration::from_millis(300);
        let (done, finished) = std::sync::mpsc::channel();
        let worker = OutputWorker::spawn("standard-pacing-test", move |control| {
            let started = Instant::now();
            let (ticks, total) = (Cell::new(0_u32), Cell::new(0.0));
            control.update_until_stopped(
                &StandardPacing::default(),
                &mut (),
                |_| Ok(()),
                |_, elapsed| {
                    if started.elapsed() < RUN {
                        ticks.set(ticks.get() + 1);
                        total.set(total.get() + elapsed);
                    } else if ticks.get() > 0 {
                        let _ = done.send((ticks.replace(0), total.get()));
                    }
                    Ok(0)
                },
            )
        })?;
        let (ticks, elapsed) = finished
            .recv_timeout(Duration::from_secs(5))
            .map_err(io::Error::other)?;
        worker.shutdown()?;
        // Truncating a 1.95 ms remainder to whole milliseconds ran each tick
        // in about 1 ms, nearly twice the configured 500 Hz.
        let limit = RUN.as_millis() / 2 + 1;
        assert!(u128::from(ticks) <= limit, "{ticks} ticks in {RUN:?}");
        // The elapsed time reported to each body still spans whole ticks.
        assert!(elapsed >= f64::from(ticks - 1) * 0.002, "{elapsed} s");
        Ok(())
    }

    #[test]
    fn a_halted_output_sends_nothing_and_closes() -> io::Result<()> {
        let (done, finished) = std::sync::mpsc::channel();
        let worker = OutputWorker::spawn("halted-test", move |control| {
            let updates = Cell::new(0_u32);
            let result = control.update_until_stopped(
                &StandardPacing { halted: true },
                &mut (),
                |_| Ok(()),
                |_, _| {
                    updates.set(updates.get() + 1);
                    Ok(0)
                },
            );
            let _ = done.send(updates.get());
            result
        })?;
        let updates = finished
            .recv_timeout(Duration::from_secs(5))
            .map_err(io::Error::other)?;
        assert_eq!(updates, 0);
        worker.shutdown()
    }
}
