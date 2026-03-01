//! Inputs that let other programs move the axes: a virtual serial port and
//! UDP and TCP listeners for programs that drive a TCode device, and an
//! Intiface relay for programs that drive devices through Intiface. See `docs/INPUTS.md`.

use std::{path::PathBuf, sync::Arc};

#[cfg(target_os = "linux")]
use rfp_adapters::inputs::usb_gadget::{GadgetError, UsbGadget};
#[cfg(target_os = "linux")]
use rfp_adapters::inputs::virtual_serial;
#[cfg(any(target_os = "linux", target_os = "macos"))]
use rfp_adapters::inputs::virtual_serial::VirtualSerial;
use rfp_adapters::inputs::{
    MotionSink,
    intiface_relay::{self, IntifaceRelay},
    tcode_network::{self, TcpInput, UdpInput},
};
use rfp_core::axis::AxisId;
use serde::{Deserialize, Serialize};

use super::{
    web_pages::{WebPageSettings, WebPages},
    *,
};
use crate::i18n::tr;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct InputSettings {
    pub virtual_serial: VirtualSerialSettings,
    pub intiface_relay: IntifaceRelaySettings,
    pub tcode_network: TcodeNetworkSettings,
    /// The web pages answered for good, which the TCode network input and
    /// the Intiface relay let in or refuse without asking.
    pub web_pages: WebPageSettings,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct VirtualSerialSettings {
    pub enabled: bool,
    pub mode: VirtualSerialMode,
    /// Optional device basename under /dev for the USB host port.
    pub usb_name: String,
    /// The pseudo-terminal's path, `rustyfunplayer/tcode` in the runtime
    /// directory when unset.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<PathBuf>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum VirtualSerialMode {
    /// A pseudo-terminal, which needs no privileges.
    #[default]
    PseudoTerminal,
    /// A USB serial device that udev lists, which needs an administrator
    /// password once per boot. A pseudo-terminal stands in when the kernel
    /// cannot provide one.
    UsbGadget,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct IntifaceRelaySettings {
    pub enabled: bool,
    pub port: u16,
    /// The axes programs see as devices, in device order.
    pub axes: Vec<AxisId>,
}

impl Default for IntifaceRelaySettings {
    fn default() -> Self {
        Self {
            enabled: false,
            port: intiface_relay::DEFAULT_PORT,
            axes: vec![AxisId::STROKE],
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct TcodeNetworkSettings {
    pub enabled: bool,
    pub udp_port: u16,
    pub tcp_port: u16,
}

impl Default for TcodeNetworkSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            udp_port: tcode_network::DEFAULT_PORT,
            tcp_port: tcode_network::DEFAULT_PORT,
        }
    }
}

#[derive(Debug, Default)]
pub(super) struct Inputs {
    pub settings: InputSettings,
    pub web_pages: WebPages,
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    serial: Option<VirtualSerial>,
    relay: Option<IntifaceRelay>,
    /// The programs connected to the relay.
    relay_clients: Vec<String>,
    /// Bumped by every relay start and stop, so a start that finishes
    /// after a newer one is dropped.
    relay_generation: u64,
    /// Bumped by every serial open and close, so an open that finishes
    /// after a newer one is dropped.
    serial_generation: u64,
    /// Whether a USB serial device is being created.
    serial_pending: bool,
    udp: Option<UdpInput>,
    tcp: Option<TcpInput>,
    /// How many programs are connected over TCP.
    tcp_clients: usize,
    /// Bumped by every network start and stop, so a start that finishes
    /// after a newer one is dropped.
    network_generation: u64,
}

impl Inputs {
    /// `profile` is the settings file the app writes.
    pub fn new(settings: InputSettings, profile: Option<&std::path::Path>) -> Self {
        Self {
            web_pages: WebPages::new(&settings.web_pages, profile),
            settings,
            ..Self::default()
        }
    }

    pub(super) fn stop_serial(&mut self) {
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        {
            self.serial = None;
            self.serial_generation += 1;
            self.serial_pending = false;
        }
    }

    pub(super) fn doctor_checks(
        &self,
        relay_source_visible: bool,
    ) -> Vec<super::compatibility::Check> {
        use super::compatibility::{Check, State, Step};
        let tr = tr();
        let settings = &self.settings.virtual_serial;
        let mut serial_ready = false;
        let mut actual = self.serial_status();
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        if let Some(serial) = &self.serial {
            serial_ready = true;
            let device = serial.device().display().to_string();
            actual = if settings.mode == VirtualSerialMode::UsbGadget
                && serial.device().starts_with("/dev/pts")
            {
                serial_ready = false;
                tr.msg_input_serial_status_fallback(actual, device)
            } else {
                tr.msg_input_serial_status_device(actual, device)
            };
        }
        let mode = match settings.mode {
            VirtualSerialMode::PseudoTerminal => tr.msg_input_serial_mode_pseudo_terminal(),
            VirtualSerialMode::UsbGadget => tr.msg_input_serial_mode_usb(),
        };
        vec![
            Check::new(
                tr.msg_input_serial_check(),
                tr.msg_input_serial_detail(mode, actual),
                if !settings.enabled {
                    State::Idle
                } else if serial_ready {
                    State::Ready
                } else {
                    State::Limited
                },
            )
            .steps([Step::Text(tr.msg_input_serial_steps())]),
            Check::new(
                tr.msg_input_relay_check(),
                tr.msg_input_relay_detail(
                    self.relay_status(),
                    self.settings.intiface_relay.port.to_string(),
                ),
                if self.relay.is_some() {
                    State::Ready
                } else if self.settings.intiface_relay.enabled || relay_source_visible {
                    State::Limited
                } else {
                    State::Idle
                },
            )
            .steps([Step::Text(tr.msg_input_relay_steps())]),
            Check::new(
                tr.msg_input_clients_check(),
                if self.relay_clients.is_empty() {
                    tr.msg_input_clients_none()
                } else {
                    tr.list(&self.relay_clients)
                },
                if self.relay_clients.is_empty() {
                    State::Idle
                } else {
                    State::Ready
                },
            ),
            Check::new(
                tr.msg_input_network_check(),
                tr.msg_input_network_detail(self.network_status()),
                if !self.settings.tcode_network.enabled {
                    State::Idle
                } else if self.udp.is_some() && self.tcp.is_some() {
                    State::Ready
                } else {
                    State::Limited
                },
            )
            .steps([Step::Text(tr.msg_input_network_steps())]),
        ]
    }

    /// Closes the port, the relay and the network listeners.
    pub fn stop(&mut self) {
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        {
            self.serial = None;
        }
        self.stop_relay();
        self.stop_network();
        self.serial_generation += 1;
        self.serial_pending = false;
    }

    pub(super) fn stop_relay(&mut self) {
        self.relay = None;
        self.relay_clients.clear();
        self.relay_generation += 1;
    }

    pub(super) fn stop_network(&mut self) {
        self.udp = None;
        self.tcp = None;
        self.tcp_clients = 0;
        self.network_generation += 1;
    }

    /// The open port's path, for display.
    pub fn serial_status(&self) -> String {
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        if let Some(serial) = &self.serial {
            return tr().msg_input_serial_open(serial.path().display().to_string());
        }
        if self.serial_pending {
            tr().msg_input_serial_creating()
        } else if self.settings.virtual_serial.enabled {
            tr().msg_input_serial_closed()
        } else {
            tr().msg_common_off()
        }
    }

    pub fn relay_status(&self) -> String {
        match &self.relay {
            Some(relay) if self.relay_clients.is_empty() => {
                tr().msg_input_relay_listening(relay.port().to_string())
            }
            Some(relay) => tr().msg_input_relay_connected(
                relay.port().to_string(),
                tr().list(&self.relay_clients),
            ),
            None if self.settings.intiface_relay.enabled => tr().msg_input_relay_not_listening(),
            None => tr().msg_common_off(),
        }
    }

    pub fn network_status(&self) -> String {
        let tr = tr();
        let ports: Vec<String> = [
            self.udp
                .as_ref()
                .map(|udp| tr.msg_input_network_udp(udp.port().to_string())),
            self.tcp
                .as_ref()
                .map(|tcp| tr.msg_input_network_tcp(tcp.port().to_string())),
        ]
        .into_iter()
        .flatten()
        .collect();
        if !ports.is_empty() {
            let ports = tr.list(&ports);
            return if self.tcp_clients == 0 {
                tr.msg_input_network_listening(ports)
            } else {
                tr.msg_input_network_connected(
                    ports,
                    tr.integer(i64::try_from(self.tcp_clients).unwrap_or(i64::MAX)),
                )
            };
        }
        if self.settings.tcode_network.enabled {
            tr.msg_input_network_not_listening()
        } else {
            tr.msg_common_off()
        }
    }
}

/// `rustyfunplayer` in the runtime directory, where the port lives.
#[cfg(any(target_os = "linux", target_os = "macos"))]
fn runtime_directory() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .map_or_else(
            || {
                std::env::temp_dir().join(format!(
                    "rustyfunplayer-{}",
                    rustix::process::getuid().as_raw()
                ))
            },
            |runtime| runtime.join("rustyfunplayer"),
        )
}

/// Where programs that list serial ports through `udevadm` find the port.
#[cfg(target_os = "linux")]
pub(super) fn port_listing_directory() -> PathBuf {
    runtime_directory().join("bin")
}

impl Player {
    pub(super) fn start_inputs(&mut self, cx: &mut Context<Self>) {
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        if self.source_is_visible(SourceKind::VirtualSerial.into()) {
            self.open_virtual_serial(cx);
        }
        if self.source_is_visible(SourceKind::IntifaceRelay.into()) {
            self.start_intiface_relay(cx);
        }
        if self.source_is_visible(SourceKind::TcodeNetwork.into()) {
            self.start_tcode_network(cx);
        }
    }

    fn motion_sink(&self) -> Arc<dyn MotionSink> {
        Arc::new(self.playback.client())
    }

    pub(super) fn set_virtual_serial(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.inputs.settings.virtual_serial.enabled = enabled;
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        self.reopen_virtual_serial(cx);
        cx.notify();
    }

    pub(super) fn set_virtual_serial_usb(&mut self, enabled: bool, cx: &mut Context<Self>) {
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        if self.inputs.serial_pending {
            return;
        }
        self.inputs.settings.virtual_serial.mode = if enabled {
            VirtualSerialMode::UsbGadget
        } else {
            VirtualSerialMode::PseudoTerminal
        };
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        self.reopen_virtual_serial(cx);
        cx.notify();
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    fn reopen_virtual_serial(&mut self, cx: &mut Context<Self>) {
        self.inputs.serial = None;
        self.inputs.serial_generation += 1;
        self.inputs.serial_pending = false;
        if self.inputs.settings.virtual_serial.enabled {
            self.open_virtual_serial(cx);
        }
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    fn open_virtual_serial(&mut self, cx: &mut Context<Self>) {
        match self.inputs.settings.virtual_serial.mode {
            #[cfg(target_os = "linux")]
            VirtualSerialMode::UsbGadget => self.open_usb_gadget(None, cx),
            // macOS has no USB gadget, so a pseudo-terminal always serves.
            _ => self.open_pseudo_terminal(cx),
        }
    }

    /// Serves the USB serial device, after creating it if this boot has none
    /// yet. That asks for an administrator password, so it runs off the UI
    /// thread; a pseudo-terminal stands in when it fails.
    #[cfg(target_os = "linux")]
    fn open_usb_gadget(&mut self, replacement: Option<String>, cx: &mut Context<Self>) {
        self.inputs.serial_generation += 1;
        let generation = self.inputs.serial_generation;
        self.inputs.serial_pending = true;
        let name = replacement
            .clone()
            .unwrap_or_else(|| self.inputs.settings.virtual_serial.usb_name.clone());
        let replace = replacement.is_some();
        let task = self.runtime.spawn_blocking(move || {
            if replace {
                return UsbGadget::replace(&name);
            }
            let existing = UsbGadget::find();
            // Older profiles stored USB descriptors, which could contain spaces.
            // Keep those profiles usable until the user applies a device basename.
            let name = if rfp_adapters::inputs::valid_usb_device_name(&name) {
                name.as_str()
            } else {
                ""
            };
            match existing {
                Some(gadget) if gadget.accessible() && gadget.path_matches(name) => Ok(gadget),
                _ => UsbGadget::create(name),
            }
        });
        cx.spawn(async move |this, cx| {
            let result = task
                .await
                .unwrap_or_else(|error| Err(GadgetError::Failed(error.to_string())));
            let _ = this.update(cx, |this, cx| {
                if this.inputs.serial_generation != generation {
                    return;
                }
                this.inputs.serial_pending = false;
                let sink = this.motion_sink();
                let open = |gadget: UsbGadget| {
                    VirtualSerial::open_device(&gadget.device, &gadget.access_path(), sink.clone())
                };
                if result.is_ok()
                    && let Some(name) = replacement
                {
                    this.inputs.settings.virtual_serial.usb_name = name;
                }
                let error = match result.map(open) {
                    Ok(Ok(serial)) => {
                        log::info!(
                            "Virtual serial port open as USB serial device {} ({})",
                            serial.path().display(),
                            serial.device().display()
                        );
                        this.inputs.serial = Some(serial);
                        cx.notify();
                        return;
                    }
                    Ok(Err(error)) => error.to_string(),
                    Err(error) => error.to_string(),
                };
                this.errors.report(tr().msg_input_usb_error(error).into());
                if replace
                    && let Some(gadget) = UsbGadget::find()
                    && let Ok(serial) = open(gadget)
                {
                    this.inputs.serial = Some(serial);
                    cx.notify();
                    return;
                }
                this.open_pseudo_terminal(cx);
            });
        })
        .detach();
        cx.notify();
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    fn open_pseudo_terminal(&mut self, cx: &mut Context<Self>) {
        let link = self
            .inputs
            .settings
            .virtual_serial
            .path
            .clone()
            .unwrap_or_else(|| runtime_directory().join("tcode"));
        match VirtualSerial::open(&link, self.motion_sink()) {
            Ok(serial) => {
                log::info!(
                    "Virtual serial port open at {} ({})",
                    serial.path().display(),
                    serial.device().display()
                );
                #[cfg(target_os = "linux")]
                if let Err(error) =
                    virtual_serial::write_port_listing(&port_listing_directory(), serial.path())
                {
                    log::warn!("Cannot list the virtual serial port for udevadm: {error}");
                }
                self.inputs.serial = Some(serial);
            }
            Err(error) => {
                self.errors.report(
                    tr().msg_input_serial_error(link.display().to_string(), error.to_string())
                        .into(),
                );
            }
        }
        cx.notify();
    }

    pub(super) fn virtual_serial_name_field(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<gpui_component::input::InputState> {
        let name = self.inputs.settings.virtual_serial.usb_name.clone();
        window.use_keyed_state("virtual-serial-name", cx, |window, cx| {
            gpui_component::input::InputState::new(window, cx).default_value(name)
        })
    }

    pub(super) fn can_apply_virtual_serial_name(&self) -> bool {
        cfg!(any(target_os = "linux", target_os = "macos")) && !self.inputs.serial_pending
    }

    pub(super) fn apply_virtual_serial_name(
        &mut self,
        input: &Entity<gpui_component::input::InputState>,
        cx: &mut Context<Self>,
    ) {
        if !self.can_apply_virtual_serial_name() {
            return;
        }
        let name = input.read(cx).value().to_string();
        if !rfp_adapters::inputs::valid_usb_device_name(&name) {
            self.errors.report(tr().msg_input_usb_name_invalid().into());
            cx.notify();
            return;
        }
        if self.inputs.settings.virtual_serial.mode == VirtualSerialMode::UsbGadget {
            #[cfg(target_os = "linux")]
            {
                self.inputs.stop_serial();
                self.open_usb_gadget(Some(name), cx);
            }
        } else {
            self.inputs.settings.virtual_serial.usb_name = name;
            cx.notify();
        }
    }

    pub(super) fn virtual_serial_controls(
        &self,
        input: &Entity<gpui_component::input::InputState>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        use gpui_component::{
            Disableable,
            button::{Button, ButtonVariants},
            input::Input,
        };
        let apply_input = input.clone();
        let usb = self.inputs.settings.virtual_serial.mode == VirtualSerialMode::UsbGadget;
        let disabled = !self.can_apply_virtual_serial_name();

        div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .when(!crate::app::ui::Interface::modern(cx), |panel| {
                panel.p(px(20.0))
            })
            .child(self.inputs.serial_status())
            // Only Linux can create a USB serial device through a gadget.
            .when(cfg!(target_os = "linux"), |panel| {
                panel
                    .child(
                        Button::new("virtual-serial-mode")
                            .disabled(disabled)
                            .ghost()
                            .label(if usb {
                                tr().msg_input_serial_mode_usb()
                            } else {
                                tr().msg_input_serial_mode_pseudo_terminal()
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.set_virtual_serial_usb(!usb, cx)
                            })),
                    )
                    .child(tr().msg_input_usb_name())
                    .child(Input::new(input).aria_label(tr().msg_input_usb_name()))
                    .child(
                        Button::new("virtual-serial-apply")
                            .label(tr().msg_input_usb_apply())
                            .disabled(disabled)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.apply_virtual_serial_name(&apply_input, cx);
                            })),
                    )
            })
    }

    pub(super) fn intiface_relay_controls(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        use gpui_component::input::{Input, InputEvent, InputState};
        let port = self.inputs.settings.intiface_relay.port;
        let input = window.use_keyed_state("intiface-relay-port", cx, |window, cx| {
            InputState::new(window, cx)
                .default_value(tr().msg_input_relay_port_value(port.to_string()))
        });
        let view = cx.entity().downgrade();
        let _subscription = window.use_keyed_state(
            ("intiface-relay-port-subscription", input.entity_id()),
            cx,
            |window, cx| {
                cx.subscribe_in(&input, window, move |_, input, event, window, cx| {
                    if !matches!(event, InputEvent::Blur | InputEvent::PressEnter { .. }) {
                        return;
                    }
                    let value = input.read(cx).value();
                    let _ = view.update(cx, |this, cx| {
                        if let Ok(port) = value.trim().parse::<u16>()
                            && port != 0
                            && port != this.inputs.settings.intiface_relay.port
                        {
                            this.inputs.settings.intiface_relay.port = port;
                            this.inputs.stop_relay();
                            this.start_intiface_relay(cx);
                            cx.notify();
                        }
                        let accepted = tr().msg_input_relay_port_value(
                            this.inputs.settings.intiface_relay.port.to_string(),
                        );
                        input.update(cx, |input, cx| input.set_value(accepted, window, cx));
                    });
                })
            },
        );
        div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .when(!crate::app::ui::Interface::modern(cx), |panel| {
                panel.p(px(20.0))
            })
            .child(self.inputs.relay_status())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .child(tr().msg_source_port())
                    .child(
                        div()
                            .w(px(120.0))
                            .child(Input::new(&input).aria_label(tr().msg_source_port())),
                    ),
            )
            .child(self.web_page_lists(cx))
    }

    pub(super) fn set_intiface_relay(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.inputs.settings.intiface_relay.enabled = enabled;
        self.inputs.stop_relay();
        if enabled {
            self.start_intiface_relay(cx);
        }
        cx.notify();
    }

    fn start_intiface_relay(&mut self, cx: &mut Context<Self>) {
        if !self.source_is_visible(SourceKind::IntifaceRelay.into()) {
            return;
        }
        self.inputs.relay_generation += 1;
        let generation = self.inputs.relay_generation;
        let settings = self.inputs.settings.intiface_relay.clone();
        let sink = self.motion_sink();
        let pages = self.page_gate(cx);
        let task = self.runtime.spawn(async move {
            IntifaceRelay::start(settings.port, settings.axes, sink, pages).await
        });
        cx.spawn(async move |this, cx| {
            let relay = match task.await {
                Ok(Ok(relay)) => relay,
                Ok(Err(error)) => {
                    let _ = this.update(cx, |this, cx| {
                        if this.inputs.relay_generation == generation {
                            this.errors
                                .report(tr().msg_input_relay_error(error.to_string()).into());
                            cx.notify();
                        }
                    });
                    return;
                }
                Err(error) => {
                    log::warn!("The Intiface relay did not start: {error}");
                    return;
                }
            };
            log::info!("Intiface relay listens on port {}", relay.port());
            let mut clients = relay.subscribe();
            let started = this.update(cx, |this, cx| {
                if this.inputs.relay_generation != generation {
                    return false;
                }
                this.inputs.relay = Some(relay);
                cx.notify();
                true
            });
            if !matches!(started, Ok(true)) {
                return;
            }
            while clients.changed().await.is_ok() {
                let connected = clients.borrow_and_update().clone();
                let current = this.update(cx, |this, cx| {
                    if this.inputs.relay_generation != generation {
                        return false;
                    }
                    this.inputs.relay_clients = connected;
                    cx.notify();
                    true
                });
                if !matches!(current, Ok(true)) {
                    return;
                }
            }
        })
        .detach();
    }

    pub(super) fn set_tcode_network(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.inputs.settings.tcode_network.enabled = enabled;
        self.inputs.stop_network();
        if enabled {
            self.start_tcode_network(cx);
        }
        cx.notify();
    }

    fn restart_tcode_network(&mut self, cx: &mut Context<Self>) {
        self.inputs.stop_network();
        self.start_tcode_network(cx);
        cx.notify();
    }

    /// Starts the UDP and TCP listeners. Each starts on its own, so a port
    /// another program holds leaves the other protocol working.
    fn start_tcode_network(&mut self, cx: &mut Context<Self>) {
        if !self.source_is_visible(SourceKind::TcodeNetwork.into()) {
            return;
        }
        self.inputs.network_generation += 1;
        let generation = self.inputs.network_generation;
        let settings = self.inputs.settings.tcode_network.clone();
        let sink = self.motion_sink();
        let udp = self.runtime.spawn({
            let sink = sink.clone();
            async move { UdpInput::start(settings.udp_port, sink).await }
        });
        let pages = self.page_gate(cx);
        let tcp = self
            .runtime
            .spawn(async move { TcpInput::start(settings.tcp_port, sink, pages).await });
        cx.spawn(async move |this, cx| {
            let (udp, tcp) = (udp.await, tcp.await);
            let mut errors = Vec::new();
            let udp = match udp {
                Ok(Ok(udp)) => Some(udp),
                Ok(Err(error)) => {
                    errors.push(error.to_string());
                    None
                }
                Err(error) => {
                    log::warn!("The UDP TCode input did not start: {error}");
                    None
                }
            };
            let tcp = match tcp {
                Ok(Ok(tcp)) => Some(tcp),
                Ok(Err(error)) => {
                    errors.push(error.to_string());
                    None
                }
                Err(error) => {
                    log::warn!("The TCP TCode input did not start: {error}");
                    None
                }
            };
            let mut clients = tcp.as_ref().map(TcpInput::subscribe);
            let started = this.update(cx, |this, cx| {
                if this.inputs.network_generation != generation {
                    return false;
                }
                for error in errors {
                    this.errors
                        .report(tr().msg_input_network_error(error).into());
                }
                if let Some(udp) = &udp {
                    log::info!("UDP TCode input listens on port {}", udp.port());
                }
                if let Some(tcp) = &tcp {
                    log::info!("TCP TCode input listens on port {}", tcp.port());
                }
                this.inputs.udp = udp;
                this.inputs.tcp = tcp;
                cx.notify();
                true
            });
            let (Ok(true), Some(clients)) = (started, clients.as_mut()) else {
                return;
            };
            while clients.changed().await.is_ok() {
                let connected = *clients.borrow_and_update();
                let current = this.update(cx, |this, cx| {
                    if this.inputs.network_generation != generation {
                        return false;
                    }
                    this.inputs.tcp_clients = connected;
                    cx.notify();
                    true
                });
                if !matches!(current, Ok(true)) {
                    return;
                }
            }
        })
        .detach();
    }

    pub(super) fn tcode_network_controls(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let settings = &self.inputs.settings.tcode_network;
        let udp = self.network_port_field(
            "tcode-network-udp-port",
            settings.udp_port,
            window,
            cx,
            |settings| &mut settings.udp_port,
        );
        let tcp = self.network_port_field(
            "tcode-network-tcp-port",
            settings.tcp_port,
            window,
            cx,
            |settings| &mut settings.tcp_port,
        );
        let row = |label: String, input: Entity<gpui_component::input::InputState>| {
            div()
                .flex()
                .items_center()
                .gap(px(12.0))
                .child(label.clone())
                .child(
                    div()
                        .w(px(120.0))
                        .child(gpui_component::input::Input::new(&input).aria_label(label)),
                )
        };
        div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .when(!crate::app::ui::Interface::modern(cx), |panel| {
                panel.p(px(20.0))
            })
            .child(self.inputs.network_status())
            .child(row(tr().msg_input_network_udp_port(), udp))
            .child(row(tr().msg_input_network_tcp_port(), tcp))
            .child(self.web_page_lists(cx))
    }

    /// A port field that, on Enter or leaving it, restarts the listeners on
    /// a valid new port and otherwise restores the saved one.
    fn network_port_field(
        &self,
        key: &'static str,
        port: u16,
        window: &mut Window,
        cx: &mut Context<Self>,
        field: fn(&mut TcodeNetworkSettings) -> &mut u16,
    ) -> Entity<gpui_component::input::InputState> {
        use gpui_component::input::{InputEvent, InputState};
        let input = window.use_keyed_state(key, cx, |window, cx| {
            InputState::new(window, cx)
                .default_value(tr().msg_input_relay_port_value(port.to_string()))
        });
        let view = cx.entity().downgrade();
        let _subscription = window.use_keyed_state((key, input.entity_id()), cx, |window, cx| {
            cx.subscribe_in(&input, window, move |_, input, event, window, cx| {
                if !matches!(event, InputEvent::Blur | InputEvent::PressEnter { .. }) {
                    return;
                }
                let value = input.read(cx).value();
                let _ = view.update(cx, |this, cx| {
                    let saved = field(&mut this.inputs.settings.tcode_network);
                    if let Ok(port) = value.trim().parse::<u16>()
                        && port != 0
                        && port != *saved
                    {
                        *saved = port;
                        this.restart_tcode_network(cx);
                    }
                    let accepted = tr().msg_input_relay_port_value(
                        field(&mut this.inputs.settings.tcode_network).to_string(),
                    );
                    input.update(cx, |input, cx| input.set_value(accepted, window, cx));
                });
            })
        });
        input
    }
}

#[cfg(test)]
mod doctor_tests {
    use super::*;
    use crate::app::compatibility::State;

    #[test]
    fn disabled_inputs_are_idle_but_enabled_inputs_that_failed_to_start_need_attention() {
        let mut inputs = Inputs::new(InputSettings::default(), None);
        let checks = inputs.doctor_checks(false);
        assert!(checks.iter().all(|check| check.state == State::Idle));
        assert_eq!(inputs.doctor_checks(true)[1].state, State::Limited);
        inputs.settings.virtual_serial.enabled = true;
        inputs.settings.intiface_relay.enabled = true;
        let checks = inputs.doctor_checks(false);
        assert_eq!(checks[0].state, State::Limited);
        assert_eq!(checks[1].state, State::Limited);
        assert_eq!(checks[2].state, State::Idle);
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    #[test]
    fn removing_serial_source_invalidates_pending_creation() {
        let mut inputs = Inputs::new(InputSettings::default(), None);
        inputs.serial_pending = true;
        let generation = inputs.serial_generation;
        inputs.stop_serial();
        assert_ne!(inputs.serial_generation, generation);
        assert!(!inputs.serial_pending);
        assert!(inputs.serial.is_none());
    }

    #[test]
    fn connected_relay_clients_are_named() {
        let mut inputs = Inputs::new(InputSettings::default(), None);
        inputs.relay_clients = vec!["Example game".into()];
        let checks = inputs.doctor_checks(false);
        assert_eq!(checks[2].state, State::Ready);
        assert_eq!(checks[2].detail, "Example game");
    }
}
