use gpui::{Context, Task, Window};
use rfp_adapters::plugin_host::{NumericActionSetting, ShortcutGesture, ShortcutGestureKind};
use rfp_core::axis::AxisId;
use tokio::sync::oneshot;

use super::{
    Connection, OutputId, OutputKind, Player,
    endpoint_shortcut::EndpointShortcut,
    range_shortcut::{RangeAdjustment, RangeOperation, RangeShortcut},
};
use crate::app::{
    ConnectionCommand,
    settings::NetworkAddress,
    shortcuts::{ActionValue, AxisNumberValue},
};

#[derive(Clone, Copy)]
pub(in crate::app) enum OutputCommand {
    Connection(ConnectionCommand),
    EnableAutoConnect,
    ToggleAutoConnect,
    SetSerialPort,
    SetHandySourceAxis,
    SetHandyConnectionKey,
    Endpoint(EndpointShortcut),
    Range(RangeShortcut),
}

impl OutputCommand {
    pub fn all() -> impl Iterator<Item = Self> {
        [
            Self::Connection(ConnectionCommand::Connect),
            Self::Connection(ConnectionCommand::Disconnect),
            Self::Connection(ConnectionCommand::Toggle),
            Self::EnableAutoConnect,
            Self::ToggleAutoConnect,
            Self::SetSerialPort,
            Self::SetHandySourceAxis,
            Self::SetHandyConnectionKey,
        ]
        .into_iter()
        .chain(EndpointShortcut::ALL.into_iter().map(Self::Endpoint))
        .chain(RangeShortcut::all().map(Self::Range))
    }

    pub fn is_auto_connect_setting(name: &str) -> bool {
        name.strip_suffix("::AutoConnectEnabled::Set")
            .and_then(Self::target_kind)
            .is_some()
    }

    pub fn is_serial_port_setting(name: &str) -> bool {
        name.strip_suffix("::SerialPort::Set")
            .and_then(Self::target_kind)
            == Some(OutputKind::Serial)
    }

    pub fn is_handy_source_axis_setting(name: &str) -> bool {
        name.strip_suffix("::SourceAxis::Set")
            .and_then(Self::target_kind)
            == Some(OutputKind::Handy)
    }

    pub fn is_handy_key_setting(name: &str) -> bool {
        name.strip_prefix("The Handy/")
            .and_then(|name| name.strip_suffix("::ConnectionKey::Set"))
            .is_some_and(|index| {
                index
                    .parse::<usize>()
                    .is_ok_and(|parsed| parsed.to_string() == index)
            })
    }

    pub fn is_range_setting(name: &str) -> bool {
        Self::range(name).is_some_and(|range| matches!(range.operation, RangeOperation::Set))
    }

    pub fn range(name: &str) -> Option<RangeShortcut> {
        let (target, suffix) = name.split_once("::Axis::Range::")?;
        Self::target_kind(target)?;
        RangeShortcut::parse(suffix)
    }

    pub fn endpoint_setting(name: &str) -> Option<(&'static str, Option<&'static str>)> {
        let (target, suffix) = name.split_once("::")?;
        let endpoint = EndpointShortcut::for_kind(Self::target_kind(target)?)?;
        (endpoint.suffix() == suffix).then(|| endpoint.setting())
    }

    fn target_kind(target: &str) -> Option<OutputKind> {
        let (kind, index) = target.rsplit_once('/')?;
        index.parse::<usize>().ok()?;
        OutputKind::ALL
            .into_iter()
            .find(|output| output.label() == kind)
    }

    pub fn supported(self, kind: OutputKind) -> bool {
        match self {
            Self::SetSerialPort => kind == OutputKind::Serial,
            Self::SetHandySourceAxis | Self::SetHandyConnectionKey => kind == OutputKind::Handy,
            Self::Endpoint(endpoint) => EndpointShortcut::for_kind(kind) == Some(endpoint),
            _ => true,
        }
    }

    pub fn gesture(self) -> ShortcutGestureKind {
        if matches!(
            self,
            Self::Range(RangeShortcut {
                operation: RangeOperation::Drive,
                ..
            })
        ) {
            ShortcutGestureKind::Axis
        } else {
            ShortcutGestureKind::Empty
        }
    }

    pub fn setting(self) -> Option<NumericActionSetting> {
        matches!(
            self,
            Self::Range(RangeShortcut {
                operation: RangeOperation::Set,
                ..
            })
        )
        .then(|| NumericActionSetting {
            label: Some(crate::i18n::tr().msg_output_shortcut_value()),
            description: None,
            default_value: 0.0,
            minimum: 0.0,
            maximum: 1.0,
            interval: 0.01,
            format: Some("{0:P0}".into()),
        })
    }
}

/// Identity of the registered card, independent of its reconnect generation.
#[derive(Clone, Copy)]
pub(in crate::app) struct OutputConnectionAction {
    pub id: OutputId,
    pub instance: u64,
    pub command: OutputCommand,
}

impl OutputConnectionAction {
    pub fn name(self) -> String {
        let operation = match self.command {
            OutputCommand::Connection(ConnectionCommand::Connect) => "Connection::Connect",
            OutputCommand::Connection(ConnectionCommand::Disconnect) => "Connection::Disconnect",
            OutputCommand::Connection(ConnectionCommand::Toggle) => "Connection::Toggle",
            OutputCommand::EnableAutoConnect => "AutoConnectEnabled::Set",
            OutputCommand::ToggleAutoConnect => "AutoConnectEnabled::Toggle",
            OutputCommand::SetSerialPort => "SerialPort::Set",
            OutputCommand::SetHandySourceAxis => "SourceAxis::Set",
            OutputCommand::SetHandyConnectionKey => "ConnectionKey::Set",
            OutputCommand::Endpoint(endpoint) => endpoint.suffix(),
            OutputCommand::Range(range) => {
                return format!(
                    "{}/{}::{}",
                    self.id.kind.label(),
                    self.id.index,
                    range.suffix()
                );
            }
        };
        format!("{}/{}::{operation}", self.id.kind.label(), self.id.index)
    }

    pub fn accepts(self, value: Option<&ActionValue>) -> bool {
        match (self.command, value) {
            (_, None) | (OutputCommand::EnableAutoConnect, Some(ActionValue::Boolean(_))) => true,
            (OutputCommand::SetHandyConnectionKey, Some(ActionValue::HandyKey(_))) => true,
            (
                OutputCommand::SetSerialPort | OutputCommand::Endpoint(_),
                Some(ActionValue::Text(_)),
            ) => true,
            (OutputCommand::SetHandySourceAxis, Some(ActionValue::Text(axis))) => {
                axis.parse::<AxisId>().is_ok()
            }
            (
                OutputCommand::Range(RangeShortcut {
                    operation: RangeOperation::Set,
                    ..
                }),
                Some(ActionValue::AxisNumber(settings)),
            ) => settings.duration.is_none() && (0.0..=1.0).contains(&settings.value),
            (OutputCommand::Range(range), Some(ActionValue::OutputRange(settings))) => {
                range.accepts(*settings)
            }
            _ => false,
        }
    }

    fn state(self, player: &mut Player) -> Option<Connection> {
        player
            .live_output_at(self.id)
            .filter(|live| !live.removed && live.instance == self.instance)
            .map(|live| live.connection)
    }

    pub fn execute(
        self,
        value: Option<&ActionValue>,
        gesture: ShortcutGesture,
        player: &mut Player,
        window: &mut Window,
        cx: &mut Context<Player>,
    ) -> Option<Task<Result<(), String>>> {
        if let OutputCommand::Connection(command) = self.command {
            return Some(self.execute_connection(command, window, cx));
        }
        self.state(player)?;
        match (self.command, value) {
            (OutputCommand::SetHandyConnectionKey, Some(ActionValue::HandyKey(reference))) => {
                return Some(player.apply_handy_shortcut_key(
                    self.id.index,
                    &self.name(),
                    *reference,
                    window,
                    cx,
                ));
            }
            (OutputCommand::SetHandyConnectionKey, None) => {
                return Some(Task::ready(Err(
                    "Handy shortcut key is not configured".into()
                )));
            }
            (OutputCommand::EnableAutoConnect, _) => {
                let enabled = matches!(value, Some(ActionValue::Boolean(true)));
                player.set_output_auto_connect(self.id, Some(enabled), cx);
            }
            (OutputCommand::ToggleAutoConnect, _) => {
                player.set_output_auto_connect(self.id, None, cx);
            }
            (OutputCommand::SetSerialPort, Some(ActionValue::Text(device_id))) => {
                player.set_serial_device_id(self.id.index, device_id.as_str(), window, cx);
            }
            (OutputCommand::SetSerialPort, None) => {
                player.set_serial_device_id(self.id.index, "", window, cx);
            }
            (OutputCommand::SetHandySourceAxis, Some(ActionValue::Text(axis))) => {
                if let Ok(axis) = axis.parse() {
                    player.set_handy_source_axis(self.id.index, Some(axis), window, cx);
                }
            }
            (OutputCommand::SetHandySourceAxis, None) => {
                player.set_handy_source_axis(self.id.index, None, window, cx);
            }
            (OutputCommand::Endpoint(endpoint), Some(ActionValue::Text(text))) => {
                let address = endpoint.address(text)?;
                match (self.id.kind, address) {
                    (OutputKind::Buttplug, NetworkAddress::WebSocket { uri }) => {
                        if let Some(output) = player.buttplugs.get_mut(&self.id.index) {
                            output.set_endpoint(uri, window, cx);
                        }
                    }
                    (_, address) => {
                        if let Some(output) = player.networks.get_mut(&self.id) {
                            output.set_address(address, window, cx);
                        }
                    }
                }
            }
            (
                OutputCommand::Range(
                    range @ RangeShortcut {
                        operation: RangeOperation::Set,
                        ..
                    },
                ),
                Some(ActionValue::AxisNumber(AxisNumberValue {
                    axis: Some(axis),
                    value,
                    ..
                })),
            ) => {
                if let Some(adjustment) = range.set(*value) {
                    player.set_output_range(self.id, *axis, adjustment, window, cx);
                }
            }
            (OutputCommand::Range(range), Some(ActionValue::OutputRange(settings))) => {
                if let Some(axis) = settings.axis
                    && let Some(adjustment) = range.adjustment(*settings, gesture)
                {
                    player.set_output_range(self.id, axis, adjustment, window, cx);
                }
            }
            _ => {}
        }
        None
    }

    fn execute_connection(
        self,
        command: ConnectionCommand,
        window: &Window,
        cx: &mut Context<Player>,
    ) -> Task<Result<(), String>> {
        use ConnectionCommand::{Connect, Disconnect, Toggle};

        cx.spawn_in(window, async move |this, cx| {
            loop {
                let (submitted, completion) = Player::update_desktop(&this, cx, |player, _, cx| {
                    let Some(connection) = self.state(player) else {
                        return (true, None);
                    };
                    let idle = !connection.busy();
                    if idle {
                        match (command, connection) {
                            (Connect | Toggle, Connection::Disconnected) => {
                                player.begin_output_connect(self.id, cx);
                            }
                            (Disconnect | Toggle, Connection::Connected) => {
                                player.begin_output_disconnect(self.id, cx);
                            }
                            _ => {}
                        }
                    }
                    let completion = self.state(player).is_some_and(Connection::busy).then(|| {
                        let (send, receive) = oneshot::channel();
                        let mut send = Some(send);
                        let observation = cx.observe_self(move |player, _| {
                            if !self.state(player).is_some_and(Connection::busy)
                                && let Some(send) = send.take()
                            {
                                let _ = send.send(());
                            }
                        });
                        (observation, receive)
                    });
                    (idle, completion)
                })
                .ok_or_else(|| "Desktop window closed".to_owned())?;
                if let Some((_observation, completion)) = completion {
                    completion.await.map_err(|error| error.to_string())?;
                }
                if submitted {
                    return Ok(());
                }
            }
        })
    }
}

impl Player {
    fn set_output_auto_connect(
        &mut self,
        id: OutputId,
        enabled: Option<bool>,
        cx: &mut Context<Self>,
    ) {
        if let Some(output) = self.output_entry_mut(id) {
            output.set_auto_connect(enabled);
        }
        cx.notify();
    }

    pub(in crate::app) fn set_output_range(
        &mut self,
        id: OutputId,
        axis: AxisId,
        adjustment: RangeAdjustment,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(output) = self.output_entry_mut(id) {
            output.set_range(axis, adjustment, window, cx);
        }
        cx.notify();
    }

    pub(in crate::app) fn register_output_connections(&mut self, cx: &mut Context<Self>) {
        for id in self.output_order.clone() {
            self.register_output_connection(id, cx);
        }
    }

    pub(super) fn register_output_connection(&mut self, id: OutputId, cx: &mut Context<Self>) {
        let Some(instance) = self.live_output_at(id).map(|live| live.instance) else {
            return;
        };
        self.shortcuts.update(cx, |shortcuts, cx| {
            shortcuts.add_output_connections(id, instance, cx);
        });
    }

    fn begin_output_connect(&mut self, id: OutputId, cx: &mut Context<Self>) {
        match id.kind {
            OutputKind::Serial => {
                if let Some(output) = self.serial.get(&id.index) {
                    self.connect_serial(id.index, output.port.entity_id(), false, cx);
                }
            }
            OutputKind::Buttplug => self.connect_buttplug(id.index, false, cx),
            OutputKind::Handy => self.connect_handy(id.index, false, cx),
            OutputKind::File => self.toggle_recording(id, cx),
            OutputKind::Udp | OutputKind::Tcp | OutputKind::WebSocket | OutputKind::Pipe => {
                self.connect_network(id, false, cx);
            }
        }
    }
}
