//! Native mpv JSON IPC with ordered controls and cancellable ownership.

use std::{
    collections::{HashMap, VecDeque},
    path::Path,
    sync::Arc,
    time::Duration,
};

use rfp_core::{number::culture::NumberSymbols, text::ClrString, time::TimeSpan};
use serde::Serialize;
use serde_json::{Value, json};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    sync::{OwnedSemaphorePermit, Semaphore, mpsc, oneshot, watch},
    time::{Instant, timeout_at},
};
use tokio_util::sync::CancellationToken;

use crate::{
    session_task::SourceTask,
    sources::media::{MediaEvent, MediaEvents, PlaybackState},
};

mod property;
pub mod source;
pub mod wire;
pub use property::PropertyDecoder;

const REQUEST_CAPACITY: usize = 32;
const EVENT_CAPACITY: usize = 64;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(3);
// NamedPipeClientStream's original spin backoff reaches Sleep(1). A 20 ms
// retry can miss a server ready near the end of its 500 ms attach window.
const CONNECT_RETRY: Duration = Duration::from_millis(1);
const PROPERTIES: [&str; 5] = ["pause", "duration", "time-pos", "path", "speed"];
#[cfg(windows)]
const NEWLINE: &[u8] = b"\r\n";
#[cfg(not(windows))]
const NEWLINE: &[u8] = b"\n";

#[cfg(unix)]
type Stream = tokio::net::UnixStream;
#[cfg(windows)]
type Stream = tokio::net::windows::named_pipe::NamedPipeClient;

#[derive(Debug, thiserror::Error)]
pub enum MpvError {
    #[error("mpv IPC I/O failed: {0}")]
    Io(#[from] std::io::Error),
    #[error("invalid mpv IPC message: {0}")]
    Json(#[from] serde_json::Error),
    #[error("invalid mpv media time: {0}")]
    MediaTime(#[from] rfp_core::time::TimeSpanError),
    #[error("mpv IPC connection closed")]
    Disconnected,
    #[error("mpv IPC request timed out")]
    Timeout,
    #[error("mpv IPC request capacity is full")]
    Busy,
    #[error("mpv rejected the request: {0}")]
    Rejected(String),
    #[error("mpv event consumer closed")]
    EventConsumerClosed,
    #[error(transparent)]
    Wire(#[from] wire::WireError),
    #[error("mpv IPC worker failed: {0}")]
    Worker(#[from] tokio::task::JoinError),
}

#[derive(Debug)]
enum Command {
    /// Original CreateMessage joins quoted arguments without JSON escaping.
    Legacy(wire::Control),
    #[cfg(unix)]
    NativeLoad(Arc<str>),
    Query(Vec<Value>),
}

#[derive(Debug)]
struct Request {
    command: Command,
    query: Option<QuerySlot>,
    reply: oneshot::Sender<Result<Value, MpvError>>,
}

#[derive(Debug)]
struct QuerySlot {
    deadline: Instant,
    _permit: OwnedSemaphorePermit,
}

#[derive(Debug)]
struct Pending {
    slot: QuerySlot,
    reply: oneshot::Sender<Result<Value, MpvError>>,
}

/// Original controls complete when written; explicit queries wait for a reply.
/// Enqueue order is preserved even before completion futures are polled.
#[derive(Debug)]
#[must_use = "await completion to observe transport failures"]
pub struct MpvReply {
    deadline: Option<Instant>,
    response: oneshot::Receiver<Result<Value, MpvError>>,
}

impl MpvReply {
    pub async fn wait(self) -> Result<Value, MpvError> {
        match self.deadline {
            Some(deadline) => timeout_at(deadline, self.response)
                .await
                .map_err(|_| MpvError::Timeout)?,
            None => self.response.await,
        }
        .map_err(|_| MpvError::Disconnected)?
    }
}

fn request(command: Command, query: Option<QuerySlot>) -> (Request, MpvReply) {
    let deadline = query.as_ref().map(|slot| slot.deadline);
    let (reply, response) = oneshot::channel();
    (
        Request {
            command,
            query,
            reply,
        },
        MpvReply { deadline, response },
    )
}

/// Client clones cannot keep an owning session alive after shutdown.
#[derive(Clone, Debug)]
pub struct MpvClient {
    // The original control channel is unbounded. Rejecting or expiring an
    // accepted control changes playback behavior. Queries use separate permits,
    // while this single queue preserves their order relative to controls.
    requests: mpsc::UnboundedSender<Request>,
    query_slots: Arc<Semaphore>,
    state: watch::Receiver<PlaybackState>,
}

impl MpvClient {
    /// Presentation snapshots coalesce updates; they are not engine notifications.
    pub fn subscribe(&self) -> watch::Receiver<PlaybackState> {
        self.state.clone()
    }

    /// Explicit queries require concurrent event consumption in an ordered session.
    pub async fn command(&self, command: Vec<Value>) -> Result<Value, MpvError> {
        let deadline = Instant::now() + REQUEST_TIMEOUT;
        let permit = tokio::select! {
            _ = self.requests.closed() => return Err(MpvError::Disconnected),
            result = timeout_at(deadline, self.query_slots.clone().acquire_owned()) => {
                result.map_err(|_| MpvError::Timeout)?.map_err(|_| MpvError::Disconnected)?
            }
        };
        self.enqueue(
            Command::Query(command),
            Some(QuerySlot {
                deadline,
                _permit: permit,
            }),
        )?
        .wait()
        .await
    }

    /// Submit synchronously so independent runtime workers cannot reorder UI events.
    pub fn try_command(&self, command: Vec<Value>) -> Result<MpvReply, MpvError> {
        if self.requests.is_closed() {
            return Err(MpvError::Disconnected);
        }
        let permit = self
            .query_slots
            .clone()
            .try_acquire_owned()
            .map_err(|error| match error {
                tokio::sync::TryAcquireError::NoPermits => MpvError::Busy,
                tokio::sync::TryAcquireError::Closed => MpvError::Disconnected,
            })?;
        self.enqueue(
            Command::Query(command),
            Some(QuerySlot {
                deadline: Instant::now() + REQUEST_TIMEOUT,
                _permit: permit,
            }),
        )
    }

    fn enqueue(&self, command: Command, query: Option<QuerySlot>) -> Result<MpvReply, MpvError> {
        let (request, reply) = request(command, query);
        self.requests
            .send(request)
            .map_err(|_| MpvError::Disconnected)?;
        Ok(reply)
    }

    pub fn queue_seek(&self, seconds: f64) -> Result<MpvReply, MpvError> {
        self.queue_seek_time(TimeSpan::from_seconds(seconds)?)
    }

    /// Preserve original MediaSeekMessage ticks without a second seconds-to-ticks conversion.
    pub fn queue_seek_time(&self, position: TimeSpan) -> Result<MpvReply, MpvError> {
        self.enqueue(Command::Legacy(wire::Control::Seek(position)), None)
    }

    pub fn queue_pause(&self, paused: bool) -> Result<MpvReply, MpvError> {
        self.enqueue(Command::Legacy(wire::Control::Pause(paused)), None)
    }

    pub fn queue_speed(&self, speed: f64) -> Result<MpvReply, MpvError> {
        self.enqueue(Command::Legacy(wire::Control::Speed(speed)), None)
    }

    pub fn queue_load_text(&self, path: Option<ClrString>) -> Result<MpvReply, MpvError> {
        self.enqueue(Command::Legacy(wire::Control::Load(path)), None)
    }

    pub fn queue_load_native(&self, path: ClrString) -> Result<MpvReply, MpvError> {
        // The legacy encoder rewrites backslashes and leaves quotes unescaped.
        // These are valid Unix filename characters, so preserve them on this route.
        #[cfg(unix)]
        if let Some(path) = path.utf8_arc()
            && path
                .bytes()
                .any(|byte| matches!(byte, 0..=31 | b'"' | b'\\'))
        {
            return self.enqueue(Command::NativeLoad(path), None);
        }
        self.queue_load_text(Some(path))
    }

    pub async fn get(&self, property: &str) -> Result<Value, MpvError> {
        self.command(vec![json!("get_property"), json!(property)])
            .await
    }

    pub async fn set(&self, property: &str, value: Value) -> Result<(), MpvError> {
        self.command(vec![json!("set_property"), json!(property), value])
            .await?;
        Ok(())
    }

    pub async fn load(&self, path: &str) -> Result<(), MpvError> {
        self.load_text(Some(path.into())).await
    }

    /// Existing C# messages can carry null or ill-formed UTF-16 strings. Keep
    /// those values intact until the original writer boundary handles them.
    pub async fn load_text(&self, path: Option<ClrString>) -> Result<(), MpvError> {
        self.queue_load_text(path)?.wait().await?;
        Ok(())
    }

    pub async fn seek(&self, seconds: f64) -> Result<(), MpvError> {
        self.seek_time(TimeSpan::from_seconds(seconds)?).await
    }

    pub async fn seek_time(&self, position: TimeSpan) -> Result<(), MpvError> {
        self.queue_seek_time(position)?.wait().await?;
        Ok(())
    }
}

#[derive(Debug)]
pub struct MpvSession {
    task: SourceTask<MpvError>,
    client: MpvClient,
}

impl MpvSession {
    /// Presentation-only connection. Engine consumers need connect_ordered.
    pub async fn connect(path: &Path) -> Result<Self, MpvError> {
        Self::connect_with_format(path, NumberSymbols::default()).await
    }

    /// Explicit formatting for the original writer's culture. The application
    /// owner must supply OS/runtime culture rather than assuming invariant text.
    pub async fn connect_with_format(
        path: &Path,
        symbols: NumberSymbols,
    ) -> Result<Self, MpvError> {
        let stream = timeout_at(Instant::now() + REQUEST_TIMEOUT, connect(path))
            .await
            .map_err(|_| MpvError::Timeout)??;
        let session = Self::spawn(stream, None, symbols);
        for (id, property) in PROPERTIES.into_iter().enumerate() {
            session
                .client
                .command(vec![
                    json!("observe_property_string"),
                    json!(id + 1),
                    json!(property),
                ])
                .await?;
        }
        Ok(session)
    }

    /// One IPC connection preserves source EOF and event ordering. A bounded
    /// event queue applies read backpressure; original controls still complete
    /// on write, independently of observation consumption or command replies.
    pub async fn connect_ordered(path: &Path) -> Result<(Self, MediaEvents), MpvError> {
        Self::connect_ordered_with_format(path, NumberSymbols::default()).await
    }

    pub async fn connect_ordered_with_format(
        path: &Path,
        symbols: NumberSymbols,
    ) -> Result<(Self, MediaEvents), MpvError> {
        let deadline = Instant::now() + REQUEST_TIMEOUT;
        let mut stream = timeout_at(deadline, connect(path))
            .await
            .map_err(|_| MpvError::Timeout)??;
        Self::from_ordered_stream(&mut stream, deadline).await?;
        Ok(Self::ordered_session(stream, symbols))
    }

    async fn from_ordered_stream(stream: &mut Stream, deadline: Instant) -> Result<(), MpvError> {
        write_observers(stream, deadline).await?;
        Ok(())
    }

    fn ordered_session(stream: Stream, symbols: NumberSymbols) -> (Self, MediaEvents) {
        let (events, incoming) = mpsc::channel(EVENT_CAPACITY);
        (
            Self::spawn(stream, Some(events), symbols),
            MediaEvents::new(incoming),
        )
    }

    fn spawn(
        stream: Stream,
        events: Option<mpsc::Sender<MediaEvent>>,
        symbols: NumberSymbols,
    ) -> Self {
        let (requests, receiver) = mpsc::unbounded_channel();
        let (state, updates) = watch::channel(PlaybackState {
            connected: true,
            ..PlaybackState::default()
        });
        let task = SourceTask::spawn(|stop| worker(stream, receiver, events, state, stop, symbols));
        Self {
            client: MpvClient {
                requests,
                query_slots: Arc::new(Semaphore::new(REQUEST_CAPACITY)),
                state: updates,
            },
            task,
        }
    }

    pub fn client(&self) -> MpvClient {
        self.client.clone()
    }

    pub async fn shutdown(self) -> Result<(), MpvError> {
        self.task.shutdown().await
    }
}

#[cfg(unix)]
async fn connect(path: &Path) -> std::io::Result<Stream> {
    loop {
        match Stream::connect(path).await {
            Ok(stream) => return Ok(stream),
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::NotFound | std::io::ErrorKind::ConnectionRefused
                ) =>
            {
                tokio::time::sleep(CONNECT_RETRY).await;
            }
            Err(error) => return Err(error),
        }
    }
}

#[cfg(windows)]
async fn connect(path: &Path) -> std::io::Result<Stream> {
    loop {
        match tokio::net::windows::named_pipe::ClientOptions::new().open(path) {
            Ok(stream) => return Ok(stream),
            Err(error) if matches!(error.raw_os_error(), Some(2 | 231)) => {
                tokio::time::sleep(CONNECT_RETRY).await;
            }
            Err(error) => return Err(error),
        }
    }
}

async fn worker(
    stream: Stream,
    mut requests: mpsc::UnboundedReceiver<Request>,
    events: Option<mpsc::Sender<MediaEvent>>,
    state: watch::Sender<PlaybackState>,
    stop: CancellationToken,
    symbols: NumberSymbols,
) -> Result<(), MpvError> {
    let result = exchange(
        stream,
        &mut requests,
        &state,
        events.as_ref(),
        stop,
        &symbols,
    )
    .await;
    state.send_modify(|state| {
        state.reset();
        state.connected = false;
    });
    result
}

async fn write_observers(stream: &mut Stream, deadline: Instant) -> Result<(), MpvError> {
    let mut output = Vec::with_capacity(512);
    for (id, property) in PROPERTIES.into_iter().enumerate() {
        output.extend_from_slice(
            format!(
                "{{ \"command\": [\"observe_property_string\", {}, \"{property}\"] }}",
                id + 1
            )
            .as_bytes(),
        );
        output.extend_from_slice(NEWLINE);
    }
    timeout_at(deadline, stream.write_all(&output))
        .await
        .map_err(|_| MpvError::Timeout)??;
    Ok(())
}

async fn exchange(
    stream: Stream,
    requests: &mut mpsc::UnboundedReceiver<Request>,
    state: &watch::Sender<PlaybackState>,
    events: Option<&mpsc::Sender<MediaEvent>>,
    stop: CancellationToken,
    symbols: &NumberSymbols,
) -> Result<(), MpvError> {
    #[derive(Serialize)]
    struct WireRequest<'a> {
        command: &'a [Value],
        request_id: u64,
    }

    #[cfg(unix)]
    #[derive(Serialize)]
    struct NativeLoad<'a> {
        command: [&'a str; 2],
    }

    struct Outgoing {
        cursor: usize,
        outcome: wire::EncodeOutcome,
        completion: Option<oneshot::Sender<Result<Value, MpvError>>>,
    }

    let (reader, mut writer) = tokio::io::split(stream);
    let mut reader = BufReader::new(reader);
    let mut message = Vec::with_capacity(1024);
    let mut output = Vec::with_capacity(256);
    let mut outgoing: Option<Outgoing> = None;
    let mut encoder = wire::ControlEncoder::default();
    let mut pending: HashMap<u64, Pending> = HashMap::with_capacity(REQUEST_CAPACITY);
    let mut next_id = 1_u64;
    let mut properties = PropertyDecoder::default();
    let mut queued_events = VecDeque::<MediaEvent>::with_capacity(3);
    loop {
        // Prioritize an already requested stop without biasing ordinary reads
        // over writes and starving controls under continuous ready observations.
        if stop.is_cancelled() {
            return Ok(());
        }
        if events.is_some_and(mpsc::Sender::is_closed) {
            return Err(MpvError::EventConsumerClosed);
        }
        let deadline = pending.values().map(|request| request.slot.deadline).min();
        let bytes = outgoing.as_ref().map_or(&[][..], |frame| {
            let end = if frame.cursor < frame.outcome.write_len {
                frame.outcome.write_len
            } else {
                output.len()
            };
            &output[frame.cursor..end]
        });
        tokio::select! {
            _ = stop.cancelled() => return Ok(()),
            _ = event_consumer_closed(events) => return Err(MpvError::EventConsumerClosed),
            permit = reserve_event(events), if !queued_events.is_empty() => {
                let permit = permit?;
                if let Some(event) = queued_events.pop_front() {
                    apply_event(state, event.clone());
                    permit.send(event);
                }
            }
            _ = expire_at(deadline) => {
                let now = Instant::now();
                for (_, request) in pending.extract_if(|_, request| request.slot.deadline <= now || request.reply.is_closed()) {
                    let _ = request.reply.send(Err(MpvError::Timeout));
                }
            }
            read = read_message(&mut reader, &mut message), if queued_events.is_empty() => {
                read?;
                let document = parse_message(&message);
                message.clear();
                let Some(document) = document else { continue };
                if let Some(id) = document.get("request_id").and_then(Value::as_u64) {
                    if let Some(request) = pending.remove(&id) {
                        let result = match document.get("error").and_then(Value::as_str) {
                            Some("success") => Ok(document.get("data").cloned().unwrap_or(Value::Null)),
                            other => Err(MpvError::Rejected(other.unwrap_or("missing response status").to_owned())),
                        };
                        let _ = request.reply.send(result);
                    }
                } else {
                    let had_media = state.borrow().path.is_some();
                    let updates = properties.decode_live(&document, had_media)?.into_iter().flatten();
                    if events.is_some() {
                        queued_events.extend(updates);
                    } else {
                        for event in updates { apply_event(state, event); }
                    }
                }
            }
            written = async {
                if bytes.is_empty() { Ok(0) } else { writer.write(bytes).await }
            }, if outgoing.is_some() => {
                let written = written?;
                if written == 0 && !bytes.is_empty() {
                    return Err(std::io::Error::from(std::io::ErrorKind::WriteZero).into());
                }
                let Some(mut frame) = outgoing.take() else { continue };
                frame.cursor += written;
                if frame.cursor < output.len() {
                    outgoing = Some(frame);
                } else if let Some(error) = frame.outcome.dispose_error.or(frame.outcome.write_error) {
                    if let Some(reply) = frame.completion {
                        let _ = reply.send(Err(error.into()));
                    }
                    return Err(error.into());
                } else if let Some(reply) = frame.completion {
                    let _ = reply.send(Ok(Value::Null));
                }
            }
            request = requests.recv(), if outgoing.is_none() => {
                let Some(request) = request else { return Ok(()) };
                let wants_reply = matches!(request.command, Command::Query(_));
                // The original queued controls have no reply subscriber. Dropping
                // a completion observer must not retract an accepted command.
                if wants_reply && request.reply.is_closed() { continue; }
                let deadline = request.query.as_ref().map(|slot| slot.deadline);
                if deadline.is_some_and(|deadline| deadline <= Instant::now()) {
                    let _ = request.reply.send(Err(MpvError::Timeout));
                    continue;
                }
                let id = next_id;
                next_id = next_id.wrapping_add(1);
                let outcome = match &request.command {
                    Command::Query(command) => {
                        output.clear();
                        serde_json::to_writer(&mut output, &WireRequest { command, request_id: id })?;
                        output.extend_from_slice(NEWLINE);
                        wire::EncodeOutcome { write_len: output.len(), ..wire::EncodeOutcome::default() }
                    }
                    #[cfg(unix)]
                    Command::NativeLoad(path) => {
                        output.clear();
                        serde_json::to_writer(&mut output, &NativeLoad { command: ["loadfile", path] })?;
                        output.extend_from_slice(NEWLINE);
                        wire::EncodeOutcome { write_len: output.len(), ..wire::EncodeOutcome::default() }
                    }
                    Command::Legacy(command) => encoder.encode(command, symbols, NEWLINE, &mut output),
                };
                // Poll each partial write alongside incoming events. Keep the
                // frame until all bytes (including its disposal flush) are sent,
                // even if the query caller times out while it is in progress.
                let completion = if let Some(slot) = request.query {
                    // A pipe can make the response readable before the final
                    // write completion is observed. Register the ID up front.
                    pending.insert(id, Pending { slot, reply: request.reply });
                    None
                } else {
                    Some(request.reply)
                };
                outgoing = Some(Outgoing { cursor: 0, outcome, completion });
            }
        }
    }
}

async fn reserve_event(
    events: Option<&mpsc::Sender<MediaEvent>>,
) -> Result<mpsc::Permit<'_, MediaEvent>, MpvError> {
    match events {
        Some(events) => events
            .reserve()
            .await
            .map_err(|_| MpvError::EventConsumerClosed),
        None => std::future::pending().await,
    }
}

async fn event_consumer_closed(events: Option<&mpsc::Sender<MediaEvent>>) {
    match events {
        Some(events) => events.closed().await,
        None => std::future::pending().await,
    }
}

async fn expire_at(deadline: Option<Instant>) {
    if let Some(deadline) = deadline {
        tokio::time::sleep_until(deadline).await;
    } else {
        std::future::pending::<()>().await;
    }
}

async fn read_message(
    reader: &mut (impl tokio::io::AsyncBufRead + Unpin),
    message: &mut Vec<u8>,
) -> Result<(), MpvError> {
    let count = reader.read_until(b'\n', message).await?;
    // A selected control can cancel this read after earlier bytes were appended.
    // EOF still completes that final line, as StreamReader.ReadLineAsync does.
    if count == 0 && message.is_empty() {
        return Err(MpvError::Disconnected);
    }
    Ok(())
}

/// mpv writes non-UTF-8 file names as raw bytes inside JSON strings. The
/// original StreamReader replaces those bytes, so the event still arrives.
fn parse_message(message: &[u8]) -> Option<Value> {
    match serde_json::from_slice(message) {
        Ok(document) => Some(document),
        Err(_) if std::str::from_utf8(message).is_err() => {
            serde_json::from_str(&String::from_utf8_lossy(message)).ok()
        }
        Err(_) => None,
    }
}

fn apply_event(state: &watch::Sender<PlaybackState>, event: MediaEvent) {
    state.send_if_modified(|state| state.apply(event));
}
