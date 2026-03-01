//! Native Buttplug v3 client for current and older Intiface servers.

use std::{
    collections::{BTreeMap, BTreeSet},
    io,
    sync::Arc,
    time::Duration,
};

use rfp_core::{
    axis::AxisId,
    math,
    output::{
        AxisOutputSettings,
        stats::{FixedUpdateStats, PolledUpdateStats},
    },
};
use serde::{Deserialize, Serialize};
use tokio::{
    sync::{mpsc, watch},
    time::{Instant, sleep_until, timeout},
};
use tokio_util::sync::CancellationToken;

use crate::{
    outputs::{
        tcp_output::TcpOutputConnector,
        websocket_output::{WebSocketOutputConnection, WebSocketOutputError, endpoint_uri},
    },
    playback::{PlaybackAction, PlaybackClient, PlaybackStatus, PolledEvent},
    session_task::SourceTask,
};

mod protocol;
#[cfg(test)]
mod tests;

pub use protocol::{Actuator, ActuatorType, Device};
use protocol::{Incoming, Outgoing, Rotation, Scalar, Vector};

pub const DEFAULT_ENDPOINT: &str = "ws://127.0.0.1:12345";
const VERSION: u32 = 3;
const IO_TIMEOUT: Duration = Duration::from_secs(2);
const STOP_TIMEOUT: Duration = Duration::from_millis(350);
const SCAN_TIMEOUT: Duration = Duration::from_secs(30);
const NO_DEADLINE: Duration = Duration::from_secs(86400);
const MINIMUM_DIRTY_CHANGE: f64 = 0.005;
const LOG_TARGET: &str = "rustyfunplayer::buttplug";

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum UpdateMode {
    #[default]
    Fixed,
    Polled,
}

#[derive(Clone, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
pub struct Destination {
    pub device_index: u32,
    pub actuator: Actuator,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Mapping {
    pub destination: Destination,
    pub device_name: String,
    pub axis: AxisId,
    pub mode: UpdateMode,
}

#[derive(Clone, Debug)]
pub struct MotionSettings {
    pub interval: Duration,
    pub axes: BTreeMap<AxisId, AxisOutputSettings>,
    pub mappings: Vec<Mapping>,
}

impl MotionSettings {
    fn axis(&self, id: AxisId) -> AxisOutputSettings {
        self.axes.get(&id).copied().unwrap_or_default()
    }

    fn motion_differs(&self, next: &Self) -> bool {
        self.interval != next.interval
            || self.mappings != next.mappings
            || self.mappings.iter().any(|mapping| {
                let before = self.axis(mapping.axis);
                let after = next.axis(mapping.axis);
                before.enabled != after.enabled
                    || before.enabled
                        && (before.minimum.to_bits() != after.minimum.to_bits()
                            || before.maximum.to_bits() != after.maximum.to_bits())
            })
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Feedback {
    pub connected: bool,
    pub scanning: bool,
    pub devices: Arc<[Device]>,
    pub commands: u64,
    pub fixed_rate: i32,
    pub fixed_jitter: i32,
    pub polled_error_ms: f64,
    pub error: Option<Arc<str>>,
}

#[derive(Debug, thiserror::Error)]
pub enum ButtplugError {
    #[error(transparent)]
    WebSocket(#[from] WebSocketOutputError),
    #[error("invalid Buttplug response: {0}")]
    Payload(#[from] serde_json::Error),
    #[error("Buttplug server did not answer {0}")]
    Timeout(&'static str),
    #[error("Buttplug server refused the connection: expected version {VERSION}, received {0}")]
    Version(u32),
    #[error("Buttplug server reported error {id}: {message}")]
    Server { id: u32, message: String },
    #[error("Buttplug session stopped because playback stopped")]
    Playback,
    #[error("Buttplug task failed: {0}")]
    Worker(#[from] tokio::task::JoinError),
    #[error("{run}. Device cleanup also failed: {cleanup}")]
    Cleanup {
        run: Box<ButtplugError>,
        cleanup: Box<ButtplugError>,
    },
}

#[derive(Debug)]
pub struct Session {
    task: SourceTask<ButtplugError>,
    scan: mpsc::Sender<()>,
    settings: watch::Sender<MotionSettings>,
    feedback: watch::Receiver<Feedback>,
}

impl Session {
    pub fn start(
        runtime: &tokio::runtime::Handle,
        endpoint: String,
        connector: TcpOutputConnector,
        automatic: bool,
        playback: PlaybackClient<io::Error>,
        settings: MotionSettings,
    ) -> Result<Self, ButtplugError> {
        let endpoint = endpoint_uri(&endpoint)?;
        let (scan, scan_requests) = mpsc::channel(1);
        let (settings, updates) = watch::channel(settings);
        let (reports, feedback) = watch::channel(Feedback::default());
        let task = SourceTask::spawn_on(runtime, |cancellation| async move {
            let duration = if automatic {
                Duration::from_millis(500)
            } else {
                IO_TIMEOUT
            };
            let setup = async {
                let socket = WebSocketOutputConnection::connect(endpoint, connector, None).await?;
                Client::open(socket, reports.clone()).await
            };
            let result = tokio::select! {
                biased;
                _ = cancellation.cancelled() => Ok(()),
                client = timeout(duration, setup) => match client {
                    Ok(Ok(mut client)) => {
                        let result = client.run(&cancellation, playback, updates, scan_requests).await;
                        let retired = client.retire().await;
                        match (result, retired) {
                            (Err(run), Err(cleanup)) => Err(ButtplugError::Cleanup {
                                run: Box::new(run), cleanup: Box::new(cleanup),
                            }),
                            (result, retired) => result.and(retired),
                        }
                    }
                    Ok(Err(error)) => Err(error),
                    Err(_) => Err(ButtplugError::Timeout("connection")),
                }
            };
            reports.send_replace(Feedback {
                error: result
                    .as_ref()
                    .err()
                    .map(|error| Arc::from(error.to_string())),
                ..Feedback::default()
            });
            result
        });
        Ok(Self {
            task,
            scan,
            settings,
            feedback,
        })
    }

    pub fn feedback(&self) -> watch::Receiver<Feedback> {
        self.feedback.clone()
    }

    pub fn set_motion(&self, settings: MotionSettings) {
        // A watch update also retires queued polled movements.
        self.settings.send_if_modified(|current| {
            if !current.motion_differs(&settings) {
                return false;
            }
            *current = settings;
            true
        });
    }

    pub fn toggle_scan(&self) {
        let _ = self.scan.try_send(());
    }

    pub async fn shutdown(self) -> Result<(), ButtplugError> {
        self.task.shutdown().await
    }
}

struct Client {
    socket: WebSocketOutputConnection,
    reports: watch::Sender<Feedback>,
    devices: BTreeMap<u32, Device>,
    next_id: u32,
    next_registration: u64,
    scan_deadline: Option<Instant>,
    ping_interval: Duration,
    last_ping: Instant,
    active: BTreeMap<Destination, SentValue>,
    needs_sync: BTreeSet<u32>,
    // A write may reach the peer even when its acknowledgment is lost.
    controlled: BTreeSet<u32>,
    // Unanswered actuator and stop commands, keyed by message id.
    device_commands: BTreeMap<u32, u32>,
    // Devices whose commands the server refused since the last write.
    rejected: BTreeSet<u32>,
}

#[derive(Clone, Copy)]
struct SentValue {
    axis: AxisId,
    mode: UpdateMode,
    value: f64,
    range: [f64; 2],
}

impl Client {
    async fn open(
        socket: WebSocketOutputConnection,
        reports: watch::Sender<Feedback>,
    ) -> Result<Self, ButtplugError> {
        let mut client = Self {
            socket,
            reports,
            devices: BTreeMap::new(),
            next_id: 0,
            next_registration: 0,
            scan_deadline: None,
            ping_interval: NO_DEADLINE,
            last_ping: Instant::now(),
            active: BTreeMap::new(),
            needs_sync: BTreeSet::new(),
            controlled: BTreeSet::new(),
            device_commands: BTreeMap::new(),
            rejected: BTreeSet::new(),
        };
        let id = client.id();
        client
            .write(&[Outgoing::RequestServerInfo {
                id,
                client_name: "RustyFunPlayer",
                message_version: VERSION,
            }])
            .await?;
        let max_ping = timeout(IO_TIMEOUT, async {
            loop {
                for message in client.receive().await? {
                    match message {
                        Incoming::ServerInfo {
                            id: reply,
                            message_version,
                            max_ping_time,
                        } if reply == id => {
                            // A newer server still speaks the version the
                            // client requested; only an older one cannot.
                            if message_version < VERSION {
                                return Err(ButtplugError::Version(message_version));
                            }
                            return Ok(max_ping_time);
                        }
                        other => {
                            client.update(other)?;
                        }
                    }
                }
            }
        })
        .await
        .map_err(|_| ButtplugError::Timeout("RequestServerInfo"))??;
        if max_ping != 0 {
            client.ping_interval = Duration::from_millis(u64::from((max_ping / 2).max(1)));
            client.ping().await?;
        }

        let list_id = client.id();
        client
            .write(&[Outgoing::RequestDeviceList { id: list_id }])
            .await?;
        timeout(IO_TIMEOUT, async {
            loop {
                let mut found = false;
                for message in client.receive().await? {
                    found |= matches!(message, Incoming::DeviceList { id, .. } if id == list_id);
                    client.update(message)?;
                }
                if found {
                    return Ok::<(), ButtplugError>(());
                }
            }
        })
        .await
        .map_err(|_| ButtplugError::Timeout("RequestDeviceList"))??;
        Ok(client)
    }

    fn id(&mut self) -> u32 {
        self.next_id = self.next_id.wrapping_add(1).max(1);
        self.next_id
    }

    async fn receive(&mut self) -> Result<Vec<Incoming>, ButtplugError> {
        Ok(serde_json::from_str(&self.socket.receive_text().await?)?)
    }

    async fn write(&mut self, messages: &[Outgoing<'_>]) -> Result<(), ButtplugError> {
        self.socket
            .send_frame(serde_json::to_string(messages)?)
            .await?;
        Ok(())
    }

    fn update(&mut self, message: Incoming) -> Result<(), ButtplugError> {
        match message {
            Incoming::DeviceList { devices, .. } => {
                let mut previous = std::mem::take(&mut self.devices);
                for mut device in devices.into_iter().map(Device::from) {
                    if let Some(old) = previous.remove(&device.index) {
                        device.registration = old.registration;
                        if device == old {
                            self.devices.insert(device.index, device);
                            continue;
                        }
                    }
                    self.register(device);
                }
                for device in previous.into_keys() {
                    self.forget(device);
                }
                self.report_devices();
            }
            Incoming::DeviceAdded(device) => {
                self.register(device.into());
                self.report_devices();
            }
            Incoming::DeviceRemoved { device_index } => {
                self.devices.remove(&device_index);
                self.forget(device_index);
                self.report_devices();
            }
            Incoming::ScanningFinished {} => self.set_scanning(false),
            Incoming::Error { id, error_message } => {
                // As upstream, a refused device command affects only that
                // device. Handshake, ping and scan failures end the session.
                let Some(device_index) = self.device_commands.remove(&id) else {
                    return Err(ButtplugError::Server {
                        id,
                        message: error_message,
                    });
                };
                log::debug!(
                    target: LOG_TARGET,
                    "Buttplug device {device_index} refused command {id}: {error_message}"
                );
                self.rejected.insert(device_index);
                // Resend the next sample instead of assuming this value applied.
                self.active
                    .retain(|destination, _| destination.device_index != device_index);
            }
            Incoming::Ok { id } => {
                self.device_commands.remove(&id);
            }
            Incoming::ServerInfo { .. } => {}
        }
        Ok(())
    }

    fn forget(&mut self, index: u32) {
        self.needs_sync.remove(&index);
        self.clear_activity(index);
    }

    fn clear_activity(&mut self, index: u32) {
        self.controlled.remove(&index);
        self.active
            .retain(|destination, _| destination.device_index != index);
    }

    fn register(&mut self, mut device: Device) {
        self.forget(device.index);
        self.next_registration = self.next_registration.wrapping_add(1);
        device.registration = self.next_registration;
        self.needs_sync.insert(device.index);
        self.devices.insert(device.index, device);
    }

    fn report_devices(&self) {
        let devices = self.devices.values().cloned().collect();
        self.reports
            .send_modify(|feedback| feedback.devices = devices);
    }

    fn set_scanning(&mut self, scanning: bool) {
        self.scan_deadline = scanning.then(|| Instant::now() + SCAN_TIMEOUT);
        self.reports
            .send_modify(|feedback| feedback.scanning = scanning);
    }

    async fn toggle_scan(&mut self, deadline: Duration) -> Result<(), ButtplugError> {
        let start = self.scan_deadline.is_none();
        let id = self.id();
        let message = if start {
            Outgoing::StartScanning { id }
        } else {
            Outgoing::StopScanning { id }
        };
        self.set_scanning(start);
        self.write(&[message]).await?;
        self.acknowledge(BTreeSet::from([id]), "device scan", deadline)
            .await?;
        Ok(())
    }

    async fn ping(&mut self) -> Result<(), ButtplugError> {
        self.last_ping = Instant::now();
        let id = self.id();
        self.write(&[Outgoing::Ping { id }]).await?;
        self.acknowledge(BTreeSet::from([id]), "Ping", IO_TIMEOUT)
            .await
    }

    async fn acknowledge(
        &mut self,
        mut ids: BTreeSet<u32>,
        action: &'static str,
        deadline: Duration,
    ) -> Result<(), ButtplugError> {
        timeout(deadline, async {
            while !ids.is_empty() {
                for message in self.receive().await? {
                    if let Incoming::Ok { id } | Incoming::Error { id, .. } = message {
                        ids.remove(&id);
                    }
                    self.update(message)?;
                }
            }
            Ok(())
        })
        .await
        .map_err(|_| ButtplugError::Timeout(action))?
    }

    async fn run(
        &mut self,
        stop: &CancellationToken,
        playback: PlaybackClient<io::Error>,
        mut updates: watch::Receiver<MotionSettings>,
        mut scans: mpsc::Receiver<()>,
    ) -> Result<(), ButtplugError> {
        playback
            .queue(PlaybackAction::Sync { axes: None })
            .map_err(|_| ButtplugError::Playback)?
            .wait()
            .await
            .map_err(|_| ButtplugError::Playback)?;
        self.reports
            .send_modify(|feedback| feedback.connected = true);
        self.needs_sync.clear();
        self.toggle_scan(IO_TIMEOUT).await?;

        let mut moves = playback.subscribe_polled();
        let mut settings = updates.borrow_and_update().clone();
        let mut last_sample = Instant::now();
        let mut fixed_stats = FixedUpdateStats::default();
        let mut polled_stats = PolledUpdateStats::default();
        let mut last_polled = BTreeMap::<AxisId, Instant>::new();
        loop {
            if !self.needs_sync.is_empty() {
                let new_devices = std::mem::take(&mut self.needs_sync);
                let axes: BTreeSet<_> = settings
                    .mappings
                    .iter()
                    .filter(|mapping| {
                        new_devices.contains(&mapping.destination.device_index)
                            && self.matches(mapping)
                    })
                    .map(|mapping| mapping.axis)
                    .collect();
                if !axes.is_empty() {
                    moves.discard_pending();
                    playback
                        .queue(PlaybackAction::Sync {
                            axes: Some(axes.into_iter().collect()),
                        })
                        .map_err(|_| ButtplugError::Playback)?
                        .wait()
                        .await
                        .map_err(|_| ButtplugError::Playback)?;
                }
            }
            let polling = settings
                .mappings
                .iter()
                .any(|mapping| mapping.mode == UpdateMode::Polled);
            let interval = settings
                .interval
                .clamp(Duration::from_millis(16), Duration::from_millis(200));
            let now = Instant::now();
            let scan_deadline = self.scan_deadline.unwrap_or(now + NO_DEADLINE);
            let ping_deadline = self.last_ping + self.ping_interval;
            tokio::select! {
                _ = stop.cancelled() => return Ok(()),
                changed = updates.changed() => {
                    if changed.is_err() { return Ok(()); }
                    settings = updates.borrow_and_update().clone();
                    moves.discard_pending();
                    self.stop_unmapped(&settings).await?;
                }
                received = self.receive() => {
                    for message in received? {
                        self.update(message)?;
                    }
                }
                Some(()) = scans.recv() => {
                    self.toggle_scan(IO_TIMEOUT).await?;
                }
                _ = sleep_until(scan_deadline) => {
                    self.toggle_scan(IO_TIMEOUT).await?;
                }
                _ = sleep_until(ping_deadline) => {
                    self.ping().await?;
                }
                changed = moves.changed(), if polling => {
                    changed.map_err(|_| ButtplugError::Playback)?;
                    while !stop.is_cancelled()
                        && matches!(updates.has_changed(), Ok(false))
                        && let Some(event) = moves.take()
                    {
                        let motion = self.sample(&settings, &playback, Some(event), event.movement.duration);
                        let now = Instant::now();
                        let elapsed = last_polled.insert(event.axis, now).map_or(0.0, |previous| now.duration_since(previous).as_secs_f64());
                        polled_stats.update(event.axis, event.movement.duration, elapsed);
                        let error = polled_stats.average_error_milliseconds();
                        self.reports.send_if_modified(|feedback| {
                            let changed = feedback.polled_error_ms != error;
                            feedback.polled_error_ms = error;
                            changed
                        });
                        self.send_motion(&motion, stop, || {
                            moves.is_current(event) && !stop.is_cancelled() && matches!(updates.has_changed(), Ok(false))
                        }).await?;
                    }
                }
                _ = sleep_until(last_sample + interval) => {
                    if !matches!(playback.status(), PlaybackStatus::Running) {
                        return Err(ButtplugError::Playback);
                    }
                    let now = Instant::now();
                    let elapsed = now.duration_since(last_sample);
                    last_sample = now;
                    fixed_stats.update(interval.as_millis() as i32, elapsed.as_secs_f64());
                    self.reports.send_if_modified(|feedback| {
                        let changed = feedback.fixed_rate != fixed_stats.average_rate() || feedback.fixed_jitter != fixed_stats.jitter();
                        feedback.fixed_rate = fixed_stats.average_rate();
                        feedback.fixed_jitter = fixed_stats.jitter();
                        changed
                    });
                    // Never use a stale sample to describe an arbitrarily long move.
                    let elapsed = elapsed.clamp(Duration::from_millis(16), Duration::from_millis(200));
                    let motion = self.sample(&settings, &playback, None, elapsed.as_secs_f64());
                    self.send_motion(&motion, stop, || !stop.is_cancelled() && matches!(updates.has_changed(), Ok(false))).await?;
                }
            }
        }
    }

    fn matches(&self, mapping: &Mapping) -> bool {
        self.devices
            .get(&mapping.destination.device_index)
            .is_some_and(|device| {
                device.name.eq_ignore_ascii_case(&mapping.device_name)
                    && device.actuators.contains(&mapping.destination.actuator)
            })
    }

    async fn stop_unmapped(&mut self, settings: &MotionSettings) -> Result<(), ButtplugError> {
        let devices = self
            .active
            .iter()
            .filter_map(|(destination, sent)| {
                let axis = settings.axis(sent.axis);
                let kept = axis.enabled
                    && sent.range == [axis.minimum, axis.maximum]
                    && settings.mappings.iter().any(|mapping| {
                        mapping.destination == *destination
                            && mapping.axis == sent.axis
                            && mapping.mode == sent.mode
                            && self.matches(mapping)
                    });
                (!kept).then_some(destination.device_index)
            })
            .collect();
        self.stop_devices(devices, IO_TIMEOUT).await
    }

    async fn stop_devices(
        &mut self,
        devices: BTreeSet<u32>,
        deadline: Duration,
    ) -> Result<(), ButtplugError> {
        if devices.is_empty() {
            return Ok(());
        }
        let mut ids = BTreeSet::new();
        let mut commands = Vec::with_capacity(devices.len());
        for device_index in devices {
            let id = self.id();
            ids.insert(id);
            commands.push(Outgoing::StopDeviceCmd { id, device_index });
        }
        self.rejected.clear();
        self.write(&commands).await?;
        for command in &commands {
            if let Outgoing::StopDeviceCmd { id, device_index } = command {
                self.device_commands.insert(*id, *device_index);
            }
        }
        self.acknowledge(ids, "StopDeviceCmd", deadline).await?;
        let rejected = std::mem::take(&mut self.rejected);
        for command in commands {
            if let Outgoing::StopDeviceCmd { device_index, .. } = command
                && !rejected.contains(&device_index)
            {
                self.clear_activity(device_index);
            }
        }
        Ok(())
    }

    async fn retire(mut self) -> Result<(), ButtplugError> {
        let controlled = self.controlled.clone();
        let stopped = self.stop_devices(controlled, STOP_TIMEOUT).await;
        let scan = if self.scan_deadline.is_some() {
            self.toggle_scan(STOP_TIMEOUT).await
        } else {
            Ok(())
        };
        let closed = self.socket.finish().await.map_err(ButtplugError::from);
        stopped.and(scan).and(closed)
    }
}

struct Sample<'a> {
    mapping: &'a Mapping,
    value: f64,
    duration: u32,
    range: [f64; 2],
    registration: u64,
}

impl Client {
    fn sample<'a>(
        &self,
        settings: &'a MotionSettings,
        playback: &PlaybackClient<io::Error>,
        movement: Option<PolledEvent>,
        elapsed: f64,
    ) -> Vec<Sample<'a>> {
        let mode = if movement.is_some() {
            UpdateMode::Polled
        } else {
            UpdateMode::Fixed
        };
        let mut used = BTreeSet::new();
        settings
            .mappings
            .iter()
            .filter_map(|mapping| {
                if mapping.mode != mode
                    || movement.is_some_and(|movement| movement.axis != mapping.axis)
                    || !self.matches(mapping)
                    || !used.insert(&mapping.destination)
                {
                    return None;
                }
                let old = self.active.get(&mapping.destination);
                let device = self.devices.get(&mapping.destination.device_index)?;
                let axis = settings.axis(mapping.axis);
                let duration = duration_ms(elapsed)?;
                let target = match movement {
                    Some(event) => {
                        let motion = event.movement;
                        math::lerp(motion.source_position, motion.target, motion.speed_scale)
                    }
                    None => playback.axis_value(mapping.axis)?,
                };
                let mut value = map_axis(axis, target, mode)?;
                let limit = movement.and_then(|event| event.movement.speed_limit);
                match &mapping.destination.actuator.kind {
                    ActuatorType::Linear => {
                        let steps =
                            device.linear_steps[mapping.destination.actuator.index as usize];
                        let origin = old.map_or_else(
                            || {
                                movement.map_or(f64::NAN, |event| {
                                    math::lerp(
                                        axis.minimum,
                                        axis.maximum,
                                        event.movement.source_position.clamp(0.0, 1.0),
                                    )
                                })
                            },
                            |old| old.value,
                        );
                        value = bounded_linear_target(
                            value,
                            [axis.minimum, axis.maximum],
                            limit,
                            origin,
                            duration,
                            steps,
                        )?;
                    }
                    // This position command has no travel time. The timed Linear
                    // mapping is required to apply an axis speed cap at admission.
                    ActuatorType::Scalar(kind) if kind == "Position" && limit.is_some() => {
                        return None;
                    }
                    _ => {}
                }
                if mode == UpdateMode::Fixed
                    && old.is_some_and(|old| {
                        (old.value - value).abs() < MINIMUM_DIRTY_CHANGE
                            && (value != 0.0 || old.value == 0.0)
                    })
                {
                    return None;
                }
                Some(Sample {
                    mapping,
                    value,
                    duration,
                    range: [axis.minimum, axis.maximum],
                    registration: device.registration,
                })
            })
            .collect()
    }

    async fn send_motion(
        &mut self,
        motion: &[Sample<'_>],
        stop: &CancellationToken,
        current: impl Fn() -> bool,
    ) -> Result<(), ButtplugError> {
        if motion.is_empty() || !current() {
            return Ok(());
        }
        let mut devices = BTreeMap::<u32, DeviceMotion<'_>>::new();
        for sample in motion {
            let destination = &sample.mapping.destination;
            let commands = devices.entry(destination.device_index).or_default();
            let index = destination.actuator.index;
            match &destination.actuator.kind {
                ActuatorType::Scalar(kind) => commands.scalars.push(Scalar {
                    index,
                    actuator_type: kind,
                    scalar: sample.value,
                }),
                ActuatorType::Rotate => commands.rotations.push(Rotation {
                    index,
                    clockwise: sample.value > 0.5,
                    speed: ((sample.value - 0.5) * 2.0).abs(),
                }),
                ActuatorType::Linear => commands.vectors.push(Vector {
                    index,
                    duration: sample.duration,
                    position: sample.value,
                }),
            }
        }
        let mut ids = BTreeMap::new();
        let mut frames = Vec::new();
        for (device_index, commands) in devices {
            for message in commands.messages(device_index, || self.id()) {
                let id = match &message {
                    Outgoing::ScalarCmd { id, .. }
                    | Outgoing::RotateCmd { id, .. }
                    | Outgoing::LinearCmd { id, .. } => *id,
                    _ => unreachable!("device motion produces actuator commands"),
                };
                ids.insert(id, device_index);
                frames.push(message);
            }
        }
        let frame = serde_json::to_string(&frames)?;
        self.rejected.clear();
        let before = self.socket.sent_bytes();
        let sent = self.socket.send_current_frame(frame, current).await;
        if self.socket.sent_bytes() != before {
            self.controlled.extend(
                motion
                    .iter()
                    .map(|sample| sample.mapping.destination.device_index),
            );
        }
        if !sent? {
            return Ok(());
        }
        self.device_commands.extend(&ids);
        tokio::select! {
            biased;
            _ = stop.cancelled() => return Ok(()),
            result = self.acknowledge(ids.keys().copied().collect(), "device motion", IO_TIMEOUT) => result?,
        }
        let rejected = std::mem::take(&mut self.rejected);
        let count = ids
            .values()
            .filter(|device_index| !rejected.contains(device_index))
            .count() as u64;
        for sample in motion {
            let destination = &sample.mapping.destination;
            if let Some(device) = self.devices.get(&destination.device_index)
                && device.registration == sample.registration
                && !rejected.contains(&destination.device_index)
            {
                self.active.insert(
                    destination.clone(),
                    SentValue {
                        value: sample.value,
                        mode: sample.mapping.mode,
                        axis: sample.mapping.axis,
                        range: sample.range,
                    },
                );
            }
        }
        self.reports
            .send_modify(|feedback| feedback.commands += count);
        Ok(())
    }
}

#[derive(Default)]
struct DeviceMotion<'a> {
    scalars: Vec<Scalar<'a>>,
    rotations: Vec<Rotation>,
    vectors: Vec<Vector>,
}

impl<'a> DeviceMotion<'a> {
    fn messages(self, device_index: u32, mut id: impl FnMut() -> u32) -> Vec<Outgoing<'a>> {
        let mut messages = Vec::new();
        if !self.scalars.is_empty() {
            messages.push(Outgoing::ScalarCmd {
                id: id(),
                device_index,
                scalars: self.scalars,
            });
        }
        if !self.rotations.is_empty() {
            messages.push(Outgoing::RotateCmd {
                id: id(),
                device_index,
                rotations: self.rotations,
            });
        }
        if !self.vectors.is_empty() {
            messages.push(Outgoing::LinearCmd {
                id: id(),
                device_index,
                vectors: self.vectors,
            });
        }
        messages
    }
}

fn map_axis(axis: AxisOutputSettings, value: f64, mode: UpdateMode) -> Option<f64> {
    if !axis.enabled
        || !value.is_finite()
        || !(0.0..=axis.maximum).contains(&axis.minimum)
        || !(axis.minimum..=1.0).contains(&axis.maximum)
    {
        return None;
    }
    let value = math::lerp(axis.minimum, axis.maximum, value.clamp(0.0, 1.0))
        .clamp(axis.minimum, axis.maximum);
    if mode == UpdateMode::Fixed && axis.minimum == 0.0 && value < MINIMUM_DIRTY_CHANGE {
        return Some(0.0);
    }
    Some(value)
}

fn duration_ms(seconds: f64) -> Option<u32> {
    let milliseconds = (seconds * 1000.0 + 0.75).floor();
    (1.0..=f64::from(u32::MAX))
        .contains(&milliseconds)
        .then_some(milliseconds as u32)
}

/// Bind both the requested position and its possible device rounding to the
/// configured range and the positions reachable from the move's origin.
fn bounded_linear_target(
    requested: f64,
    [minimum, maximum]: [f64; 2],
    limit: Option<f64>,
    origin: f64,
    duration_ms: u32,
    steps: u32,
) -> Option<f64> {
    if steps == 0 {
        return None;
    }
    let (mut lower, mut upper) = (minimum, maximum);
    if let Some(limit) = limit {
        if !limit.is_finite() || limit < 0.0 || !origin.is_finite() {
            return None;
        }
        // An Intiface acknowledgment reports queue admission, not actuator
        // position. Shorten the move in its own direction from the last
        // commanded position, as upstream does from the script position.
        let origin = origin.max(minimum).min(maximum);
        let travel = limit * (maximum - minimum) * f64::from(duration_ms) / 1000.0;
        lower = lower.max(origin - travel);
        upper = upper.min(origin + travel);
    }
    let steps = f64::from(steps);
    let lowest_step = (lower * steps).ceil();
    let highest_step = (upper * steps).floor();
    if lowest_step > highest_step {
        return None;
    }
    let value = requested.clamp(lowest_step / steps, highest_step / steps);
    let units = value * steps;
    let lowest = units.floor() / steps;
    let highest = units.ceil() / steps;
    (lower <= lowest && highest <= upper).then_some(value)
}
