use rfp_adapters::{
    outputs::{pipe_output::validate_name, websocket_output::endpoint_uri},
    sources::media::legacy_tcp_endpoint,
};

use crate::app::settings::{NetworkAddress, OutputKind};

#[derive(Clone, Copy, Eq, PartialEq)]
pub(in crate::app) enum EndpointShortcut {
    Socket,
    Pipe,
    WebSocket,
    Buttplug,
}

impl EndpointShortcut {
    pub(super) const ALL: [Self; 4] = [Self::Socket, Self::Pipe, Self::WebSocket, Self::Buttplug];

    pub(super) fn for_kind(kind: OutputKind) -> Option<Self> {
        match kind {
            OutputKind::Tcp | OutputKind::Udp => Some(Self::Socket),
            OutputKind::Pipe => Some(Self::Pipe),
            OutputKind::WebSocket => Some(Self::WebSocket),
            OutputKind::Buttplug => Some(Self::Buttplug),
            _ => None,
        }
    }

    pub(super) fn suffix(self) -> &'static str {
        match self {
            Self::Socket | Self::Buttplug => "Endpoint::Set",
            Self::Pipe => "PipeName::Set",
            Self::WebSocket => "Uri::Set",
        }
    }

    pub(super) fn setting(self) -> (&'static str, Option<&'static str>) {
        match self {
            Self::Socket | Self::Buttplug => ("Endpoint", Some("ipOrHost:port")),
            Self::Pipe => ("Pipe name", None),
            Self::WebSocket => ("Uri", Some("websocket uri")),
        }
    }

    pub(super) fn address(self, text: &str) -> Option<NetworkAddress> {
        Some(match self {
            Self::Socket => {
                let endpoint = legacy_tcp_endpoint(text)?;
                let (host, port) = endpoint.rsplit_once(':')?;
                let host = host
                    .strip_prefix('[')
                    .and_then(|host| host.strip_suffix(']'))
                    .unwrap_or(host);
                NetworkAddress::Socket {
                    host: host.to_owned(),
                    port: port.parse().ok()?,
                }
            }
            Self::Pipe => {
                validate_name(text).ok()?;
                NetworkAddress::Pipe {
                    pipe_name: text.to_owned(),
                }
            }
            Self::WebSocket => NetworkAddress::WebSocket {
                uri: endpoint_uri(text.trim()).ok()?.to_string(),
            },
            Self::Buttplug => NetworkAddress::WebSocket {
                uri: endpoint_uri(&format!("ws://{}", legacy_tcp_endpoint(text)?))
                    .ok()?
                    .to_string(),
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{
        output::{OutputCommand, OutputConnectionAction},
        settings::{NetworkSettings, OutputId},
        shortcuts::ActionValue,
    };

    #[test]
    fn indexed_endpoint_shortcuts_register_original_text_settings() {
        for (kind, suffix, label, hint) in [
            (
                OutputKind::Tcp,
                "Endpoint::Set",
                "Endpoint",
                Some("ipOrHost:port"),
            ),
            (
                OutputKind::Udp,
                "Endpoint::Set",
                "Endpoint",
                Some("ipOrHost:port"),
            ),
            (
                OutputKind::Buttplug,
                "Endpoint::Set",
                "Endpoint",
                Some("ipOrHost:port"),
            ),
            (OutputKind::Pipe, "PipeName::Set", "Pipe name", None),
            (
                OutputKind::WebSocket,
                "Uri::Set",
                "Uri",
                Some("websocket uri"),
            ),
        ] {
            let id = OutputId { kind, index: 7 };
            let actions: Vec<_> = OutputCommand::all()
                .filter(|command| {
                    matches!(command, OutputCommand::Endpoint(_)) && command.supported(kind)
                })
                .map(|command| OutputConnectionAction {
                    id,
                    instance: 1,
                    command,
                })
                .collect();
            assert_eq!(actions.len(), 1);
            let action = actions[0];
            let name = action.name();
            assert_eq!(name, format!("{}/7::{suffix}", kind.label()));
            assert_eq!(OutputCommand::endpoint_setting(&name), Some((label, hint)));
            assert!(action.accepts(Some(&ActionValue::Text("value".into()))));
            assert!(!action.accepts(Some(&ActionValue::Number(42.0))));
        }
        for name in [
            "TCP/0::Uri::Set",
            "TCP/no::Endpoint::Set",
            "Serial/0::Endpoint::Set",
            "Buttplug.io/0::Uri::Set",
        ] {
            assert!(OutputCommand::endpoint_setting(name).is_none());
        }
    }

    #[test]
    fn endpoint_shortcuts_accept_native_addresses_and_reject_invalid_values() -> std::io::Result<()>
    {
        for (shortcut, text, expected) in [
            (
                EndpointShortcut::Socket,
                "InterNetwork/localhost:3210",
                "localhost:3210",
            ),
            (
                EndpointShortcut::Socket,
                "2001:db8::2:4444",
                "[2001:db8::2]:4444",
            ),
            (EndpointShortcut::Socket, "[::1]:1234", "[::1]:1234"),
            (
                EndpointShortcut::Buttplug,
                "[::1]:12345",
                "ws://[::1]:12345/",
            ),
            (EndpointShortcut::Pipe, "fixture pipe", "fixture pipe"),
            (
                EndpointShortcut::WebSocket,
                "wss://[::1]:8123/axis?unit=a%20b",
                "wss://[::1]:8123/axis?unit=a%20b",
            ),
        ] {
            let settings = NetworkSettings {
                address: shortcut
                    .address(text)
                    .ok_or_else(|| std::io::Error::other(text))?,
                ..NetworkSettings::default()
            };
            assert_eq!(settings.endpoint()?, expected);
        }
        for (shortcut, text) in [
            (EndpointShortcut::Socket, "localhost"),
            (EndpointShortcut::Socket, "localhost:0"),
            (EndpointShortcut::Socket, "[wrong]:3210"),
            (EndpointShortcut::Socket, "localhost:65536"),
            (EndpointShortcut::Buttplug, "ws://localhost:12345"),
            (EndpointShortcut::Pipe, " "),
            (EndpointShortcut::Pipe, "anonymous"),
            (EndpointShortcut::WebSocket, "http://localhost:3210/"),
            (EndpointShortcut::WebSocket, "ws://localhost:0/"),
            (EndpointShortcut::WebSocket, "ws://localhost/#fragment"),
        ] {
            assert!(shortcut.address(text).is_none(), "{text}");
        }
        Ok(())
    }
}
