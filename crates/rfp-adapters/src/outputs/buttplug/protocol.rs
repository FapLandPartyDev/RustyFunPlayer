//! Buttplug v3 wire messages. Actuator indexes are local to each command list.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ActuatorType {
    Scalar(String),
    Rotate,
    Linear,
}

impl ActuatorType {
    pub fn label(&self) -> &str {
        match self {
            Self::Scalar(kind) => kind,
            Self::Rotate => "Rotate",
            Self::Linear => "Linear",
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
pub struct Actuator {
    pub index: u32,
    pub kind: ActuatorType,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Device {
    /// Connection-local identity. Intiface can reuse a numeric index.
    pub registration: u64,
    pub index: u32,
    pub name: String,
    pub display_name: Option<String>,
    pub actuators: Vec<Actuator>,
    pub(super) linear_steps: Vec<u32>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(super) struct WireDevice {
    device_index: u32,
    device_name: String,
    device_display_name: Option<String>,
    device_messages: DeviceMessages,
}

impl From<WireDevice> for Device {
    fn from(device: WireDevice) -> Self {
        let DeviceMessages {
            scalar_cmd,
            rotate_cmd,
            linear_cmd,
        } = device.device_messages;
        let actuators = scalar_cmd
            .into_iter()
            .enumerate()
            .map(|(index, scalar)| Actuator {
                index: index as u32,
                kind: ActuatorType::Scalar(scalar.actuator_type),
            })
            .chain((0..rotate_cmd.len()).map(|index| Actuator {
                index: index as u32,
                kind: ActuatorType::Rotate,
            }))
            .chain((0..linear_cmd.len()).map(|index| Actuator {
                index: index as u32,
                kind: ActuatorType::Linear,
            }))
            .collect();
        Self {
            registration: 0,
            index: device.device_index,
            name: device.device_name,
            display_name: device.device_display_name,
            actuators,
            linear_steps: linear_cmd.into_iter().map(|info| info.step_count).collect(),
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct DeviceMessages {
    #[serde(default)]
    scalar_cmd: Vec<ScalarInfo>,
    #[serde(default)]
    rotate_cmd: Vec<serde::de::IgnoredAny>,
    #[serde(default)]
    linear_cmd: Vec<LinearInfo>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ScalarInfo {
    actuator_type: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct LinearInfo {
    step_count: u32,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all_fields = "PascalCase")]
pub(super) enum Incoming {
    ServerInfo {
        id: u32,
        max_ping_time: u32,
        message_version: u32,
    },
    DeviceList {
        id: u32,
        devices: Vec<WireDevice>,
    },
    DeviceAdded(WireDevice),
    DeviceRemoved {
        device_index: u32,
    },
    ScanningFinished {},
    Ok {
        id: u32,
    },
    Error {
        id: u32,
        error_message: String,
    },
}

#[derive(Debug, Serialize)]
#[serde(rename_all_fields = "PascalCase")]
pub(super) enum Outgoing<'a> {
    RequestServerInfo {
        id: u32,
        client_name: &'static str,
        message_version: u32,
    },
    RequestDeviceList {
        id: u32,
    },
    Ping {
        id: u32,
    },
    StartScanning {
        id: u32,
    },
    StopScanning {
        id: u32,
    },
    StopDeviceCmd {
        id: u32,
        device_index: u32,
    },
    ScalarCmd {
        id: u32,
        device_index: u32,
        scalars: Vec<Scalar<'a>>,
    },
    RotateCmd {
        id: u32,
        device_index: u32,
        rotations: Vec<Rotation>,
    },
    LinearCmd {
        id: u32,
        device_index: u32,
        vectors: Vec<Vector>,
    },
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "PascalCase")]
pub(super) struct Scalar<'a> {
    pub index: u32,
    pub actuator_type: &'a str,
    pub scalar: f64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "PascalCase")]
pub(super) struct Rotation {
    pub index: u32,
    pub clockwise: bool,
    pub speed: f64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "PascalCase")]
pub(super) struct Vector {
    pub index: u32,
    pub duration: u32,
    pub position: f64,
}
