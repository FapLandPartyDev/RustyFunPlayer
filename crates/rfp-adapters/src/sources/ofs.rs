//! Ordered native WebSocket transport for OpenFunscripter's JSON API.

use std::{
    net::Ipv6Addr,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use futures_util::{
    SinkExt, StreamExt,
    stream::{SplitSink, SplitStream},
};
use rfp_core::{keyframes::Keyframe, number::culture::NumberSymbols, time::TimeSpan};
use serde::Deserialize;
use serde_json::{Map, Value};
use tokio::{net::TcpStream, sync::mpsc, task::JoinError, time::timeout};
use tokio_tungstenite::{
    Connector, MaybeTlsStream, WebSocketStream, connect_async_tls_with_config,
    tungstenite::{Error as WebSocketError, Message, http::Uri},
};

use crate::session_task::{Command, CommandSender, Commands, Reply, SourceTask};

pub mod native;
mod playback;
pub mod state;

#[cfg(test)]
mod tests;

pub use playback::OfsPlayback;

pub const DEFAULT_ENDPOINT: &str = "ws://127.0.0.1:8080/ofs";

const IO_TIMEOUT: Duration = Duration::from_secs(5);
const CLOSE_TIMEOUT: Duration = Duration::from_millis(250);
const EVENT_CAPACITY: usize = 32;

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

#[derive(Debug, thiserror::Error)]
pub enum OfsError {
    #[error("enter a valid ws or wss endpoint for OFS")]
    InvalidEndpoint,
    #[error("OFS playback speed must be positive and finite")]
    InvalidSpeed,
    #[error("OFS connection is closed")]
    Disconnected,
    #[error("OFS connection or write timed out")]
    Timeout,
    #[error(transparent)]
    WebSocket(#[from] Box<WebSocketError>),
    #[error("OFS worker did not complete: {0}")]
    Worker(#[from] JoinError),
}

impl From<WebSocketError> for OfsError {
    fn from(error: WebSocketError) -> Self {
        Self::WebSocket(Box::new(error))
    }
}

/// Host or port edits preserve the OFS endpoint path. Explicit WebSocket
/// paths remain available for peers exposed through a reverse proxy.
pub fn normalize_endpoint(input: &str) -> Result<String, OfsError> {
    let input = input.trim();
    let (scheme, rest) = input.split_once("://").unwrap_or(("ws", input));
    if !matches!(scheme, "ws" | "wss") || rest.contains('#') {
        return Err(OfsError::InvalidEndpoint);
    }
    let suffix = rest.find(['/', '?']).unwrap_or(rest.len());
    let (host, path) = rest.split_at(suffix);
    if host.is_empty() || host.contains('@') {
        return Err(OfsError::InvalidEndpoint);
    }
    let path_prefix = if path.starts_with('/') { "" } else { "/ofs" };
    let endpoint = format!("{scheme}://{host}{path_prefix}{path}");
    let uri = endpoint
        .parse::<Uri>()
        .map_err(|_| OfsError::InvalidEndpoint)?;
    let authority = uri.authority().ok_or(OfsError::InvalidEndpoint)?;
    let host = authority.host();
    if host.is_empty()
        || (host.contains(['[', ']', ':'])
            && !host
                .strip_prefix('[')
                .and_then(|host| host.strip_suffix(']'))
                .is_some_and(|host| host.parse::<Ipv6Addr>().is_ok()))
    {
        return Err(OfsError::InvalidEndpoint);
    }
    match authority.as_str().strip_prefix(host) {
        Some("") => {}
        Some(port)
            if port.strip_prefix(':').is_some_and(|port| {
                port.bytes().all(|digit| digit.is_ascii_digit()) && port.parse::<u16>().is_ok()
            }) => {}
        _ => return Err(OfsError::InvalidEndpoint),
    }
    Ok(endpoint)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum OfsControl {
    Play(bool),
    Seek(TimeSpan),
    Speed(f64),
}

impl OfsControl {
    fn encode(self) -> Result<Message, OfsError> {
        let (name, key, value) = match self {
            Self::Play(playing) => ("change_play", "playing", playing.to_string()),
            Self::Seek(position) => ("change_time", "time", format!("{:.4}", position.seconds())),
            Self::Speed(speed) if speed.is_finite() && speed > 0.0 => {
                ("change_playbackspeed", "speed", format!("{speed:.4}"))
            }
            Self::Speed(_) => return Err(OfsError::InvalidSpeed),
        };
        Ok(control_frame(name, key, &value))
    }
}

fn control_frame(name: &str, key: &str, value: &str) -> Message {
    let text =
        format!(r#"{{ "type": "command", "name": "{name}", "data": {{ "{key}": {value} }} }}"#);
    Message::Text(text.into())
}

#[derive(Debug, PartialEq)]
pub enum OfsEvent {
    Reset,
    Path(String),
    Playing(bool),
    Duration(TimeSpan),
    Position(TimeSpan),
    Speed(f64),
    Script {
        name: String,
        contents: Map<String, Value>,
    },
    RemoveScript {
        name: String,
    },
    /// `funscript_append` from an `ofs-ws-extended` peer: actions to add to
    /// the end of a live script, in ascending order, as positions in seconds
    /// and values from 0 to 1.
    AppendScript {
        name: String,
        actions: Vec<Keyframe>,
    },
    /// The peer answered the `ofs-ws-extended` hello. A peer that answers
    /// both hellos sends this twice.
    Peer(native::NativePeer),
    /// An `ofs-ws-extended` peer asked to move an output's travel range.
    SetRange(native::RangeRequest),
    /// `script_source` from the IVE bridge: where the loaded script came
    /// from, such as its URL.
    ScriptSource(String),
}

#[derive(Deserialize)]
struct Envelope {
    #[serde(rename = "type")]
    kind: String,
    name: String,
    data: Map<String, Value>,
}

fn decode_event(text: &str) -> Option<OfsEvent> {
    let Envelope {
        kind,
        name,
        mut data,
    } = serde_json::from_str(text).ok()?;
    if !kind.eq_ignore_ascii_case("event") {
        return None;
    }
    let event = match name.as_str() {
        "project_change" => OfsEvent::Reset,
        "media_change" => match take_name(data.remove("path")) {
            Some(path) => OfsEvent::Path(path),
            None => OfsEvent::Reset,
        },
        "play_change" => OfsEvent::Playing(data.get("playing")?.as_bool()?),
        "duration_change" => OfsEvent::Duration(seconds(data.get("duration")?)?),
        "time_change" => OfsEvent::Position(seconds(data.get("time")?)?),
        "playbackspeed_change" => {
            let speed = data.get("speed")?.as_f64()?;
            if speed <= 0.0 || !speed.is_finite() {
                return None;
            }
            OfsEvent::Speed(speed)
        }
        "funscript_change" => {
            let name = script_name(data.remove("name"))?;
            let Value::Object(contents) = data.remove("funscript")? else {
                return None;
            };
            OfsEvent::Script { name, contents }
        }
        "funscript_remove" => OfsEvent::RemoveScript {
            name: script_name(data.remove("name"))?,
        },
        "funscript_append" => OfsEvent::AppendScript {
            name: script_name(data.remove("name"))?,
            actions: appended_actions(data.remove("actions")?)?,
        },
        "device_hello" => OfsEvent::Peer(native::decode_peer(data, native::Dialect::Current)?),
        "fapland_hello" => OfsEvent::Peer(native::decode_peer(data, native::Dialect::Legacy)?),
        "device_set_range" | "fapland_set_range" => OfsEvent::SetRange(native::decode_range(data)?),
        "script_source" => OfsEvent::ScriptSource(take_name(data.remove("url"))?),
        _ => return None,
    };
    Some(event)
}

/// Whether one OFS WebSocket message decodes to an event, for the
/// `ofs_message` fuzz target.
#[cfg(feature = "fuzz")]
pub fn fuzz_message(text: &str) -> bool {
    decode_event(text).is_some()
}

fn seconds(value: &Value) -> Option<TimeSpan> {
    let value = value.as_f64()?;
    if value < 0.0 {
        return None;
    }
    TimeSpan::from_seconds(value).ok()
}

fn take_name(value: Option<Value>) -> Option<String> {
    match value? {
        Value::String(name) if !name.trim().is_empty() => Some(name),
        _ => None,
    }
}

fn script_name(value: Option<Value>) -> Option<String> {
    let mut name = take_name(value)?;
    const EXTENSION: &str = ".funscript";
    let suffix = name.len().saturating_sub(EXTENSION.len());
    if !name
        .get(suffix..)
        .is_some_and(|suffix| suffix.eq_ignore_ascii_case(EXTENSION))
    {
        name.push_str(EXTENSION);
    }
    Some(name)
}

/// The most actions one `funscript_append` may carry.
const MAX_APPENDED_ACTIONS: usize = 1000;

/// The valid actions of a `funscript_append`, in order. Entries without a
/// finite `at` of at least 0 ms or a `pos` from 0 to 100 are dropped, as is
/// each action that is not later than the one before it. Comparing with the
/// script's last action is up to the script's owner.
fn appended_actions(actions: Value) -> Option<Vec<Keyframe>> {
    let Value::Array(actions) = actions else {
        return None;
    };
    if !(1..=MAX_APPENDED_ACTIONS).contains(&actions.len()) {
        return None;
    }
    let mut frames: Vec<Keyframe> = Vec::with_capacity(actions.len());
    for action in &actions {
        let number = |key| {
            action
                .get(key)
                .and_then(Value::as_f64)
                .filter(|value| value.is_finite())
        };
        let (Some(at), Some(pos)) = (number("at"), number("pos")) else {
            continue;
        };
        if at < 0.0 || !(0.0..=100.0).contains(&pos) {
            continue;
        }
        let frame = Keyframe::new(at / 1000.0, pos / 100.0);
        if frames
            .last()
            .is_none_or(|last| frame.position > last.position)
        {
            frames.push(frame);
        }
    }
    (!frames.is_empty()).then_some(frames)
}

#[derive(Clone, Debug)]
pub struct OfsClient {
    outgoing: CommandSender<Message, OfsError>,
    /// Set once the peer answers `device_hello`; until then it gets the
    /// earlier names.
    current_names: Arc<AtomicBool>,
}

impl OfsClient {
    /// Admit controls synchronously to preserve the originating UI order.
    pub fn queue(&self, control: OfsControl) -> Result<OfsReply, OfsError> {
        self.enqueue(control.encode()?)
    }

    /// Existing plugin messages reach the original writer's unquoted F4 output,
    /// including signed zero and non-finite values.
    pub fn queue_media_message(&self, control: OfsControl) -> Result<OfsReply, OfsError> {
        let (name, key, value) = match control {
            OfsControl::Play(_) => return self.queue(control),
            OfsControl::Seek(time) => ("change_time", "time", time.seconds()),
            OfsControl::Speed(speed) => ("change_playbackspeed", "speed", speed),
        };
        let mut units = Vec::new();
        NumberSymbols::default().append_fixed(&mut units, value, 4);
        let value = String::from_utf16_lossy(&units);
        self.enqueue(control_frame(name, key, &value))
    }

    /// Offers the `ofs-ws-extended` extension under its current and its
    /// earlier hello. Peers without it ignore both commands.
    pub fn queue_hello(&self, version: &str) -> Result<OfsReply, OfsError> {
        let [current, earlier] = native::hellos(version);
        self.enqueue(current)?;
        self.enqueue(earlier)
    }

    /// Sends `state` under the names of the hello the peer answered.
    pub fn queue_state(&self, state: &native::NativeState) -> Result<OfsReply, OfsError> {
        self.enqueue(native::state(state, self.dialect()))
    }

    /// The names the peer expects: the current ones once it answered
    /// `device_hello`, else the earlier ones.
    pub fn dialect(&self) -> native::Dialect {
        if self.current_names.load(Ordering::Acquire) {
            native::Dialect::Current
        } else {
            native::Dialect::Legacy
        }
    }

    fn enqueue(&self, frame: Message) -> Result<OfsReply, OfsError> {
        self.outgoing
            .queue(frame)
            .map(OfsReply)
            .ok_or(OfsError::Disconnected)
    }
}

#[derive(Debug)]
pub struct OfsReply(Reply<OfsError>);

impl OfsReply {
    pub async fn wait(self) -> Result<(), OfsError> {
        self.0.await.map_err(|_| OfsError::Disconnected)?
    }
}

#[derive(Debug)]
pub struct OfsSession {
    task: SourceTask<OfsError>,
    client: OfsClient,
}

impl OfsSession {
    pub async fn connect(endpoint: &str) -> Result<(Self, mpsc::Receiver<OfsEvent>), OfsError> {
        let endpoint = normalize_endpoint(endpoint)?;
        // Plain endpoints must not depend on the platform certificate store.
        let connector = if endpoint.starts_with("wss:") {
            let config = crate::tls::client_config().map_err(WebSocketError::Io)?;
            Some(Connector::Rustls(config))
        } else {
            Some(Connector::Plain)
        };
        let connect = connect_async_tls_with_config(endpoint, None, false, connector);
        let (socket, _) = timeout(IO_TIMEOUT, connect)
            .await
            .map_err(|_| OfsError::Timeout)??;
        let (outgoing, commands) = CommandSender::channel();
        let (events, incoming) = mpsc::channel(EVENT_CAPACITY);
        let current_names = Arc::new(AtomicBool::new(false));
        let names = current_names.clone();
        let task = SourceTask::spawn(|stop| async move {
            let (mut writer, reader) = socket.split();
            // Unlike the other sources, no arm is preferred.
            let result = tokio::select! {
                _ = stop.cancelled() => Ok(()),
                _ = events.closed() => Ok(()),
                result = read(reader, &events, &names) => result,
                result = write(&mut writer, commands) => result,
            };
            let _ = timeout(CLOSE_TIMEOUT, writer.close()).await;
            result
        });
        Ok((
            Self {
                client: OfsClient {
                    outgoing,
                    current_names,
                },
                task,
            },
            incoming,
        ))
    }

    pub fn client(&self) -> OfsClient {
        self.client.clone()
    }

    pub async fn shutdown(self) -> Result<(), OfsError> {
        self.task.shutdown().await
    }
}

async fn write(
    socket: &mut SplitSink<Socket, Message>,
    mut commands: Commands<Message, OfsError>,
) -> Result<(), OfsError> {
    while let Some(Command {
        control: frame,
        reply,
    }) = commands.recv().await
    {
        let result = timeout(IO_TIMEOUT, socket.send(frame))
            .await
            .map_err(|_| OfsError::Timeout)
            .and_then(|result| result.map_err(OfsError::from));
        let sent = result.is_ok();
        let _ = reply.send(result);
        if !sent {
            return Err(OfsError::Disconnected);
        }
    }
    Ok(())
}

async fn read(
    mut socket: SplitStream<Socket>,
    events: &mpsc::Sender<OfsEvent>,
    current_names: &AtomicBool,
) -> Result<(), OfsError> {
    while let Some(message) = socket.next().await {
        match message? {
            Message::Text(text) => {
                let event = decode_event(text.as_ref());
                // A peer that answers both hellos keeps the current names,
                // whichever answer comes first.
                if let Some(OfsEvent::Peer(peer)) = &event
                    && peer.dialect == native::Dialect::Current
                {
                    current_names.store(true, Ordering::Release);
                }
                if let Some(event) = event
                    && events.send(event).await.is_err()
                {
                    break;
                }
            }
            Message::Close(_) => break,
            // Tungstenite queues control replies and flushes them on its next
            // read or write. Only text envelopes go to the playback owner.
            _ => {}
        }
    }
    Ok(())
}
