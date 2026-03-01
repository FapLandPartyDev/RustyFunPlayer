//! Network output settings and their legacy per-protocol deserialization.

use std::{collections::BTreeMap, io};

use serde::{Deserialize, Serialize};

use super::{
    FixedTargetSettings, OutputId, OutputKind, TCodeUpdateMode, validate_additional_elapsed,
};

#[derive(Clone, Debug, Serialize)]
pub struct NetworkSettings {
    pub visible: bool,
    pub expanded: bool,
    pub auto_connect: bool,
    pub(in crate::app) update_mode: TCodeUpdateMode,
    pub(in crate::app) additional_polled_duration_ms: f64,
    /// Negotiate TCode v0.4 and send eased PolledUpdate moves.
    pub(in crate::app) cubic_moves: bool,
    /// Send `DSTOP` when playback pauses.
    pub(in crate::app) stop_on_pause: bool,
    #[serde(flatten)]
    pub(in crate::app) address: NetworkAddress,
    #[serde(flatten)]
    pub fixed: FixedTargetSettings,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub(in crate::app) enum NetworkAddress {
    Socket { host: String, port: u16 },
    WebSocket { uri: String },
    Pipe { pipe_name: String },
}

impl Default for NetworkSettings {
    fn default() -> Self {
        Self {
            visible: false,
            expanded: false,
            auto_connect: false,
            update_mode: TCodeUpdateMode::Fixed,
            additional_polled_duration_ms: 0.0,
            cubic_moves: false,
            stop_on_pause: false,
            address: NetworkAddress::Socket {
                host: "tcode.local".into(),
                port: 8000,
            },
            fixed: FixedTargetSettings::default(),
        }
    }
}

impl NetworkSettings {
    pub(in crate::app) fn tcp() -> Self {
        Self {
            address: NetworkAddress::Socket {
                host: "127.0.0.1".into(),
                port: 8080,
            },
            ..Self::default()
        }
    }

    pub(in crate::app) fn websocket() -> Self {
        Self {
            address: NetworkAddress::WebSocket {
                uri: "ws://127.0.0.1/ws".into(),
            },
            fixed: FixedTargetSettings {
                interval_ms: 16,
                ..FixedTargetSettings::default()
            },
            ..Self::default()
        }
    }

    pub(in crate::app) fn pipe() -> Self {
        Self {
            address: NetworkAddress::Pipe {
                pipe_name: "rfp-pipe".into(),
            },
            ..Self::default()
        }
    }
}

pub(super) fn deserialize_udp_settings<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<NetworkSettings, D::Error> {
    deserialize_network_settings(deserializer, NetworkSettings::default())
}

pub(super) fn deserialize_tcp_settings<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<NetworkSettings, D::Error> {
    deserialize_network_settings(deserializer, NetworkSettings::tcp())
}

pub(super) fn deserialize_websocket_settings<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<NetworkSettings, D::Error> {
    deserialize_network_settings(deserializer, NetworkSettings::websocket())
}

pub(super) fn deserialize_pipe_settings<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<NetworkSettings, D::Error> {
    deserialize_network_settings(deserializer, NetworkSettings::pipe())
}

fn deserialize_network_settings<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
    defaults: NetworkSettings,
) -> Result<NetworkSettings, D::Error> {
    Ok(network_settings(
        NetworkFields::deserialize(deserializer)?,
        defaults,
    ))
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct NetworkFields {
    visible: bool,
    expanded: bool,
    auto_connect: bool,
    update_mode: TCodeUpdateMode,
    additional_polled_duration_ms: f64,
    cubic_moves: bool,
    stop_on_pause: bool,
    host: Option<String>,
    port: Option<u16>,
    uri: Option<String>,
    pipe_name: Option<String>,
    interval_ms: Option<u32>,
    #[serde(flatten)]
    fixed: FixedTargetSettings,
}

fn network_settings(fields: NetworkFields, defaults: NetworkSettings) -> NetworkSettings {
    let address = match defaults.address {
        NetworkAddress::Socket { host, port } => NetworkAddress::Socket {
            host: fields.host.unwrap_or(host),
            port: fields.port.unwrap_or(port),
        },
        NetworkAddress::WebSocket { uri } => NetworkAddress::WebSocket {
            uri: fields.uri.unwrap_or(uri),
        },
        NetworkAddress::Pipe { pipe_name } => NetworkAddress::Pipe {
            pipe_name: fields.pipe_name.unwrap_or(pipe_name),
        },
    };
    NetworkSettings {
        visible: fields.visible,
        expanded: fields.expanded,
        auto_connect: fields.auto_connect,
        update_mode: fields.update_mode,
        additional_polled_duration_ms: fields.additional_polled_duration_ms,
        cubic_moves: fields.cubic_moves,
        stop_on_pause: fields.stop_on_pause,
        address,
        fixed: FixedTargetSettings {
            interval_ms: fields.interval_ms.unwrap_or(defaults.fixed.interval_ms),
            ..fields.fixed
        },
    }
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub(in crate::app) struct NetworkInstances<T> {
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub(in crate::app) udp: BTreeMap<usize, T>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub(in crate::app) tcp: BTreeMap<usize, T>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub(in crate::app) websocket: BTreeMap<usize, T>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub(in crate::app) pipe: BTreeMap<usize, T>,
}

impl<T> NetworkInstances<T> {
    pub(in crate::app) fn insert(&mut self, id: OutputId, value: T) {
        let slots = match id.kind {
            OutputKind::Udp => &mut self.udp,
            OutputKind::Tcp => &mut self.tcp,
            OutputKind::WebSocket => &mut self.websocket,
            OutputKind::Pipe => &mut self.pipe,
            _ => return,
        };
        slots.insert(id.index, value);
    }

    pub(super) fn get(&self, id: OutputId) -> Option<&T> {
        let slots = match id.kind {
            OutputKind::Udp => &self.udp,
            OutputKind::Tcp => &self.tcp,
            OutputKind::WebSocket => &self.websocket,
            OutputKind::Pipe => &self.pipe,
            _ => return None,
        };
        slots.get(&id.index)
    }

    pub(super) fn entries(&self) -> impl Iterator<Item = (OutputId, &T)> {
        [
            (OutputKind::Udp, &self.udp),
            (OutputKind::Tcp, &self.tcp),
            (OutputKind::WebSocket, &self.websocket),
            (OutputKind::Pipe, &self.pipe),
        ]
        .into_iter()
        .flat_map(|(kind, slots)| {
            slots
                .iter()
                .map(move |(&index, value)| (OutputId { kind, index }, value))
        })
    }

    pub(super) fn is_empty(&self) -> bool {
        self.entries().next().is_none()
    }
}

pub(super) fn deserialize_network_instances<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<NetworkInstances<NetworkSettings>, D::Error> {
    fn load(
        slots: BTreeMap<usize, NetworkFields>,
        defaults: fn() -> NetworkSettings,
    ) -> BTreeMap<usize, NetworkSettings> {
        slots
            .into_iter()
            .map(|(id, fields)| (id, network_settings(fields, defaults())))
            .collect()
    }

    let NetworkInstances {
        udp,
        tcp,
        websocket,
        pipe,
    } = NetworkInstances::<NetworkFields>::deserialize(deserializer)?;
    Ok(NetworkInstances {
        udp: load(udp, NetworkSettings::default),
        tcp: load(tcp, NetworkSettings::tcp),
        websocket: load(websocket, NetworkSettings::websocket),
        pipe: load(pipe, NetworkSettings::pipe),
    })
}

impl NetworkSettings {
    pub fn endpoint(&self) -> io::Result<String> {
        let (host, port) = match &self.address {
            NetworkAddress::Socket { host, port } => (host.trim(), port),
            NetworkAddress::WebSocket { uri } => {
                return rfp_adapters::outputs::websocket_output::endpoint_uri(uri.trim())
                    .map(|url| url.to_string())
                    .map_err(io::Error::other);
            }
            NetworkAddress::Pipe { pipe_name } => {
                rfp_adapters::outputs::pipe_output::validate_name(pipe_name)?;
                return Ok(pipe_name.clone());
            }
        };
        if *port == 0
            || host.is_empty()
            || host.contains(['/', '\\', '\0'])
            || host.chars().any(char::is_whitespace)
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                crate::i18n::tr().msg_output_network_invalid_endpoint(),
            ));
        }
        let is_ipv6 = host.contains(':') && !host.starts_with('[');
        Ok(if is_ipv6 {
            format!("[{host}]:{port}")
        } else {
            format!("{host}:{port}")
        })
    }

    pub fn validate(&self) -> io::Result<()> {
        self.endpoint()?;
        validate_additional_elapsed(self.additional_polled_duration_ms)?;
        self.fixed.validate()
    }
}
