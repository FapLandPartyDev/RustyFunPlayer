//! A Buttplug server in place of Intiface: programs that only drive devices
//! through Intiface connect here, see one device for each relayed axis, and
//! move those axes. Message shapes follow Intiface Engine 5 for protocol
//! versions 1 to 4.

use std::{
    io,
    net::{Ipv4Addr, SocketAddr},
    sync::Arc,
};

use futures_util::{SinkExt, StreamExt};
use rfp_core::axis::AxisId;
use serde_json::{Map, Value, json};
use tokio::{
    net::{TcpListener, TcpStream},
    sync::watch,
};
use tokio_tungstenite::tungstenite::Message;
use tokio_util::sync::CancellationToken;

use super::{
    MotionSink, is_intensity, stop,
    web_pages::{self, PageGate},
};
use crate::session_task::SourceTask;

/// The port programs expect Intiface on.
pub const DEFAULT_PORT: u16 = 12345;
const SERVER_NAME: &str = "RustyFunPlayer";
const NEWEST_VERSION: u64 = 4;
/// The steps of every output, four decimal places as in TCode.
const STEPS: u64 = 9999;
/// The longest timed move, as Intiface's TCode devices allow.
const LONGEST_MOVE: u64 = 99_999;

const ERROR_INIT: u8 = 1;
const ERROR_MESSAGE: u8 = 3;
const ERROR_DEVICE: u8 = 4;

#[derive(Debug, thiserror::Error)]
pub enum RelayError {
    #[error("Port {0} is in use. Close Intiface or the program using it, or choose another port")]
    InUse(u16),
    #[error("Cannot listen on port {port}: {source}")]
    Bind { port: u16, source: io::Error },
}

/// The running server. Dropping it disconnects every program.
#[derive(Debug)]
pub struct IntifaceRelay {
    port: u16,
    clients: watch::Receiver<Vec<String>>,
    _task: SourceTask<io::Error>,
    _listening: super::Listening,
}

impl IntifaceRelay {
    /// Listens on the loopback interface for programs that move `axes`. Web
    /// pages connect once `pages` admits them.
    pub async fn start(
        port: u16,
        axes: Vec<AxisId>,
        sink: Arc<dyn MotionSink>,
        pages: Arc<dyn PageGate>,
    ) -> Result<Self, RelayError> {
        Self::start_with(port, axes, sink, pages, from_this_process).await
    }

    /// Like [`Self::start`], telling this process's own connections by `own`.
    async fn start_with(
        port: u16,
        axes: Vec<AxisId>,
        sink: Arc<dyn MotionSink>,
        pages: Arc<dyn PageGate>,
        own: fn(SocketAddr) -> bool,
    ) -> Result<Self, RelayError> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))
            .await
            .map_err(|source| match source.kind() {
                io::ErrorKind::AddrInUse => RelayError::InUse(port),
                _ => RelayError::Bind { port, source },
            })?;
        let port = listener
            .local_addr()
            .map_err(|source| RelayError::Bind { port, source })?
            .port();
        let (clients, watcher) = watch::channel(Vec::new());
        let devices: Arc<[AxisId]> = axes.into();
        let task = SourceTask::spawn(move |stop| async move {
            serve(listener, devices, sink, pages, Arc::new(clients), own, stop).await;
            Ok(())
        });
        Ok(Self {
            port,
            clients: watcher,
            _task: task,
            _listening: super::Listening::new(super::Protocol::Tcp, port),
        })
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    /// The names of the connected programs, as they introduced themselves.
    pub fn subscribe(&self) -> watch::Receiver<Vec<String>> {
        self.clients.clone()
    }
}

async fn serve(
    listener: TcpListener,
    devices: Arc<[AxisId]>,
    sink: Arc<dyn MotionSink>,
    pages: Arc<dyn PageGate>,
    clients: Arc<watch::Sender<Vec<String>>>,
    own: fn(SocketAddr) -> bool,
    stop: CancellationToken,
) {
    // The output retries on its own, so one warning is enough.
    let warning = std::sync::Once::new();
    loop {
        let (stream, peer) = tokio::select! {
            () = stop.cancelled() => return,
            accepted = listener.accept() => match accepted {
                Ok(accepted) => accepted,
                Err(error) => {
                    log::warn!("The Intiface relay cannot accept a program: {error}");
                    continue;
                }
            },
        };
        let own_client = own(peer);
        if own_client {
            warning.call_once(|| {
                log::warn!("The Intiface relay refuses RustyFunPlayer's own Intiface output");
            });
        }
        let session = Session::new(devices.clone(), sink.clone(), own_client);
        let pages = pages.clone();
        let clients = clients.clone();
        let stop = stop.clone();
        tokio::spawn(async move {
            tokio::select! {
                () = stop.cancelled() => {}
                () = client(stream, session, &*pages, &clients) => {}
            }
        });
    }
}

async fn client(
    stream: TcpStream,
    mut session: Session,
    pages: &dyn PageGate,
    clients: &watch::Sender<Vec<String>>,
) {
    let Some(socket) = web_pages::accept(stream, pages).await else {
        return;
    };
    let (mut writer, mut reader) = socket.split();
    let mut name = None;
    while let Some(Ok(message)) = reader.next().await {
        // A close frame ends the stream after it.
        let Message::Text(text) = message else {
            continue;
        };
        let frames = session.receive(&text);
        if name.is_none()
            && let Some(client) = session.client.clone()
        {
            log::info!("{client} connected to the Intiface relay");
            clients.send_modify(|clients| clients.push(client.clone()));
            name = Some(client);
        }
        for frame in frames {
            if writer.send(Message::Text(frame.into())).await.is_err() {
                break;
            }
        }
    }
    // As Intiface does, a program that leaves stops its devices.
    session.stop_all();
    if let Some(name) = name {
        log::info!("{name} left the Intiface relay");
        clients.send_modify(|clients| {
            if let Some(index) = clients.iter().position(|client| *client == name) {
                clients.remove(index);
            }
        });
    }
}

fn from_this_process(peer: SocketAddr) -> bool {
    super::from_this_process(super::Protocol::Tcp, peer)
}

/// One program's conversation, apart from the socket.
struct Session {
    devices: Arc<[AxisId]>,
    sink: Arc<dyn MotionSink>,
    version: Option<u64>,
    client: Option<String>,
    /// Whether this process connected, as RustyFunPlayer's own Intiface
    /// output would: it would play the motion it sends back into the axes.
    own: bool,
}

impl Session {
    fn new(devices: Arc<[AxisId]>, sink: Arc<dyn MotionSink>, own: bool) -> Self {
        Self {
            devices,
            sink,
            version: None,
            client: None,
            own,
        }
    }

    /// Answers one frame of messages. Each frame of the result is sent on
    /// its own, after the replies to the frame.
    fn receive(&mut self, text: &str) -> Vec<String> {
        let messages = match serde_json::from_str::<Value>(text) {
            Ok(Value::Array(messages)) => messages,
            _ => {
                return vec![frame([error(
                    0,
                    ERROR_MESSAGE,
                    "Messages must be a JSON array",
                )])];
            }
        };
        let mut replies = Vec::new();
        let mut events = Vec::new();
        for message in &messages {
            let Some((kind, body)) = message
                .as_object()
                .filter(|message| message.len() == 1)
                .and_then(|message| message.iter().next())
            else {
                replies.push(error(0, ERROR_MESSAGE, "A message must have one type"));
                continue;
            };
            let id = body.get("Id").and_then(Value::as_u64).unwrap_or(0);
            let reply = match self.handle(kind, body, &mut events) {
                Ok(Some(reply)) => reply,
                Ok(None) => ok(id),
                Err((code, message)) => error(id, code, &message),
            };
            replies.push(reply);
        }
        let mut frames = vec![frame(replies)];
        frames.extend(events.into_iter().map(|event| frame([event])));
        frames
    }

    fn handle(
        &mut self,
        kind: &str,
        body: &Value,
        events: &mut Vec<Value>,
    ) -> Result<Option<Value>, (u8, String)> {
        let id = body.get("Id").and_then(Value::as_u64).unwrap_or(0);
        if self.own {
            return Err((
                ERROR_INIT,
                "RustyFunPlayer's own Intiface output cannot use its relay: the motion would \
                 return to the axes it plays"
                    .into(),
            ));
        }
        if kind == "RequestServerInfo" {
            return self.introduce(id, body).map(Some);
        }
        let Some(version) = self.version else {
            return Err((ERROR_INIT, "Send RequestServerInfo first".into()));
        };
        match kind {
            "Ping" | "StopScanning" => Ok(None),
            "StartScanning" => {
                // Every device is there from the start.
                events.push(json!({ "ScanningFinished": { "Id": 0 } }));
                Ok(None)
            }
            "RequestDeviceList" => Ok(Some(json!({
                "DeviceList": { "Id": id, "Devices": self.device_list(version) }
            }))),
            "OutputCmd" => self.output(body).map(|()| None),
            "LinearCmd" => self.linear(body).map(|()| None),
            "ScalarCmd" => self.scalar(body).map(|()| None),
            "VibrateCmd" => self.vibrate(body).map(|()| None),
            "StopCmd" => {
                if body.get("Outputs").and_then(Value::as_bool) != Some(false) {
                    match body.get("DeviceIndex").filter(|index| !index.is_null()) {
                        Some(_) => stop(&*self.sink, self.device(body)?),
                        None => self.stop_all(),
                    }
                }
                Ok(None)
            }
            "StopDeviceCmd" => {
                stop(&*self.sink, self.device(body)?);
                Ok(None)
            }
            "StopAllDevices" => {
                self.stop_all();
                Ok(None)
            }
            "InputCmd"
            | "SensorReadCmd"
            | "SensorSubscribeCmd"
            | "SensorUnsubscribeCmd"
            | "BatteryLevelCmd"
            | "RSSILevelCmd"
            | "RotateCmd" => Err((
                ERROR_DEVICE,
                format!("The relayed devices do not support {kind}"),
            )),
            _ => Err((ERROR_MESSAGE, format!("Unknown message {kind}"))),
        }
    }

    fn introduce(&mut self, id: u64, body: &Value) -> Result<Value, (u8, String)> {
        let version = body
            .get("ProtocolVersionMajor")
            .or_else(|| body.get("MessageVersion"))
            .and_then(Value::as_u64)
            .unwrap_or(0);
        if version == 0 || version > NEWEST_VERSION {
            return Err((
                ERROR_INIT,
                format!(
                    "The relay speaks Buttplug protocol versions 1 to {NEWEST_VERSION}, not {version}"
                ),
            ));
        }
        self.version = Some(version);
        self.client = Some(
            body.get("ClientName")
                .and_then(Value::as_str)
                .filter(|name| !name.is_empty())
                .unwrap_or("A program")
                .to_owned(),
        );
        Ok(if version >= 4 {
            json!({ "ServerInfo": {
                "Id": id,
                "MaxPingTime": 0,
                "ProtocolVersionMajor": version,
                "ProtocolVersionMinor": 0,
                "ServerName": SERVER_NAME,
            }})
        } else {
            json!({ "ServerInfo": {
                "Id": id,
                "MaxPingTime": 0,
                "MessageVersion": version,
                "ServerName": SERVER_NAME,
            }})
        })
    }

    fn device_list(&self, version: u64) -> Value {
        let devices = self.devices.iter().enumerate().map(|(index, &axis)| {
            let name = format!("{SERVER_NAME} {axis}");
            let intensity = is_intensity(axis);
            match version {
                4.. => {
                    let output = if intensity {
                        json!({ "Vibrate": { "Value": [0, STEPS] } })
                    } else {
                        json!({
                            "HwPositionWithDuration": {
                                "Duration": [0, LONGEST_MOVE],
                                "Value": [0, STEPS],
                            },
                            "Position": { "Value": [0, STEPS] },
                        })
                    };
                    (
                        index,
                        json!({
                            "DeviceFeatures": { "0": {
                                "FeatureDescription": axis.to_string(),
                                "FeatureIndex": 0,
                                "Output": output,
                            }},
                            "DeviceIndex": index,
                            "DeviceMessageTimingGap": 0,
                            "DeviceName": name,
                        }),
                    )
                }
                3 => {
                    let actuator = |kind| {
                        json!([{
                            "ActuatorType": kind,
                            "FeatureDescriptor": axis.to_string(),
                            "StepCount": STEPS,
                        }])
                    };
                    let messages = if intensity {
                        json!({ "ScalarCmd": actuator("Vibrate"), "StopDeviceCmd": {} })
                    } else {
                        json!({
                            "LinearCmd": actuator("Position"),
                            "ScalarCmd": actuator("Position"),
                            "StopDeviceCmd": {},
                        })
                    };
                    (
                        index,
                        json!({
                            "DeviceIndex": index,
                            "DeviceMessageTimingGap": 0,
                            "DeviceMessages": messages,
                            "DeviceName": name,
                        }),
                    )
                }
                _ => {
                    let command = if intensity { "VibrateCmd" } else { "LinearCmd" };
                    let mut messages = Map::new();
                    messages.insert(
                        command.into(),
                        json!({ "FeatureCount": 1, "StepCount": [STEPS] }),
                    );
                    messages.insert("StopDeviceCmd".into(), json!({}));
                    (
                        index,
                        json!({
                            "DeviceIndex": index,
                            "DeviceMessages": messages,
                            "DeviceName": name,
                        }),
                    )
                }
            }
        });
        if version >= 4 {
            Value::Object(
                devices
                    .map(|(index, device)| (index.to_string(), device))
                    .collect::<Map<_, _>>(),
            )
        } else {
            Value::Array(devices.map(|(_, device)| device).collect())
        }
    }

    fn device(&self, body: &Value) -> Result<AxisId, (u8, String)> {
        body.get("DeviceIndex")
            .and_then(Value::as_u64)
            .and_then(|index| self.devices.get(usize::try_from(index).ok()?))
            .copied()
            .ok_or_else(|| (ERROR_DEVICE, "No device has that index".into()))
    }

    fn stop_all(&self) {
        if self.version.is_some() {
            for &axis in self.devices.iter() {
                stop(&*self.sink, axis);
            }
        }
    }

    fn output(&self, body: &Value) -> Result<(), (u8, String)> {
        let axis = self.device(body)?;
        if body.get("FeatureIndex").and_then(Value::as_u64) != Some(0) {
            return Err((
                ERROR_DEVICE,
                "The device has one feature, of index 0".into(),
            ));
        }
        let Some((kind, command)) = body
            .get("Command")
            .and_then(Value::as_object)
            .filter(|command| command.len() == 1)
            .and_then(|command| command.iter().next())
        else {
            return Err((ERROR_MESSAGE, "OutputCmd needs one command".into()));
        };
        let value = command
            .get("Value")
            .and_then(Value::as_u64)
            .filter(|&value| value <= STEPS)
            .ok_or_else(|| (ERROR_DEVICE, format!("Values run from 0 to {STEPS}")))?;
        let duration = match (kind.as_str(), is_intensity(axis)) {
            ("HwPositionWithDuration", false) => command
                .get("Duration")
                .and_then(Value::as_u64)
                .ok_or_else(|| {
                    (
                        ERROR_MESSAGE,
                        "HwPositionWithDuration needs a Duration".into(),
                    )
                })?,
            ("Position", false) | ("Vibrate", true) => 0,
            _ => {
                return Err((
                    ERROR_DEVICE,
                    format!("{SERVER_NAME} {axis} does not support {kind}"),
                ));
            }
        };
        self.sink
            .transition(axis, value as f64 / STEPS as f64, duration as f64 / 1000.0);
        Ok(())
    }

    fn linear(&self, body: &Value) -> Result<(), (u8, String)> {
        let axis = self.position_device(body)?;
        for vector in features(body, "Vectors")? {
            let position = fraction(vector, "Position")?;
            let duration = vector
                .get("Duration")
                .and_then(Value::as_f64)
                .filter(|duration| *duration >= 0.0)
                .ok_or_else(|| (ERROR_MESSAGE, "A vector needs a Duration".into()))?;
            self.sink.transition(axis, position, duration / 1000.0);
        }
        Ok(())
    }

    fn scalar(&self, body: &Value) -> Result<(), (u8, String)> {
        let axis = self.device(body)?;
        let expected = if is_intensity(axis) {
            "Vibrate"
        } else {
            "Position"
        };
        for scalar in features(body, "Scalars")? {
            if scalar.get("ActuatorType").and_then(Value::as_str) != Some(expected) {
                return Err((
                    ERROR_DEVICE,
                    format!("{SERVER_NAME} {axis} is a {expected} actuator"),
                ));
            }
            self.sink.transition(axis, fraction(scalar, "Scalar")?, 0.0);
        }
        Ok(())
    }

    fn vibrate(&self, body: &Value) -> Result<(), (u8, String)> {
        let axis = self.device(body)?;
        if !is_intensity(axis) {
            return Err((
                ERROR_DEVICE,
                format!("{SERVER_NAME} {axis} does not vibrate"),
            ));
        }
        for speed in features(body, "Speeds")? {
            self.sink.transition(axis, fraction(speed, "Speed")?, 0.0);
        }
        Ok(())
    }

    fn position_device(&self, body: &Value) -> Result<AxisId, (u8, String)> {
        let axis = self.device(body)?;
        if is_intensity(axis) {
            return Err((ERROR_DEVICE, format!("{SERVER_NAME} {axis} is not linear")));
        }
        Ok(axis)
    }
}

/// The entries of a command's feature list, each of which must address
/// feature 0, the only one a relayed device has.
fn features<'a>(body: &'a Value, key: &str) -> Result<&'a [Value], (u8, String)> {
    let entries = body
        .get(key)
        .and_then(Value::as_array)
        .ok_or_else(|| (ERROR_MESSAGE, format!("The command needs {key}")))?;
    if entries
        .iter()
        .any(|entry| entry.get("Index").and_then(Value::as_u64) != Some(0))
    {
        return Err((
            ERROR_DEVICE,
            "The device has one feature, of index 0".into(),
        ));
    }
    Ok(entries)
}

fn fraction(entry: &Value, key: &str) -> Result<f64, (u8, String)> {
    entry
        .get(key)
        .and_then(Value::as_f64)
        .filter(|value| (0.0..=1.0).contains(value))
        .ok_or_else(|| (ERROR_MESSAGE, format!("{key} runs from 0 to 1")))
}

fn ok(id: u64) -> Value {
    json!({ "Ok": { "Id": id } })
}

fn error(id: u64, code: u8, message: &str) -> Value {
    json!({ "Error": { "Id": id, "ErrorCode": code, "ErrorMessage": message } })
}

fn frame(messages: impl IntoIterator<Item = Value>) -> String {
    Value::Array(messages.into_iter().collect()).to_string()
}

#[cfg(test)]
mod tests;
