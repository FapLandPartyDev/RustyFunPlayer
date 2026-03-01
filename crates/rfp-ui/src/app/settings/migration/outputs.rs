use std::{
    collections::{BTreeMap, BTreeSet},
    io,
    net::SocketAddr,
    path::{Component, PathBuf},
};

use rfp_adapters::outputs::buttplug::{Actuator, ActuatorType, Destination, Mapping, UpdateMode};
use rfp_core::axis::AxisId;
use serde::Deserialize;

use crate::app::output::{ButtplugSettings, HandySettings};

use super::super::{
    DesktopSettings, FixedTargetSettings, NetworkAddress, NetworkSettings, OutputAxis, OutputId,
    OutputKind, RecordingFormat, RecordingSettings, ScanSettings, SerialHandshake, SerialParity,
    SerialSettings, SerialStopBits, TCodeUpdateMode,
};

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub(super) struct LegacyOutputs {
    content_visible: bool,
    scan_delay: Option<u32>,
    scan_interval: Option<u32>,
    active_item: Option<String>,
    items: Vec<LegacyOutput>,
}

#[derive(Deserialize)]
struct LegacyOutput {
    #[serde(rename = "$type")]
    class: String,
    #[serde(rename = "$index")]
    index: i32,
    #[serde(flatten)]
    data: serde_json::Map<String, serde_json::Value>,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
struct LegacyTarget {
    auto_connect_enabled: bool,
    axis_settings: BTreeMap<AxisId, LegacyAxis>,
    update_type: Option<LegacyChoice>,
    update_context_settings: BTreeMap<String, LegacyFixed>,
    endpoint: Option<String>,
    uri: Option<String>,
    source_axis: serde_json::Value,
    device_settings: serde_json::Value,
    pipe_name: Option<String>,
    output_directory: Option<PathBuf>,
    script_type: Option<LegacyChoice>,
    selected_serial_port: Option<String>,
    baud_rate: Option<u32>,
    parity: Option<LegacyChoice>,
    stop_bits: Option<LegacyChoice>,
    data_bits: Option<u8>,
    handshake: Option<LegacyChoice>,
    dtr_enable: Option<bool>,
    rts_enable: Option<bool>,
    read_timeout: Option<i32>,
    write_timeout: Option<i32>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum LegacyChoice {
    Name(String),
    Number(usize),
}

impl LegacyChoice {
    fn select<T: Copy>(
        &self,
        choices: &[Option<T>],
        label: impl Fn(T) -> &'static str,
    ) -> Option<T> {
        match self {
            Self::Number(index) => choices.get(*index).copied().flatten(),
            Self::Name(name) => choices
                .iter()
                .copied()
                .flatten()
                .find(|value| label(*value).eq_ignore_ascii_case(name)),
        }
    }

    fn resolve<T: Copy>(
        value: Option<&Self>,
        default: T,
        choices: &[Option<T>],
        label: impl Fn(T) -> &'static str,
        field: &str,
    ) -> io::Result<T> {
        match value {
            None => Ok(default),
            Some(value) => value
                .select(choices, label)
                .ok_or_else(|| invalid(format!("Unsupported original output {field}"))),
        }
    }
}

#[derive(Deserialize)]
#[serde(default, rename_all = "PascalCase")]
struct LegacyAxis {
    enabled: bool,
    minimum: f64,
    maximum: f64,
}

impl Default for LegacyAxis {
    fn default() -> Self {
        Self {
            enabled: true,
            minimum: 0.0,
            maximum: 1.0,
        }
    }
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
struct LegacyFixed {
    update_interval: Option<u32>,
    use_precise_sleep: Option<bool>,
    offload_elapsed_time: Option<bool>,
    send_dirty_values_only: Option<bool>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct LegacyButtplugMapping {
    device_name: String,
    device_index: u32,
    source_axis: AxisId,
    actuator_type: LegacyChoice,
    actuator_index: u32,
    update_type: Option<LegacyChoice>,
}

impl LegacyButtplugMapping {
    fn into_native(self) -> Option<Mapping> {
        if self.device_name.trim().is_empty() {
            return None;
        }
        // Buttplug.Net 0.1.0-ci0094 records the command-list index and enum,
        // without identifying the command list. Rotate and Position can
        // refer to either a scalar or a dedicated RotateCmd/LinearCmd.
        let kind = self.actuator_type.select(
            &[
                None, // Unknown
                Some("Vibrate"),
                None, // Rotate
                Some("Oscillate"),
                Some("Constrict"),
                Some("Inflate"),
                None, // Position
            ],
            |kind| kind,
        )?;
        let mode = LegacyChoice::resolve(
            self.update_type.as_ref(),
            UpdateMode::Fixed,
            &[Some(UpdateMode::Fixed), Some(UpdateMode::Polled)],
            |mode| match mode {
                UpdateMode::Fixed => "FixedUpdate",
                UpdateMode::Polled => "PolledUpdate",
            },
            "Buttplug update mode",
        )
        .ok()?;
        Some(Mapping {
            destination: Destination {
                device_index: self.device_index,
                actuator: Actuator {
                    index: self.actuator_index,
                    kind: ActuatorType::Scalar(kind.to_owned()),
                },
            },
            device_name: self.device_name,
            axis: self.source_axis,
            mode,
        })
    }
}

fn invalid(message: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

fn output_type(class: &str) -> Option<(OutputKind, &'static str)> {
    // The original reader resolves unqualified names in its own assembly.
    let (class, assembly) = class.split_once(',').unwrap_or((class, "MultiFunPlayer"));
    if assembly.trim() != "MultiFunPlayer" {
        return None;
    }
    let name = class
        .trim()
        .strip_prefix("MultiFunPlayer.OutputTarget.ViewModels.")?;
    Some(match name {
        "SerialOutputTarget" => (OutputKind::Serial, "Serial"),
        "TcpOutputTarget" => (OutputKind::Tcp, "TCP"),
        "UdpOutputTarget" => (OutputKind::Udp, "UDP"),
        "PipeOutputTarget" => (OutputKind::Pipe, "Pipe"),
        "FileOutputTarget" => (OutputKind::File, "File"),
        "WebSocketOutputTarget" => (OutputKind::WebSocket, "WebSocket"),
        "TheHandyOutputTarget" => (OutputKind::Handy, "The Handy"),
        "ButtplugOutputTarget" => (OutputKind::Buttplug, "Buttplug.io"),
        _ => return None,
    })
}

impl LegacyOutputs {
    pub(super) fn apply(self, settings: &mut DesktopSettings) -> io::Result<()> {
        let scan = ScanSettings::default();
        settings.output_scan = ScanSettings {
            delay_ms: self.scan_delay.unwrap_or(scan.delay_ms),
            interval_ms: self.scan_interval.unwrap_or(scan.interval_ms),
        };
        settings.output_expanded = Some(self.content_visible);
        let mut active = None;
        let mut seen = BTreeSet::new();
        for item in self.items {
            let Some((kind, label)) = output_type(&item.class) else {
                continue;
            };
            let index = usize::try_from(item.index)
                .map_err(|_| invalid("Invalid original output index"))?;
            let id = OutputId { kind, index };
            if !seen.insert(id) {
                // The original keeps only the first target of each type and index.
                continue;
            }
            // Motion outputs start disarmed until the user checks their settings.
            // File keeps its flag because automatic scans never start recordings.
            let target: LegacyTarget = serde_json::from_value(item.data.into()).map_err(invalid)?;
            if kind == OutputKind::Serial {
                let serial = target.serial()?;
                if index == 0 {
                    settings.serial = serial;
                } else {
                    settings.serial_instances.insert(index, serial);
                }
            } else if kind == OutputKind::File {
                let recording = target.recording()?;
                if index == 0 {
                    settings.recording = recording;
                } else {
                    settings.recording_instances.insert(index, recording);
                }
            } else if kind == OutputKind::Handy {
                let handy = target.handy();
                if index == 0 {
                    settings.handy = handy;
                } else {
                    settings.handy_instances.insert(index, handy);
                }
            } else if kind == OutputKind::Buttplug {
                let buttplug = target.buttplug()?;
                if index == 0 {
                    settings.buttplug = buttplug;
                } else {
                    settings.buttplug_instances.insert(index, buttplug);
                }
            } else {
                let network = target.network(kind)?;
                match (kind, index) {
                    (OutputKind::Tcp, 0) => settings.tcp = network,
                    (OutputKind::Udp, 0) => settings.udp = network,
                    (OutputKind::Pipe, 0) => settings.pipe = network,
                    (OutputKind::WebSocket, 0) => settings.websocket = network,
                    _ => settings.network_instances.insert(id, network),
                }
            }
            if self
                .active_item
                .as_deref()
                .is_some_and(|active| active == format!("{label}/{index}"))
            {
                active = Some(id);
            }
            settings.output_order.push(id);
        }
        let fallback = if self.active_item.is_some() {
            settings.output_order.first()
        } else {
            settings.output_order.last()
        };
        if let Some(id) = active.or_else(|| fallback.copied()) {
            settings.selected_output = id.kind;
            settings.selected_output_index = id.index;
        }
        Ok(())
    }
}

fn socket_endpoint(endpoint: &str) -> io::Result<(String, u16)> {
    let (host, port) = endpoint
        .rsplit_once(':')
        .ok_or_else(|| invalid("Missing port in original output endpoint"))?;
    let port = port.trim().parse().map_err(invalid)?;
    let host = host.trim();
    let bracketed = host
        .strip_prefix('[')
        .and_then(|host| host.strip_suffix(']'));
    let valid_host = if host.contains([':', '[', ']']) {
        format!("[{}]:{port}", bracketed.unwrap_or(host))
            .parse::<SocketAddr>()
            .is_ok_and(|address| address.is_ipv6())
    } else {
        host.strip_suffix('.')
            .unwrap_or(host)
            .split('.')
            .all(|label| {
                !label.is_empty()
                    && label.chars().all(|character| {
                        character.is_alphanumeric() || matches!(character, '-' | '_')
                    })
            })
    };
    if !valid_host || port == 0 {
        return Err(invalid("Invalid original output host or port"));
    }
    Ok((bracketed.unwrap_or(host).to_owned(), port))
}

impl LegacyTarget {
    fn handy(self) -> HandySettings {
        // The Windows connection key stays solely in the source and backup.
        // The original only registers a polled context, with no saved timing.
        let axis = self.source_axis.as_str().and_then(|axis| axis.parse().ok());
        HandySettings::imported_hdsp(axis, axis_ranges(self.axis_settings))
    }

    fn buttplug(self) -> io::Result<ButtplugSettings> {
        let endpoint = self
            .endpoint
            .as_deref()
            .map(|endpoint| {
                let (host, port) = socket_endpoint(endpoint)?;
                Ok::<_, io::Error>(if host.contains(':') {
                    format!("ws://[{host}]:{port}")
                } else {
                    format!("ws://{host}:{port}")
                })
            })
            .transpose()?;
        let interval = self
            .update_context_settings
            .get("AsyncFixedUpdateContext")
            .and_then(|saved| saved.update_interval);
        let mut destinations = BTreeSet::new();
        let mut conflicts = BTreeSet::new();
        let rows = match self.device_settings {
            serde_json::Value::Array(rows) => rows,
            _ => Vec::new(),
        };
        let mut mappings: Vec<_> = rows
            .into_iter()
            .filter_map(|row| {
                let mapping = serde_json::from_value::<LegacyButtplugMapping>(row)
                    .ok()?
                    .into_native()?;
                if !destinations.insert(mapping.destination.clone()) {
                    conflicts.insert(mapping.destination.clone());
                }
                Some(mapping)
            })
            .collect();
        // Multiple original rows may address the same native destination.
        // Drop each conflicting row so record order cannot choose an axis.
        mappings.retain(|mapping| !conflicts.contains(&mapping.destination));
        Ok(ButtplugSettings::imported(
            endpoint,
            interval,
            axis_ranges(self.axis_settings),
            mappings,
        ))
    }

    fn mode(&self) -> io::Result<TCodeUpdateMode> {
        LegacyChoice::resolve(
            self.update_type.as_ref(),
            TCodeUpdateMode::Fixed,
            &[Some(TCodeUpdateMode::Fixed), Some(TCodeUpdateMode::Polled)],
            TCodeUpdateMode::label,
            "update mode",
        )
    }

    fn serial(self) -> io::Result<SerialSettings> {
        let mut settings = SerialSettings {
            visible: true,
            update_mode: self.mode()?,
            ..SerialSettings::default()
        };
        // The original serial device ID is a Windows hardware identifier.
        // Only an explicitly saved Unix device path can name a Linux port.
        if let Some(path) = self.selected_serial_port.as_deref().map(PathBuf::from)
            && let Ok(device) = path.strip_prefix("/dev")
            && !device.as_os_str().is_empty()
            && device
                .components()
                .all(|component| matches!(component, Component::Normal(_)))
        {
            settings.path = path;
        }
        settings.baud_rate = self.baud_rate.unwrap_or(settings.baud_rate);
        let line = &mut settings.line;
        line.parity = LegacyChoice::resolve(
            self.parity.as_ref(),
            line.parity,
            &SerialParity::ALL.map(Some),
            SerialParity::label,
            "serial parity",
        )?;
        line.stop_bits = LegacyChoice::resolve(
            self.stop_bits.as_ref(),
            line.stop_bits,
            &[
                None,
                Some(SerialStopBits::One),
                Some(SerialStopBits::Two),
                Some(SerialStopBits::OnePointFive),
            ],
            SerialStopBits::label,
            "serial stop bits",
        )?;
        line.handshake = LegacyChoice::resolve(
            self.handshake.as_ref(),
            line.handshake,
            &SerialHandshake::ALL.map(Some),
            SerialHandshake::label,
            "serial handshake",
        )?;
        line.data_bits = self.data_bits.unwrap_or(line.data_bits);
        line.enable_dtr = self.dtr_enable.unwrap_or(line.enable_dtr);
        line.enable_rts = self.rts_enable.unwrap_or(line.enable_rts);
        line.read_timeout_ms = self.read_timeout.unwrap_or(line.read_timeout_ms);
        line.write_timeout_ms = self.write_timeout.unwrap_or(line.write_timeout_ms);
        self.fixed("TCodeThreadFixedUpdateContext", &mut settings.fixed);
        Ok(settings)
    }

    fn recording(self) -> io::Result<RecordingSettings> {
        let mut settings = RecordingSettings {
            visible: true,
            auto_connect: self.auto_connect_enabled,
            format: LegacyChoice::resolve(
                self.script_type.as_ref(),
                RecordingFormat::Funscript,
                &[Some(RecordingFormat::Funscript), Some(RecordingFormat::Csv)],
                RecordingFormat::label,
                "recording format",
            )?,
            ..RecordingSettings::default()
        };
        // Windows drive and UNC paths need a new selection on Linux.
        if let Some(directory) = self
            .output_directory
            .as_ref()
            .filter(|path| path.is_absolute())
        {
            settings.directory = directory.clone();
        }
        self.fixed("ThreadFixedUpdateContext", &mut settings.fixed);
        Ok(settings)
    }

    fn network(self, kind: OutputKind) -> io::Result<NetworkSettings> {
        let mut settings = match kind {
            OutputKind::Tcp => NetworkSettings::tcp(),
            OutputKind::WebSocket => NetworkSettings::websocket(),
            OutputKind::Pipe => NetworkSettings::pipe(),
            _ => NetworkSettings::default(),
        };
        settings.visible = true;
        settings.update_mode = self.mode()?;
        match (
            &mut settings.address,
            &self.endpoint,
            &self.uri,
            &self.pipe_name,
        ) {
            (NetworkAddress::Socket { host, port }, Some(endpoint), _, _) => {
                (*host, *port) = socket_endpoint(endpoint)?;
            }
            (NetworkAddress::WebSocket { uri }, _, Some(value), _) => uri.clone_from(value),
            (NetworkAddress::Pipe { pipe_name }, _, _, Some(value)) => pipe_name.clone_from(value),
            _ => {}
        }
        let context = if kind == OutputKind::WebSocket {
            "TCodeAsyncFixedUpdateContext"
        } else {
            "TCodeThreadFixedUpdateContext"
        };
        self.fixed(context, &mut settings.fixed);
        Ok(settings)
    }

    fn fixed(self, context: &str, settings: &mut FixedTargetSettings) {
        // The original thread contexts default to standard sleeps.
        settings.precise = false;
        if let Some(saved) = self.update_context_settings.get(context) {
            settings.interval_ms = saved.update_interval.unwrap_or(settings.interval_ms);
            settings.precise = saved.use_precise_sleep.unwrap_or(settings.precise);
            settings.offload_elapsed_time = saved
                .offload_elapsed_time
                .unwrap_or(settings.offload_elapsed_time);
            settings.dirty_only = saved.send_dirty_values_only.unwrap_or(settings.dirty_only);
        }
        settings.axes = axis_ranges(self.axis_settings);
    }
}

fn axis_ranges(axes: BTreeMap<AxisId, LegacyAxis>) -> BTreeMap<AxisId, OutputAxis> {
    axes.into_iter()
        .map(|(axis, range)| {
            (
                axis,
                OutputAxis {
                    enabled: range.enabled,
                    minimum: range.minimum,
                    maximum: range.maximum,
                },
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn foreign_output_types_do_not_claim_stock_output_indices() -> io::Result<()> {
        let serial = "MultiFunPlayer.OutputTarget.ViewModels.SerialOutputTarget";
        let outputs: LegacyOutputs = serde_json::from_value(json!({
            "ActiveItem": "Serial/3",
            "Items": [
                {"$type": format!("{serial}, OtherAssembly"), "$index": 3, "BaudRate": 9600},
                {"$type": format!("{serial}, OtherAssembly"), "$index": 4},
                {"$type": format!("{serial}, MultiFunPlayer"), "$index": 3, "BaudRate": 57600,
                 "AutoConnectEnabled": true},
                {"$type": serial, "$index": 2, "BaudRate": 19200}
            ]
        }))
        .map_err(invalid)?;

        let mut settings = DesktopSettings::default();
        outputs.apply(&mut settings)?;

        let id = |index| OutputId {
            kind: OutputKind::Serial,
            index,
        };
        assert_eq!(settings.output_order, [id(3), id(2)]);
        assert_eq!(settings.selected_output, OutputKind::Serial);
        assert_eq!(settings.selected_output_index, 3);
        assert_eq!(settings.serial_instances[&3].baud_rate, 57600);
        assert!(!settings.serial_instances[&3].auto_connect);
        assert_eq!(settings.serial_instances[&2].baud_rate, 19200);
        Ok(())
    }
}
