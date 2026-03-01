//! Network outputs share their endpoint and fixed-update controls.

use std::{
    io,
    sync::{Arc, atomic::Ordering},
    time::Duration,
};

use gpui::{App, Context, Entity, Window, prelude::*};
use gpui_component::{
    input::InputState,
    slider::{SliderEvent, SliderState, SliderValue},
};
use rfp_adapters::outputs::{
    pipe_output::PipeOutputConnection,
    tcode_worker::{OutputWorker, PolledOutputState},
    tcp_output::{TcpOutputConnection, TcpOutputConnector},
    udp::{UdpConnection, UdpOutputConnector},
    websocket_output::{WebSocketOutputConnection, endpoint_uri},
};
use rfp_core::axis::AxisId;
use tokio::runtime::Handle;

use super::{LiveOutput, OutputState, subscribe_duration};
use crate::{
    app::{
        Connection, DesktopPlayback, Player,
        settings::{NetworkAddress, NetworkSettings, OutputId, OutputKind, TCodeUpdateMode},
        shortcuts::ShortcutInput,
        widgets::range::{self, move_range, range_values},
    },
    i18n::tr,
};

mod controls;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::app) enum Transport {
    Udp,
    Tcp,
    WebSocket,
    Pipe,
}

impl Transport {
    pub(in crate::app) fn for_kind(kind: OutputKind) -> Option<Self> {
        match kind {
            OutputKind::Udp => Some(Self::Udp),
            OutputKind::Tcp => Some(Self::Tcp),
            OutputKind::WebSocket => Some(Self::WebSocket),
            OutputKind::Pipe => Some(Self::Pipe),
            _ => None,
        }
    }

    pub(in crate::app) fn kind(self) -> OutputKind {
        match self {
            Self::Udp => OutputKind::Udp,
            Self::Tcp => OutputKind::Tcp,
            Self::WebSocket => OutputKind::WebSocket,
            Self::Pipe => OutputKind::Pipe,
        }
    }

    /// Static element-id names, so each render needs no formatted ids.
    fn element_names(self) -> (&'static str, &'static str) {
        match self {
            Self::Udp => ("network-panel-UDP", "network-disclosure-UDP"),
            Self::Tcp => ("network-panel-TCP", "network-disclosure-TCP"),
            Self::WebSocket => ("network-panel-WebSocket", "network-disclosure-WebSocket"),
            Self::Pipe => ("network-panel-Pipe", "network-disclosure-Pipe"),
        }
    }

    fn interval_bounds(self) -> (u32, u32) {
        match self {
            Self::Udp | Self::Tcp | Self::Pipe => (3, 33),
            Self::WebSocket => (16, 200),
        }
    }

    pub(super) fn defaults(self) -> NetworkSettings {
        match self {
            Self::Udp => NetworkSettings::default(),
            Self::Tcp => NetworkSettings::tcp(),
            Self::WebSocket => NetworkSettings::websocket(),
            Self::Pipe => NetworkSettings::pipe(),
        }
    }
}

enum ConnectedSocket {
    Udp(UdpConnection),
    Tcp(TcpOutputConnection),
    WebSocket(Box<WebSocketOutputConnection>),
    Pipe(PipeOutputConnection),
}

#[derive(Clone, Debug)]
pub(super) enum Connector {
    Udp(UdpOutputConnector),
    Tcp(TcpOutputConnector),
    WebSocket(TcpOutputConnector),
    Pipe,
}

#[derive(Debug)]
enum EndpointInputs {
    Socket {
        host: Entity<InputState>,
        port: Entity<InputState>,
    },
    WebSocket(UriInputs),
    Pipe(Entity<InputState>),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Scheme {
    #[default]
    Ws,
    Wss,
}

impl Scheme {
    fn label(self) -> &'static str {
        match self {
            Self::Ws => "ws",
            Self::Wss => "wss",
        }
    }
}

#[derive(Debug)]
struct UriInputs {
    scheme: Scheme,
    host: Entity<InputState>,
    port: Entity<InputState>,
    path: Entity<InputState>,
}

impl UriInputs {
    fn values(uri: &str) -> (Scheme, String, String, String) {
        let parsed = endpoint_uri(uri).ok();
        let scheme = if parsed.as_ref().is_some_and(|url| url.scheme() == "wss") {
            Scheme::Wss
        } else {
            Scheme::Ws
        };
        let host = parsed
            .as_ref()
            .and_then(|url| url.host_str())
            .unwrap_or_default()
            .to_owned();
        let port = parsed
            .as_ref()
            .and_then(|url| url.port())
            .map(|port| port.to_string())
            .unwrap_or_default();
        let path = parsed
            .as_ref()
            .map(|url| match url.query() {
                Some(query) => format!("{}?{query}", url.path()),
                None => url.path().to_owned(),
            })
            .unwrap_or_default();
        (scheme, host, port, path)
    }

    fn new(uri: &str, window: &mut Window, cx: &mut Context<Player>) -> Self {
        let (scheme, host, port, path) = Self::values(uri);
        Self {
            scheme,
            host: cx.new(|cx| {
                InputState::new(window, cx)
                    .default_value(host)
                    .placeholder(tr().msg_output_network_host_placeholder())
            }),
            port: cx.new(|cx| {
                InputState::new(window, cx)
                    .default_value(port)
                    .placeholder(tr().msg_output_network_port_placeholder())
            }),
            path: cx.new(|cx| {
                InputState::new(window, cx)
                    .default_value(path)
                    .placeholder(tr().msg_output_network_path_placeholder())
            }),
        }
    }

    fn uri(&self, cx: &App) -> io::Result<String> {
        let host = self.host.read(cx).value();
        let host = host.trim();
        if host.is_empty()
            || host.contains(['/', '?', '#', '@', '\\', '\0'])
            || host.chars().any(char::is_whitespace)
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                tr().msg_output_network_invalid_websocket_host(),
            ));
        }
        let host = if host.contains(':') && !host.starts_with('[') {
            format!("[{host}]")
        } else {
            host.to_owned()
        };
        let port = self.port.read(cx).value();
        let port = port.trim();
        let port_suffix = if port.is_empty() {
            String::new()
        } else {
            let port: u16 = port.parse().map_err(|_| {
                io::Error::new(
                    io::ErrorKind::InvalidInput,
                    tr().msg_output_network_invalid_websocket_port(),
                )
            })?;
            format!(":{port}")
        };
        let path = self.path.read(cx).value();
        let path = path.trim();
        let separator = if path.starts_with('/') { "" } else { "/" };
        Ok(format!(
            "{}://{host}{port_suffix}{separator}{path}",
            self.scheme.label()
        ))
    }
}

#[derive(Debug)]
pub(in crate::app) struct NetworkOutput {
    state: Arc<OutputState<NetworkSettings>>,
    pub(super) connector: Connector,
    pub(in crate::app) live: LiveOutput,
    pub(in crate::app) visible: bool,
    transport: Transport,
    endpoint: EndpointInputs,
    interval: Entity<SliderState>,
    additional_elapsed: Entity<InputState>,
    polled_duration: Entity<InputState>,
    ranges: range::Sliders,
    _subscriptions: Vec<gpui::Subscription>,
    _range_subscriptions: Vec<gpui::Subscription>,
}

impl NetworkOutput {
    fn is_instance(&self, instance: gpui::EntityId) -> bool {
        self.interval.entity_id() == instance && !self.live.removed
    }

    pub(super) fn set_address(
        &mut self,
        address: NetworkAddress,
        window: &mut Window,
        cx: &mut Context<Player>,
    ) {
        let mut set_input = |input: &Entity<InputState>, value: String| {
            input.update(cx, |input, cx| input.set_value(value, window, cx));
        };
        match (&mut self.endpoint, &address) {
            (
                EndpointInputs::Socket { host, port },
                NetworkAddress::Socket {
                    host: name,
                    port: number,
                },
            ) => {
                set_input(host, name.clone());
                set_input(port, number.to_string());
            }
            (EndpointInputs::Pipe(input), NetworkAddress::Pipe { pipe_name }) => {
                set_input(input, pipe_name.clone());
            }
            (EndpointInputs::WebSocket(inputs), NetworkAddress::WebSocket { uri }) => {
                let (scheme, host, port, path) = UriInputs::values(uri);
                inputs.scheme = scheme;
                set_input(&inputs.host, host);
                set_input(&inputs.port, port);
                set_input(&inputs.path, path);
            }
            _ => return,
        }
        // The connect attempt captures its endpoint before opening a socket.
        let mut settings = self.state.settings();
        settings.address = address;
        self.state.set_settings(settings);
        cx.notify();
    }

    pub(in crate::app) fn new(
        (transport, index): (Transport, usize),
        settings: NetworkSettings,
        playback: &DesktopPlayback,
        runtime: Handle,
        buttons: ShortcutInput,
        window: &mut Window,
        cx: &mut Context<Player>,
    ) -> Self {
        let id = OutputId {
            kind: transport.kind(),
            index,
        };
        let endpoint = match &settings.address {
            NetworkAddress::Socket { host, port } => EndpointInputs::Socket {
                host: cx.new(|cx| {
                    InputState::new(window, cx)
                        .default_value(host.clone())
                        .placeholder(tr().msg_output_network_host_placeholder())
                }),
                port: cx.new(|cx| {
                    InputState::new(window, cx)
                        .default_value(port.to_string())
                        .placeholder(tr().msg_output_network_port_placeholder())
                }),
            },
            NetworkAddress::WebSocket { uri } => {
                EndpointInputs::WebSocket(UriInputs::new(uri, window, cx))
            }
            NetworkAddress::Pipe { pipe_name } => EndpointInputs::Pipe(cx.new(|cx| {
                InputState::new(window, cx)
                    .default_value(pipe_name.clone())
                    .placeholder(tr().msg_output_network_pipe_placeholder())
            })),
        };
        let (minimum, maximum) = transport.interval_bounds();
        let reversed = minimum + maximum;
        let interval = cx.new(|_| {
            SliderState::new()
                .min(minimum as f32)
                .max(maximum as f32)
                .step(1.0)
                .default_value(
                    (reversed - settings.fixed.interval_ms.clamp(minimum, maximum)) as f32,
                )
        });
        let additional_elapsed = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(settings.fixed.additional_elapsed_ms.to_string())
        });
        let polled_duration = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(settings.additional_polled_duration_ms.to_string())
        });
        let instance = interval.entity_id();
        let subscriptions = vec![
            cx.subscribe(&interval, move |this, _, event: &SliderEvent, cx| {
                if let SliderEvent::Change(SliderValue::Single(value)) = event
                    && let Some(output) = this.network_instance(id, instance)
                {
                    let mut settings = output.state.settings();
                    settings.fixed.interval_ms = reversed - (*value as u32).clamp(minimum, maximum);
                    output.state.set_settings(settings);
                    cx.notify();
                }
            }),
            subscribe_duration(
                &additional_elapsed,
                window,
                cx,
                move |player| {
                    player
                        .network_instance(id, instance)
                        .map(|output| output.state.as_ref())
                },
                |settings| &mut settings.fixed.additional_elapsed_ms,
            ),
            subscribe_duration(
                &polled_duration,
                window,
                cx,
                move |player| {
                    player
                        .network_instance(id, instance)
                        .map(|output| output.state.as_ref())
                },
                |settings| &mut settings.additional_polled_duration_ms,
            ),
        ];
        let visible = settings.visible;
        let state = OutputState::new(id, settings, playback, runtime, buttons);
        state.watch_device(cx);
        let (ranges, range_subscriptions) =
            Self::range_sliders(id, instance, &state, &playback.axis_ids(), window, cx);
        Self {
            visible,
            transport,
            state,
            connector: match transport {
                Transport::Udp => Connector::Udp(UdpOutputConnector::default()),
                Transport::Tcp => Connector::Tcp(TcpOutputConnector::default()),
                Transport::WebSocket => Connector::WebSocket(TcpOutputConnector::default()),
                Transport::Pipe => Connector::Pipe,
            },
            live: LiveOutput::default(),
            endpoint,
            interval,
            additional_elapsed,
            polled_duration,
            ranges,
            _subscriptions: subscriptions,
            _range_subscriptions: range_subscriptions,
        }
    }

    fn range_sliders(
        id: OutputId,
        instance: gpui::EntityId,
        state: &OutputState<NetworkSettings>,
        axes: &[AxisId],
        window: &mut Window,
        cx: &mut Context<Player>,
    ) -> (range::Sliders, Vec<gpui::Subscription>) {
        range::sliders(
            axes,
            |axis| state.axis_limits(axis),
            move |player, axis, (lower, upper), cx| {
                let output = player.network_instance(id, instance)?;
                let mut settings = output.state.settings();
                let range = settings.fixed.axes.entry(axis).or_default();
                *range = move_range(*range, lower, upper);
                let accepted = range_values(*range);
                output.state.set_settings(settings);
                cx.notify();
                Some(accepted)
            },
            window,
            cx,
        )
    }

    /// Rebuilds the range sliders after a live device change.
    pub(in crate::app) fn sync_ranges(
        &mut self,
        id: OutputId,
        axes: &[AxisId],
        window: &mut Window,
        cx: &mut Context<Player>,
    ) {
        if !range::follows(&self.ranges, axes) {
            (self.ranges, self._range_subscriptions) =
                Self::range_sliders(id, self.interval.entity_id(), &self.state, axes, window, cx);
        }
    }

    fn read_inputs(&self, cx: &App) -> io::Result<NetworkSettings> {
        let mut settings = self.state.settings();
        settings.address = match &self.endpoint {
            EndpointInputs::Socket { host, port } => NetworkAddress::Socket {
                host: host.read(cx).value().trim().to_owned(),
                port: port.read(cx).value().trim().parse().map_err(|_| {
                    io::Error::new(
                        io::ErrorKind::InvalidInput,
                        tr().msg_output_network_invalid_port(),
                    )
                })?,
            },
            EndpointInputs::WebSocket(inputs) => NetworkAddress::WebSocket {
                uri: inputs.uri(cx)?,
            },
            EndpointInputs::Pipe(input) => NetworkAddress::Pipe {
                pipe_name: input.read(cx).value().to_string(),
            },
        };
        if !settings.fixed.offload_elapsed_time {
            settings
                .fixed
                .set_additional_elapsed(self.additional_elapsed.read(cx).value().as_str())?;
        }
        settings.validate()?;
        Ok(settings)
    }

    pub(in crate::app) fn settings(&self, expanded: bool, cx: &App) -> NetworkSettings {
        if self.live.removed {
            return match self.connector {
                Connector::Udp(_) => NetworkSettings::default(),
                Connector::Tcp(_) => NetworkSettings::tcp(),
                Connector::WebSocket(_) => NetworkSettings::websocket(),
                Connector::Pipe => NetworkSettings::pipe(),
            };
        }
        let mut settings = self
            .read_inputs(cx)
            .unwrap_or_else(|_| self.state.settings());
        settings.visible = self.visible;
        settings.expanded = expanded;
        settings
    }
}

impl PolledOutputState for OutputState<NetworkSettings> {
    fn additional_duration_ms(&self) -> f64 {
        self.settings
            .read()
            .unwrap_or_else(|error| error.into_inner())
            .additional_polled_duration_ms
    }

    fn use_cubic_moves(&self) -> bool {
        self.settings
            .read()
            .unwrap_or_else(|error| error.into_inner())
            .cubic_moves
    }
}

impl Player {
    pub(in crate::app) fn start_output_scan(&self, cx: &mut Context<Self>) {
        if self.playback.device_recovery() {
            return;
        }
        let delay = self.output_scan.settings(cx).delay_ms;
        let executor = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            executor.timer(Duration::from_millis(delay.into())).await;
            while let Ok(interval) = this.update(cx, |player, cx| {
                player.scan_serial_outputs(cx);
                let ready: Vec<_> = player
                    .networks
                    .iter()
                    .filter(|(id, output)| {
                        output.visible
                            && output.live.connection == Connection::Disconnected
                            && output.state.settings().auto_connect
                            && !player.auto_connect_suspended(**id)
                    })
                    .map(|(&id, _)| id)
                    .collect();
                for id in ready {
                    player.connect_network(id, true, cx);
                }
                let suspended =
                    |kind, index| player.auto_connect_suspended(OutputId { kind, index });
                let buttplug = player
                    .buttplugs
                    .iter()
                    .filter(|(index, output)| {
                        output.can_auto_connect() && !suspended(OutputKind::Buttplug, **index)
                    })
                    .map(|(&index, _)| index)
                    .collect::<Vec<_>>();
                for index in buttplug {
                    player.connect_buttplug(index, true, cx);
                }
                let suspended =
                    |kind, index| player.auto_connect_suspended(OutputId { kind, index });
                let handy = player
                    .handy_outputs
                    .iter()
                    .filter(|(index, output)| {
                        output.can_auto_connect(cx) && !suspended(OutputKind::Handy, **index)
                    })
                    .map(|(&index, _)| index)
                    .collect::<Vec<_>>();
                for index in handy {
                    player.connect_handy(index, true, cx);
                }
                player.output_scan.settings(cx).interval_ms
            }) {
                executor
                    .timer(Duration::from_millis(u64::from(interval).max(10)))
                    .await;
            }
        })
        .detach();
    }

    fn network_instance(&self, id: OutputId, instance: gpui::EntityId) -> Option<&NetworkOutput> {
        self.networks
            .get(&id)
            .filter(|output| output.is_instance(instance))
    }

    fn network_output(&self, id: OutputId) -> &NetworkOutput {
        &self.networks[&id]
    }

    pub(super) fn add_network(
        &mut self,
        transport: Transport,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<OutputId> {
        let kind = transport.kind();
        let id = (0..).map(|index| OutputId { kind, index }).find(|id| {
            self.networks
                .get(id)
                .is_none_or(|output| !output.visible && !output.live.connection.busy())
        })?;
        if self
            .networks
            .get(&id)
            .is_none_or(|output| output.live.removed)
        {
            let mut network = NetworkOutput::new(
                (transport, id.index),
                transport.defaults(),
                &self.playback,
                self.runtime.clone(),
                self.shortcuts.read(cx).input_channel(),
                window,
                cx,
            );
            if let Some(previous) = self.networks.get_mut(&id) {
                network.live.generation = previous.live.generation;
                // Retain the connector while a canceled hostname lookup drains.
                std::mem::swap(&mut network.connector, &mut previous.connector);
            }
            self.networks.insert(id, network);
        }
        if let Some(output) = self.networks.get_mut(&id) {
            output.visible = true;
        }
        self.activate_added_output(id, cx);
        cx.notify();
        Some(id)
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    /// Rebuilds the idle network output from `settings`.
    pub(super) fn replace_network(
        &mut self,
        (transport, index): (Transport, usize),
        settings: NetworkSettings,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let id = OutputId {
            kind: transport.kind(),
            index,
        };
        let mut network = NetworkOutput::new(
            (transport, index),
            settings,
            &self.playback,
            self.runtime.clone(),
            self.shortcuts.read(cx).input_channel(),
            window,
            cx,
        );
        if let Some(previous) = self.networks.get_mut(&id) {
            network.live.carry_from(&mut previous.live);
            // Retain the connector while a canceled hostname lookup drains.
            std::mem::swap(&mut network.connector, &mut previous.connector);
        }
        self.networks.insert(id, network);
    }

    fn toggle_network(&mut self, id: OutputId, cx: &mut Context<Self>) {
        let output = self.network_output(id);
        if output.live.connection.busy() {
            return;
        }
        if output.live.worker.is_some() {
            self.begin_output_disconnect(id, cx);
            return;
        }
        self.connect_network(id, false, cx);
    }

    pub(super) fn connect_network(
        &mut self,
        id: OutputId,
        automatic: bool,
        cx: &mut Context<Self>,
    ) {
        if !self.motion_output_allowed(automatic, cx) {
            return;
        }
        if !automatic {
            self.forget_stopped_output(id);
        }
        let configuration = self
            .network_output(id)
            .read_inputs(cx)
            .and_then(|settings| {
                let endpoint = settings.endpoint()?;
                let encoder = self.output_encoder()?;
                Ok((settings, endpoint, encoder))
            });
        let (settings, endpoint, encoder) = match configuration {
            Ok(configuration) => configuration,
            Err(error) => {
                if !automatic {
                    self.errors.report(error.to_string().into());
                    cx.notify();
                }
                return;
            }
        };
        let polled = settings.update_mode == TCodeUpdateMode::Polled;
        let Some(output) = self.networks.get_mut(&id) else {
            return;
        };
        let generation = output.live.begin_connect(automatic);
        output.state.clear_halt();
        output.state.set_settings(settings);
        let connector = output.connector.clone();
        let connect = self.runtime.spawn(async move {
            match connector {
                Connector::Udp(connector) => {
                    connector.connect(&endpoint).await.map(ConnectedSocket::Udp)
                }
                Connector::Tcp(connector) => {
                    let timeout = Some(connect_timeout(automatic));
                    connector
                        .connect(endpoint, timeout)
                        .await
                        .map(ConnectedSocket::Tcp)
                }
                Connector::WebSocket(connector) => {
                    let uri = endpoint_uri(&endpoint).map_err(io::Error::other)?;
                    let timeout = Some(connect_timeout(automatic));
                    WebSocketOutputConnection::connect(uri, connector, timeout)
                        .await
                        .map(|connection| ConnectedSocket::WebSocket(Box::new(connection)))
                        .map_err(io::Error::other)
                }
                Connector::Pipe => PipeOutputConnection::connect(endpoint)
                    .await
                    .map(ConnectedSocket::Pipe),
            }
        });
        output.live.connect_attempt = Some(connect.abort_handle());
        cx.spawn(async move |this, cx| {
            let connection = connect
                .await
                .map_err(io::Error::other)
                .and_then(|result| result);
            let _ = this.update(cx, |this, cx| {
                let Some(output) = this.networks.get_mut(&id) else {
                    return;
                };
                if output.live.generation != generation {
                    return;
                }
                output.live.connect_attempt.take();
                if automatic && (connection.is_err() || !output.state.settings().auto_connect) {
                    output.live.disconnected();
                    cx.notify();
                    return;
                }
                let state = output.state.clone();
                state.input_generation.store(generation, Ordering::Relaxed);
                state.reset_device();
                let worker = connection.and_then(|connection| match connection {
                    ConnectedSocket::Udp(connection) if polled => OutputWorker::start_polled_udp(
                        connection,
                        this.output_axes(),
                        encoder,
                        state,
                        this.playback.client().subscribe_polled(),
                    ),
                    ConnectedSocket::Udp(connection) => {
                        OutputWorker::start_udp(connection, this.output_axes(), encoder, state)
                    }
                    ConnectedSocket::Tcp(connection) if polled => OutputWorker::start_polled_tcp(
                        connection,
                        this.output_axes(),
                        encoder,
                        state,
                        this.playback.client().subscribe_polled(),
                    ),
                    ConnectedSocket::Tcp(connection) => {
                        OutputWorker::start_tcp(connection, this.output_axes(), encoder, state)
                    }
                    ConnectedSocket::Pipe(connection) if polled => OutputWorker::start_polled_pipe(
                        connection,
                        this.output_axes(),
                        encoder,
                        state,
                        this.playback.client().subscribe_polled(),
                    ),
                    ConnectedSocket::Pipe(connection) => {
                        OutputWorker::start_pipe(connection, this.output_axes(), encoder, state)
                    }
                    ConnectedSocket::WebSocket(connection) if polled => {
                        OutputWorker::start_polled_websocket(
                            *connection,
                            this.output_axes(),
                            encoder,
                            state,
                            this.runtime.clone(),
                            this.playback.client().subscribe_polled(),
                        )
                    }
                    ConnectedSocket::WebSocket(connection) => OutputWorker::start_websocket(
                        *connection,
                        this.output_axes(),
                        encoder,
                        state,
                        this.runtime.clone(),
                    ),
                });
                this.install_output(id, generation, worker, cx);
            });
        })
        .detach();
        cx.notify();
    }
}

impl Player {
    /// The listed network output of `transport` set to `address`, a
    /// connected one first.
    fn network_for(&self, transport: Transport, address: &NetworkAddress) -> Option<OutputId> {
        let candidates = self
            .networks
            .iter()
            .filter(|(_, output)| output.visible && !output.live.removed)
            .map(|(id, output)| NetworkCandidate {
                id: *id,
                address: output
                    .state
                    .with_settings(|settings| settings.address.clone()),
                connection: output.live.connection,
            });
        match network_accept(candidates, transport, address) {
            NetworkAccept::Reuse { id, .. } => Some(id),
            NetworkAccept::Add => None,
        }
    }

    /// The state of the network output of `transport` set to `address`.
    pub(in crate::app) fn network_connection(
        &self,
        transport: Transport,
        address: &NetworkAddress,
    ) -> Option<Connection> {
        let id = self.network_for(transport, address)?;
        Some(self.networks.get(&id)?.live.connection)
    }

    /// Whether the network output of `transport` set to `address` connects
    /// it by itself.
    pub(in crate::app) fn network_auto_connects(
        &self,
        transport: Transport,
        address: &NetworkAddress,
    ) -> bool {
        self.network_for(transport, address).is_some_and(|id| {
            self.networks
                .get(&id)
                .is_some_and(|output| output.state.with_settings(|settings| settings.auto_connect))
                && !self.auto_connect_suspended(id)
        })
    }

    /// Connects a network output of `transport` to `address`, adding one
    /// set to it when none is.
    pub(in crate::app) fn connect_network_address(
        &mut self,
        transport: Transport,
        address: NetworkAddress,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let id = match self.network_for(transport, &address) {
            Some(id) => id,
            None => {
                let Some(id) = self.add_network(transport, window, cx) else {
                    return;
                };
                if let Some(output) = self.networks.get_mut(&id) {
                    output.set_address(address, window, cx);
                }
                id
            }
        };
        if self
            .networks
            .get(&id)
            .is_some_and(|output| output.live.connection == Connection::Disconnected)
        {
            self.connect_network(id, false, cx);
        }
    }
}

/// A shown network output an accepted offer may reuse.
#[derive(Clone, Debug)]
struct NetworkCandidate {
    id: OutputId,
    address: NetworkAddress,
    connection: Connection,
}

/// What accepting an offer of a network device does.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum NetworkAccept {
    /// Reuses the output already set to the device, connecting it unless it
    /// is connected or on the way.
    Reuse { id: OutputId, connect: bool },
    /// Adds an output set to the device and connects it.
    Add,
}

/// Picks the output of `transport` already set to `address`, the connected
/// one first, then the lowest index; else adds one.
fn network_accept(
    candidates: impl IntoIterator<Item = NetworkCandidate>,
    transport: Transport,
    address: &NetworkAddress,
) -> NetworkAccept {
    candidates
        .into_iter()
        .filter(|candidate| {
            candidate.id.kind == transport.kind() && same_address(&candidate.address, address)
        })
        .min_by_key(|candidate| {
            (
                candidate.connection != Connection::Connected,
                candidate.id.index,
            )
        })
        .map_or(NetworkAccept::Add, |candidate| NetworkAccept::Reuse {
            id: candidate.id,
            connect: candidate.connection == Connection::Disconnected,
        })
}

/// Whether two network addresses reach the same device.
fn same_address(first: &NetworkAddress, second: &NetworkAddress) -> bool {
    match (first, second) {
        (
            NetworkAddress::Socket { host, port },
            NetworkAddress::Socket {
                host: other_host,
                port: other_port,
            },
        ) => {
            let bare = |host: &str| {
                host.trim()
                    .trim_start_matches('[')
                    .trim_end_matches(']')
                    .to_ascii_lowercase()
            };
            port == other_port && bare(host) == bare(other_host)
        }
        (NetworkAddress::WebSocket { uri }, NetworkAddress::WebSocket { uri: other }) => {
            rfp_adapters::sources::funlink::same_endpoint(uri.trim(), other.trim())
        }
        _ => false,
    }
}

impl super::OutputDetail for NetworkOutput {
    output_detail_fields!(tcode);

    fn set_visible(&mut self, visible: bool) {
        self.visible = visible;
    }

    fn detail(&self, _: &gpui::App) -> Option<gpui::SharedString> {
        self.state
            .with_settings(|settings| settings.endpoint().ok())
            .map(Into::into)
    }

    fn toggle_axis(&mut self, axis: AxisId) -> bool {
        self.state.toggle_axis(axis);
        true
    }
}

/// Scans give up quickly. A manual connect to a powered-off device would
/// otherwise wait for the kernel's SYN retries, about two minutes on Linux,
/// with the card stuck in Connecting.
fn connect_timeout(automatic: bool) -> Duration {
    if automatic {
        Duration::from_millis(500)
    } else {
        Duration::from_secs(10)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn socket(host: &str, port: u16) -> NetworkAddress {
        NetworkAddress::Socket {
            host: host.into(),
            port,
        }
    }

    fn candidate(
        kind: OutputKind,
        index: usize,
        address: NetworkAddress,
        connection: Connection,
    ) -> NetworkCandidate {
        NetworkCandidate {
            id: OutputId { kind, index },
            address,
            connection,
        }
    }

    /// Accepting a Funlink offer of a network device reuses the output
    /// already set to its transport and address, the connected one first,
    /// and adds one otherwise.
    #[test]
    fn accepting_a_funlink_network_offer_reuses_or_adds_an_output() {
        let device = socket("192.168.1.20", 8000);
        // None yet: one is added.
        assert_eq!(
            network_accept(Vec::new(), Transport::Udp, &device),
            NetworkAccept::Add
        );
        // Another transport, port or host does not count.
        let others = vec![
            candidate(OutputKind::Tcp, 0, device.clone(), Connection::Disconnected),
            candidate(
                OutputKind::Udp,
                1,
                socket("192.168.1.20", 8001),
                Connection::Disconnected,
            ),
            candidate(
                OutputKind::Udp,
                2,
                socket("192.168.1.21", 8000),
                Connection::Disconnected,
            ),
        ];
        assert_eq!(
            network_accept(others.clone(), Transport::Udp, &device),
            NetworkAccept::Add
        );
        // A disconnected output set to the device is reused and connected;
        // brackets and case in the host do not matter.
        let mut reusable = others.clone();
        reusable.push(candidate(
            OutputKind::Udp,
            3,
            socket(" 192.168.1.20 ", 8000),
            Connection::Disconnected,
        ));
        assert_eq!(
            network_accept(reusable.clone(), Transport::Udp, &device),
            NetworkAccept::Reuse {
                id: OutputId {
                    kind: OutputKind::Udp,
                    index: 3
                },
                connect: true,
            }
        );
        // A connected one wins over a lower index and is left as it is.
        reusable.push(candidate(
            OutputKind::Udp,
            4,
            device.clone(),
            Connection::Connected,
        ));
        assert_eq!(
            network_accept(reusable, Transport::Udp, &device),
            NetworkAccept::Reuse {
                id: OutputId {
                    kind: OutputKind::Udp,
                    index: 4
                },
                connect: false,
            }
        );
        // One still connecting is not connected again.
        let connecting = vec![candidate(
            OutputKind::Tcp,
            0,
            socket("[FD00::5]", 8001),
            Connection::Connecting,
        )];
        assert_eq!(
            network_accept(connecting, Transport::Tcp, &socket("fd00::5", 8001)),
            NetworkAccept::Reuse {
                id: OutputId {
                    kind: OutputKind::Tcp,
                    index: 0
                },
                connect: false,
            }
        );
        // WebSocket outputs match by endpoint.
        let ws = NetworkAddress::WebSocket {
            uri: "ws://192.168.1.20:81/tcode".into(),
        };
        let websockets = vec![candidate(
            OutputKind::WebSocket,
            0,
            ws.clone(),
            Connection::Disconnected,
        )];
        assert!(matches!(
            network_accept(websockets, Transport::WebSocket, &ws),
            NetworkAccept::Reuse { connect: true, .. }
        ));
    }
}
