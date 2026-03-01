//! The `ofs-ws-extended` extension of the OFS WebSocket API, see
//! <https://github.com/FapLandPartyDev/funlink/blob/main/OFS-WS-EXTENDED.md>.
//!
//! The client opens with `device_hello` and, for FapLand releases from before
//! the specification, `rfp_hello`. A peer that answers with `device_hello`, or
//! with the earlier `fapland_hello`, receives `device_state` (earlier
//! `rfp_state`) snapshots of the connected outputs and may adjust their travel
//! ranges. OpenFunscripter and older FapLand bridges ignore the hellos, so the
//! session keeps plain OFS behavior with them.

use rfp_core::axis::AxisId;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use tokio_tungstenite::tungstenite::Message;

pub const PROTOCOL: u32 = 1;

/// Optional capabilities listed in `device_hello`: `funscript_append` lets the
/// peer extend a live script without replacing it.
pub const FEATURES: &[&str] = &["funscript_append"];

/// The message names a peer expects for the rest of its session.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Dialect {
    /// FapLand's names from before the specification, such as `rfp_state`.
    #[default]
    Legacy,
    /// The specification's names, such as `device_state`.
    Current,
}

/// The peer that answered the hello.
#[derive(Clone, Debug, PartialEq)]
pub struct NativePeer {
    pub application: String,
    pub version: Option<String>,
    pub protocol: u32,
    /// The names of the hello the peer answered with.
    pub dialect: Dialect,
}

/// A peer request to move both travel bounds of one output axis.
#[derive(Clone, Debug, PartialEq)]
pub struct RangeRequest {
    pub output: String,
    pub axis: AxisId,
    pub minimum: f64,
    pub maximum: f64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum OutputStatus {
    Connected,
    Connecting,
    Disconnecting,
    Disconnected,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct OutputAxisState {
    #[serde(serialize_with = "axis_text")]
    pub axis: AxisId,
    pub enabled: bool,
    pub minimum: f64,
    pub maximum: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct OutputState {
    /// Stable within a session, for example `serial:0`.
    pub id: String,
    pub kind: String,
    pub detail: Option<String>,
    pub status: OutputStatus,
    pub error: Option<String>,
    pub rate: Option<i32>,
    pub axes: Vec<OutputAxisState>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AxisState {
    #[serde(serialize_with = "axis_text")]
    pub axis: AxisId,
    pub name: String,
    pub script: Option<String>,
    pub motion_provider: Option<String>,
    #[serde(serialize_with = "optional_axis_text")]
    pub link: Option<AxisId>,
    /// An axis blends toward its script after a seek or media change.
    pub syncing: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PlaybackState {
    pub media: Option<String>,
    pub playing: bool,
    pub position: Option<f64>,
    pub duration: Option<f64>,
    pub speed: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct NativeState {
    pub outputs: Vec<OutputState>,
    pub axes: Vec<AxisState>,
    pub playback: PlaybackState,
}

impl NativeState {
    /// Compares everything except the advancing media position, which alone
    /// only needs a periodic refresh.
    pub fn same_except_position(&self, other: &Self) -> bool {
        let position = |state: &Self| PlaybackState {
            position: None,
            ..state.playback.clone()
        };
        self.outputs == other.outputs
            && self.axes == other.axes
            && position(self) == position(other)
    }
}

fn axis_text<S: serde::Serializer>(axis: &AxisId, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.collect_str(axis)
}

fn optional_axis_text<S: serde::Serializer>(
    axis: &Option<AxisId>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    match axis {
        Some(axis) => serializer.collect_str(axis),
        None => serializer.serialize_none(),
    }
}

fn command(name: &str, data: impl Serialize) -> Message {
    #[derive(Serialize)]
    struct Envelope<'a, T> {
        #[serde(rename = "type")]
        kind: &'static str,
        name: &'a str,
        data: T,
    }
    let text = serde_json::to_string(&Envelope {
        kind: "command",
        name,
        data,
    })
    .unwrap_or_default();
    Message::Text(text.into())
}

/// The hello under its current and its earlier name, so FapLand releases
/// from before the specification answer too. Only `device_hello` lists the
/// optional features; the earlier hello stays as those releases know it.
pub(super) fn hellos(version: &str) -> [Message; 2] {
    #[derive(Serialize)]
    struct Hello<'a> {
        protocol: u32,
        application: &'static str,
        version: &'a str,
        #[serde(skip_serializing_if = "Option::is_none")]
        features: Option<&'static [&'static str]>,
    }
    let hello = |features| Hello {
        protocol: PROTOCOL,
        application: "RustyFunPlayer",
        version,
        features,
    };
    [
        command("device_hello", hello(Some(FEATURES))),
        command("rfp_hello", hello(None)),
    ]
}

pub(super) fn state(state: &NativeState, dialect: Dialect) -> Message {
    let name = match dialect {
        Dialect::Current => "device_state",
        Dialect::Legacy => "rfp_state",
    };
    command(name, state)
}

#[derive(Deserialize)]
struct PeerData {
    application: String,
    version: Option<String>,
    protocol: u32,
}

#[derive(Deserialize)]
struct RangeData {
    output: String,
    axis: String,
    minimum: f64,
    maximum: f64,
}

pub(super) fn decode_peer(data: Map<String, Value>, dialect: Dialect) -> Option<NativePeer> {
    let PeerData {
        application,
        version,
        protocol,
    } = serde_json::from_value(Value::Object(data)).ok()?;
    (protocol >= 1).then_some(NativePeer {
        application,
        version,
        protocol,
        dialect,
    })
}

pub(super) fn decode_range(data: Map<String, Value>) -> Option<RangeRequest> {
    let RangeData {
        output,
        axis,
        minimum,
        maximum,
    } = serde_json::from_value(Value::Object(data)).ok()?;
    let valid = |value: f64| (0.0..=1.0).contains(&value);
    (valid(minimum) && valid(maximum) && minimum < maximum).then_some(())?;
    Some(RangeRequest {
        output,
        axis: axis.parse().ok()?,
        minimum,
        maximum,
    })
}
