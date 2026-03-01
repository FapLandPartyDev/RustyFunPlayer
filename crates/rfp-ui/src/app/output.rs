//! Compact output controls backed by connection-owned native I/O workers.

use crate::{
    app::theme::{Palette, colors},
    i18n::tr,
    serial_discovery,
};
use gpui::{App, Context, Entity, IntoElement, SharedString, Window, div, prelude::*, px};
use gpui_component::{
    Disableable, Sizable,
    button::Button,
    checkbox::Checkbox,
    input::{Input, InputEvent, InputState},
    popover::Popover,
    slider::{SliderEvent, SliderState, SliderValue},
};
use rfp_adapters::outputs::{
    serial,
    tcode_worker::{OutputWorker, OutputWorkerStatus, PolledOutputState},
};
use rfp_core::{axis::AxisId, tcode::TCode};
use std::{
    collections::BTreeMap,
    io,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};
use tokio::{
    runtime::{Handle, Runtime},
    sync::watch,
    task::AbortHandle,
};

use super::{
    Connection, DesktopPlayback, Player,
    settings::{OutputAxis, OutputId, OutputKind, SerialSettings, TCodeUpdateMode},
    shortcuts::ShortcutInput,
    widgets::{field_label, help_badge, range, timing, toolbar_button},
};

/// Implements the [`OutputDetail`] members every output stores the same way:
/// its `live` and `visible` fields and, with `tcode`, auto-connect and range
/// edits through its shared `state` and `ranges` sliders.
macro_rules! output_detail_fields {
    () => {
        fn live(&self) -> &crate::app::output::LiveOutput {
            &self.live
        }

        fn live_mut(&mut self) -> &mut crate::app::output::LiveOutput {
            &mut self.live
        }

        fn visible(&self) -> bool {
            self.visible
        }
    };
    (tcode) => {
        output_detail_fields!();

        fn halt_on_close(&self) {
            self.state.halt_on_close();
        }

        fn set_auto_connect(&mut self, enabled: Option<bool>) {
            self.state.set_auto_connect(enabled);
        }

        fn axis_limits(
            &self,
            axis: rfp_core::axis::AxisId,
        ) -> Option<crate::app::settings::OutputAxis> {
            self.ranges
                .iter()
                .any(|(target, _)| *target == axis)
                .then(|| self.state.axis_limits(axis))
        }

        fn set_range(
            &mut self,
            axis: rfp_core::axis::AxisId,
            adjustment: crate::app::output::range_shortcut::RangeAdjustment,
            window: &mut gpui::Window,
            cx: &mut gpui::Context<crate::app::Player>,
        ) {
            self.state
                .set_range(axis, adjustment, &self.ranges, window, cx);
        }
    };
}

mod buttplug;
mod connection;
mod device;
mod endpoint_shortcut;
mod feedback;
mod file;
mod handy;
mod integration_ranges;
mod network;
mod panel;
mod range_shortcut;
pub(in crate::app) use range_shortcut::RangeAdjustment;
mod serial_options;
mod serial_output;
mod state;
mod toolbar;
pub(super) use buttplug::{ButtplugOutput, ButtplugSettings};
pub(super) use connection::{OutputCommand, OutputConnectionAction};
pub(super) use file::RecordingOutput;
pub(super) use handy::{HandyOutput, HandySettings};
pub(super) use network::{NetworkOutput, Transport};
pub(super) use range_shortcut::{RangeField, RangeOperation, RangeShortcut, RangeShortcutValue};
use serial_options::SerialLineInputs;
pub(super) use serial_output::SerialOutput;
use state::{OutputState, TargetSettings};

impl OutputKind {
    /// Order of the add-output menus in every interface.
    pub(in crate::app) const MENU: [Self; 8] = [
        Self::Buttplug,
        Self::File,
        Self::Pipe,
        Self::Serial,
        Self::Tcp,
        Self::Handy,
        Self::Udp,
        Self::WebSocket,
    ];

    /// The stable English name that shortcut names and saved data use. Show
    /// [`Self::display_name`] instead.
    pub(in crate::app) fn label(self) -> &'static str {
        match self {
            Self::Serial => "Serial",
            Self::Udp => "UDP",
            Self::File => "File",
            Self::Tcp => "TCP",
            Self::WebSocket => "WebSocket",
            Self::Pipe => "Pipe",
            Self::Buttplug => "Buttplug.io",
            Self::Handy => "The Handy",
        }
    }

    /// The name shown in the interface, in the interface language.
    pub(in crate::app) fn display_name(self) -> String {
        match self {
            Self::Serial => tr().msg_output_kind_serial(),
            Self::File => tr().msg_output_kind_file(),
            Self::Pipe => tr().msg_output_kind_pipe(),
            Self::Udp | Self::Tcp | Self::WebSocket | Self::Buttplug | Self::Handy => {
                self.label().to_owned()
            }
        }
    }
}

/// Compact description shared by the interfaces and the tray.
#[derive(Clone, Debug)]
pub(in crate::app) struct OutputSummary {
    pub id: OutputId,
    pub label: &'static str,
    pub detail: Option<SharedString>,
    pub connection: Connection,
    pub rate: Option<i32>,
}

/// Behavior every output kind shares. Every output implements it, so
/// summaries, shortcuts and the interfaces reach any output through
/// [`Player::output_entry`] without matching on its kind.
pub(in crate::app) trait OutputDetail {
    /// Target description for compact presentations.
    fn detail(&self, cx: &App) -> Option<SharedString>;
    fn live(&self) -> &LiveOutput;
    fn live_mut(&mut self) -> &mut LiveOutput;
    fn visible(&self) -> bool;
    /// Shows or hides the output; hidden entries remain for reuse.
    fn set_visible(&mut self, visible: bool);
    /// Sets auto-connect, or toggles it for `None`.
    fn set_auto_connect(&mut self, enabled: Option<bool>);
    /// Stop the device as the output next closes. Outputs that always stop
    /// their device as they close ignore it.
    fn halt_on_close(&self) {}
    fn axis_limits(&self, axis: AxisId) -> Option<OutputAxis>;
    fn toggle_axis(&mut self, axis: AxisId) -> bool;
    fn set_range(
        &mut self,
        axis: AxisId,
        adjustment: range_shortcut::RangeAdjustment,
        window: &mut Window,
        cx: &mut Context<Player>,
    );
}

#[derive(Debug)]
pub(super) struct LiveOutput {
    instance: u64,
    worker: Option<OutputWorker>,
    connect_attempt: Option<AbortHandle>,
    shutdown: Option<watch::Receiver<Option<io::Result<()>>>>,
    removed: bool,
    automatic_open: bool,
    /// The running connect attempt was started by the output scan, not by
    /// the user. Cleared once the output connects.
    automatic_attempt: bool,
    connection: Connection,
    generation: u64,
    status: OutputWorkerStatus,
}

impl Default for LiveOutput {
    fn default() -> Self {
        static NEXT_INSTANCE: AtomicU64 = AtomicU64::new(0);
        Self {
            instance: NEXT_INSTANCE.fetch_add(1, Ordering::Relaxed),
            worker: None,
            connect_attempt: None,
            shutdown: None,
            removed: false,
            automatic_open: false,
            automatic_attempt: false,
            connection: Connection::Disconnected,
            generation: 0,
            status: OutputWorkerStatus::Disconnected,
        }
    }
}

impl LiveOutput {
    pub(super) fn request_stop(&self) {
        if let Some(attempt) = &self.connect_attempt {
            attempt.abort();
        }
        if let Some(worker) = &self.worker {
            worker.request_stop();
        }
    }

    pub(super) fn finish(self, runtime: &Runtime) -> io::Result<()> {
        if let Some(worker) = self.worker {
            if self.automatic_open {
                worker.shutdown_after_auto_connect()
            } else {
                worker.shutdown()
            }
        } else if let Some(shutdown) = self.shutdown {
            runtime.block_on(output_shutdown(shutdown))
        } else {
            Ok(())
        }
    }

    pub(super) fn accepts_gesture(&self, generation: u64) -> bool {
        // A valid packet can reach the UI before the separate status observer.
        self.worker.is_some() && generation == self.generation
    }

    fn begin_connect(&mut self, automatic: bool) -> u64 {
        self.generation = self.generation.wrapping_add(1);
        self.automatic_attempt = automatic;
        self.connection = Connection::Connecting;
        self.status = OutputWorkerStatus::Connecting;
        self.generation
    }

    fn connected(&mut self) {
        self.automatic_attempt = false;
        self.connection = Connection::Connected;
    }

    /// Whether the output is connected, or connecting or disconnecting
    /// for a reason other than an automatic attempt that has not connected
    /// yet. Such an attempt runs unattended, often every scan interval, so
    /// it does not count as activity the user could stop.
    fn engaged(&self) -> bool {
        match self.connection {
            Connection::Disconnected => false,
            Connection::Connected => true,
            Connection::Connecting | Connection::Disconnecting => !self.automatic_attempt,
        }
    }

    fn disconnected(&mut self) {
        self.automatic_open = false;
        self.automatic_attempt = false;
        self.connection = Connection::Disconnected;
        self.status = OutputWorkerStatus::Disconnected;
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    fn idle(&self) -> bool {
        self.connection == Connection::Disconnected
            && self.worker.is_none()
            && self.connect_attempt.is_none()
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    /// Takes over the state of the idle output this one replaces. A removed
    /// output's slot passes on only its generation, as when adding an output.
    fn carry_from(&mut self, previous: &mut Self) {
        if previous.removed {
            self.generation = previous.generation;
        } else {
            *self = std::mem::take(previous);
        }
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
/// Saved settings of one output that can be rebuilt from them.
pub(super) enum OutputSettings {
    Serial(SerialSettings),
    Network(super::settings::NetworkSettings),
    Recording(super::settings::RecordingSettings),
    Buttplug(ButtplugSettings),
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
impl OutputSettings {
    /// Every primary output and saved instance of these kinds, with its
    /// settings.
    pub(super) fn take_from(settings: &mut super::DesktopSettings) -> Vec<(OutputId, Self)> {
        fn instances<T>(
            kind: OutputKind,
            primary: T,
            instances: BTreeMap<usize, T>,
            wrap: fn(T) -> OutputSettings,
        ) -> impl Iterator<Item = (OutputId, OutputSettings)> {
            std::iter::once((0, primary))
                .chain(instances)
                .map(move |(index, settings)| (OutputId { kind, index }, wrap(settings)))
        }
        let networks = std::mem::take(&mut settings.network_instances);
        instances(
            OutputKind::Serial,
            std::mem::take(&mut settings.serial),
            std::mem::take(&mut settings.serial_instances),
            Self::Serial,
        )
        .chain(instances(
            OutputKind::Udp,
            std::mem::take(&mut settings.udp),
            networks.udp,
            Self::Network,
        ))
        .chain(instances(
            OutputKind::Tcp,
            std::mem::take(&mut settings.tcp),
            networks.tcp,
            Self::Network,
        ))
        .chain(instances(
            OutputKind::WebSocket,
            std::mem::take(&mut settings.websocket),
            networks.websocket,
            Self::Network,
        ))
        .chain(instances(
            OutputKind::Pipe,
            std::mem::take(&mut settings.pipe),
            networks.pipe,
            Self::Network,
        ))
        .chain(instances(
            OutputKind::File,
            std::mem::take(&mut settings.recording),
            std::mem::take(&mut settings.recording_instances),
            Self::Recording,
        ))
        .chain(instances(
            OutputKind::Buttplug,
            std::mem::take(&mut settings.buttplug),
            std::mem::take(&mut settings.buttplug_instances),
            Self::Buttplug,
        ))
        .collect()
    }

    pub(super) const fn visible(&self) -> bool {
        match self {
            Self::Serial(settings) => settings.visible,
            Self::Network(settings) => settings.visible,
            Self::Recording(settings) => settings.visible,
            Self::Buttplug(settings) => settings.visible,
        }
    }

    /// The settings as saved, for comparing them. Expansion is shared by
    /// every output, so it is left out.
    pub(super) fn to_value(&self) -> serde_json::Value {
        fn collapsed<T: serde::Serialize>(settings: &T) -> serde_json::Value {
            let mut value = serde_json::to_value(settings).unwrap_or_default();
            if let Some(fields) = value.as_object_mut() {
                fields.remove("expanded");
            }
            value
        }
        match self {
            Self::Serial(settings) => collapsed(settings),
            Self::Network(settings) => collapsed(settings),
            Self::Recording(settings) => collapsed(settings),
            Self::Buttplug(settings) => collapsed(settings),
        }
    }
}

async fn output_shutdown(mut shutdown: watch::Receiver<Option<io::Result<()>>>) -> io::Result<()> {
    let result = shutdown
        .wait_for(Option::is_some)
        .await
        .map_err(io::Error::other)?;
    match &*result {
        Some(Err(error)) => Err(io::Error::new(error.kind(), error.to_string())),
        _ => Ok(()),
    }
}

impl Player {
    pub(in crate::app) fn toggle_output_expansion(
        &mut self,
        _: &gpui::ClickEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.output_expanded = !self.output_expanded;
        cx.notify();
    }

    /// The output `id` names, whatever its kind.
    pub(in crate::app) fn output_entry(&self, id: OutputId) -> Option<&dyn OutputDetail> {
        Some(match id.kind {
            OutputKind::Serial => self.serial.get(&id.index)?,
            OutputKind::Udp | OutputKind::Tcp | OutputKind::WebSocket | OutputKind::Pipe => {
                self.networks.get(&id)?
            }
            OutputKind::File => self.recordings.get(&id.index)?,
            OutputKind::Buttplug => self.buttplugs.get(&id.index)?,
            OutputKind::Handy => self.handy_outputs.get(&id.index)?,
        })
    }

    pub(in crate::app) fn output_entry_mut(
        &mut self,
        id: OutputId,
    ) -> Option<&mut dyn OutputDetail> {
        Some(match id.kind {
            OutputKind::Serial => self.serial.get_mut(&id.index)?,
            OutputKind::Udp | OutputKind::Tcp | OutputKind::WebSocket | OutputKind::Pipe => {
                self.networks.get_mut(&id)?
            }
            OutputKind::File => self.recordings.get_mut(&id.index)?,
            OutputKind::Buttplug => self.buttplugs.get_mut(&id.index)?,
            OutputKind::Handy => self.handy_outputs.get_mut(&id.index)?,
        })
    }

    pub(in crate::app) fn output_visible(&self, id: OutputId) -> bool {
        self.output_entry(id).is_some_and(|output| output.visible())
    }

    pub(in crate::app) fn add_output(
        &mut self,
        kind: OutputKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match kind {
            OutputKind::Serial => {
                self.add_serial(window, cx);
            }
            OutputKind::File => self.add_recording(window, cx),
            OutputKind::Buttplug => {
                self.add_buttplug(window, cx);
            }
            OutputKind::Handy => self.add_handy(window, cx),
            kind => {
                if let Some(transport) = Transport::for_kind(kind) {
                    self.add_network(transport, window, cx);
                }
            }
        }
    }

    fn activate_added_output(&mut self, id: OutputId, cx: &mut Context<Self>) {
        self.output_tabs_scroll
            .scroll_to_item(self.output_order.len());
        self.output_order.push(id);
        self.register_output_connection(id, cx);
        self.selected_output = id;
    }

    pub(in crate::app) fn remove_output(&mut self, id: OutputId, cx: &mut Context<Self>) {
        let Some(position) = self
            .output_order
            .iter()
            .position(|candidate| *candidate == id)
        else {
            return;
        };
        let Some(output) = self.output_entry_mut(id) else {
            return;
        };
        output.set_visible(false);
        let live = output.live_mut();
        live.removed = true;
        if let Some(attempt) = live.connect_attempt.take() {
            attempt.abort();
            live.generation = live.generation.wrapping_add(1);
            live.disconnected();
        }
        self.begin_output_disconnect(id, cx);
        self.output_order.remove(position);
        self.shortcuts.update(cx, |shortcuts, cx| {
            shortcuts.remove_output_connections(id, cx);
        });
        if self.selected_output == id {
            // Stylet closes an active tab to its previous neighbor, or
            // selects the new first tab when closing the old first one.
            let next = position.saturating_sub(1);
            if let Some(&neighbor) = self.output_order.get(next) {
                self.selected_output = neighbor;
                self.output_tabs_scroll.scroll_to_item(next);
            } else {
                self.selected_output = OutputId::default();
            }
        }
        cx.notify();
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    /// Why output `id` cannot be rebuilt from new settings now, if it cannot.
    pub(super) fn output_settings_locked(&self, id: OutputId) -> Option<String> {
        let output = self.output_entry(id)?;
        (!output.live().idle())
            .then(|| format!("Disconnect output {} first", super::ofs::output_key(id)))
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    /// Rebuilds output `id` from saved settings and lists it, or removes it
    /// when the settings are hidden or `None`. A rebuilt output must be idle;
    /// see [`Self::output_settings_locked`].
    pub(super) fn configure_output(
        &mut self,
        id: OutputId,
        settings: Option<OutputSettings>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let listed = self.output_order.contains(&id);
        let Some(settings) = settings.filter(OutputSettings::visible) else {
            if listed {
                self.remove_output(id, cx);
            }
            return;
        };
        match settings {
            OutputSettings::Serial(settings) => {
                self.replace_serial(id.index, settings, window, cx);
            }
            OutputSettings::Network(settings) => {
                if let Some(transport) = Transport::for_kind(id.kind) {
                    self.replace_network((transport, id.index), settings, window, cx);
                }
            }
            OutputSettings::Recording(settings) => {
                self.replace_recording(id.index, settings, window, cx);
            }
            OutputSettings::Buttplug(settings) => {
                self.replace_buttplug(id.index, settings, window, cx);
            }
        }
        if !listed {
            self.activate_added_output(id, cx);
        }
        cx.notify();
    }

    /// Name, target and state of one output for compact presentations.
    pub(in crate::app) fn output_summary(&self, id: OutputId, cx: &App) -> OutputSummary {
        let output = self.output_entry(id);
        let detail = output.and_then(|output| output.detail(cx));
        let rate = output.and_then(|output| match output.live().status {
            OutputWorkerStatus::Connected { rate, .. } if rate > 0 => Some(rate),
            _ => None,
        });
        OutputSummary {
            id,
            label: id.kind.label(),
            detail,
            connection: self.output_connection(id),
            rate,
        }
    }

    /// Limits of one axis on one output.
    pub(in crate::app) fn output_axis_limits(
        &self,
        id: OutputId,
        axis: AxisId,
    ) -> Option<OutputAxis> {
        self.output_entry(id)?.axis_limits(axis)
    }

    /// Turns sending one axis to one output on or off.
    pub(in crate::app) fn toggle_output_axis(
        &mut self,
        id: OutputId,
        axis: AxisId,
        cx: &mut Context<Self>,
    ) {
        if let Some(output) = self.output_entry_mut(id)
            && output.axis_limits(axis).is_some()
            && output.toggle_axis(axis)
        {
            cx.notify();
        }
    }

    /// Requests a connection change through the same path as shortcuts.
    pub(in crate::app) fn command_output_connection(
        &mut self,
        id: OutputId,
        command: crate::app::ConnectionCommand,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(instance) = self.live_output_at(id).map(|live| live.instance) else {
            return;
        };
        let action = connection::OutputConnectionAction {
            id,
            instance,
            command: connection::OutputCommand::Connection(command),
        };
        if let Some(task) = action.execute(
            None,
            rfp_adapters::plugin_host::ShortcutGesture::Empty,
            self,
            window,
            cx,
        ) {
            cx.spawn(async move |this, cx| {
                if let Err(error) = task.await {
                    let _ = this.update(cx, |this, cx| {
                        this.errors.report(error.into());
                        cx.notify();
                    });
                }
            })
            .detach();
        }
    }

    pub(in crate::app) fn output_connection(&self, id: OutputId) -> Connection {
        self.output_entry(id)
            .map_or(Connection::Disconnected, |output| output.live().connection)
    }

    /// Whether `id` is engaged, see [`LiveOutput::engaged`].
    pub(in crate::app) fn output_engaged(&self, id: OutputId) -> bool {
        self.output_entry(id)
            .is_some_and(|output| output.live().engaged())
    }

    /// The worker's last failure while the output is not connected.
    pub(in crate::app) fn output_failure(&self, id: OutputId) -> Option<Arc<str>> {
        match &self.output_entry(id)?.live().status {
            OutputWorkerStatus::Failed(error) => Some(error.clone()),
            _ => None,
        }
    }

    /// Tells an output apart from a later one that reuses its id.
    pub(in crate::app) fn output_instance(&self, id: OutputId) -> Option<u64> {
        self.output_entry(id).map(|output| output.live().instance)
    }

    fn live_output_at(&mut self, id: OutputId) -> Option<&mut LiveOutput> {
        self.output_entry_mut(id).map(|output| output.live_mut())
    }

    /// Range sliders follow the device's axes, including hidden outputs kept
    /// for reuse.
    pub(super) fn sync_output_ranges(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let axes = self.playback.axis_ids();
        for (&index, output) in &mut self.serial {
            output.sync_ranges(index, &axes, window, cx);
        }
        for (&id, output) in &mut self.networks {
            output.sync_ranges(id, &axes, window, cx);
        }
        for output in self.recordings.values_mut() {
            output.sync_ranges(&axes, window, cx);
        }
        for (&index, output) in &mut self.buttplugs {
            output.sync_ranges(index, &axes, window, cx);
        }
        for (&index, output) in &mut self.handy_outputs {
            output.sync_ranges(index, &axes, window, cx);
        }
    }

    pub(super) fn begin_output_disconnect(
        &mut self,
        id: impl Into<OutputId>,
        cx: &mut Context<Self>,
    ) {
        let id = id.into();
        let kind = id.kind;
        if kind == OutputKind::Buttplug {
            self.disconnect_buttplug(id.index, cx);
            return;
        }
        if kind == OutputKind::Handy {
            self.disconnect_handy(id.index, cx);
            return;
        }
        let Some(live) = self.live_output_at(id) else {
            return;
        };
        let Some(worker) = live.worker.take() else {
            return;
        };
        live.connection = Connection::Disconnecting;
        let automatic_open = live.automatic_open;
        let retired_generation = live.generation;
        live.generation = live.generation.wrapping_add(1);
        let generation = live.generation;
        worker.request_stop();
        // The window may close before the join completes. Keep a receiver for
        // desktop shutdown until GPUI has consumed the same terminal result.
        let (send, completion) = watch::channel(None);
        live.shutdown = Some(completion.clone());
        if matches!(kind, OutputKind::Serial | OutputKind::Udp) {
            self.shortcuts.update(cx, |shortcuts, _| {
                shortcuts.transport_disconnected(id, retired_generation);
            });
        }
        self.runtime.spawn_blocking(move || {
            let result = if automatic_open {
                worker.shutdown_after_auto_connect()
            } else {
                worker.shutdown()
            };
            send.send_replace(Some(result));
        });
        cx.spawn(async move |this, cx| {
            let result = output_shutdown(completion).await;
            let _ = this.update(cx, |this, cx| {
                let Some(live) = this.live_output_at(id) else {
                    return;
                };
                if live.generation != generation {
                    return;
                }
                live.shutdown = None;
                live.disconnected();
                if let Err(error) = result {
                    this.errors.report(error.to_string().into());
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn output_axes(&self) -> Vec<(AxisId, f64)> {
        self.playback
            .axes()
            .iter()
            .map(|(id, axis)| (*id, axis.default_value))
            .collect()
    }

    fn motion_output_allowed(&mut self, automatic: bool, cx: &mut Context<Self>) -> bool {
        if !self.playback.device_recovery() {
            return true;
        }
        if !automatic {
            self.errors
                .report(super::device_catalog::device_recovery().into());
            cx.notify();
        }
        false
    }

    fn output_encoder(&self) -> io::Result<TCode> {
        TCode::new(self.playback.output_precision()).map_err(io::Error::other)
    }

    fn install_output(
        &mut self,
        id: impl Into<OutputId>,
        generation: u64,
        worker: io::Result<OutputWorker>,
        cx: &mut Context<Self>,
    ) {
        let id = id.into();
        let Some(live) = self.live_output_at(id) else {
            return;
        };
        let worker = match worker {
            Ok(worker) => worker,
            Err(error) => {
                let automatic_open = live.automatic_open;
                live.disconnected();
                if !automatic_open {
                    self.errors.report(error.to_string().into());
                }
                cx.notify();
                return;
            }
        };
        let mut status = worker.subscribe();
        live.worker = Some(worker);
        cx.spawn(async move |this, cx| {
            while status.changed().await.is_ok() {
                let update = status.borrow_and_update().clone();
                let terminal = matches!(
                    update,
                    OutputWorkerStatus::Failed(_) | OutputWorkerStatus::Disconnected
                );
                let updated = this.update(cx, |this, cx| {
                    let Some(live) = this.live_output_at(id) else {
                        return false;
                    };
                    if live.generation != generation {
                        return false;
                    }
                    let connection = match &update {
                        OutputWorkerStatus::Connecting => Connection::Connecting,
                        OutputWorkerStatus::Connected { .. } => {
                            live.automatic_open = false;
                            live.automatic_attempt = false;
                            Connection::Connected
                        }
                        OutputWorkerStatus::Disconnected | OutputWorkerStatus::Failed(_) => {
                            Connection::Disconnecting
                        }
                    };
                    // Workers pace statistics; skip repeated identical states.
                    let changed = live.connection != connection || live.status != update;
                    // A connected worker's updates only change statistics,
                    // which need no redraw where nothing shows them.
                    let statistics = live.connection == connection
                        && matches!(
                            (&live.status, &update),
                            (
                                OutputWorkerStatus::Connected { .. },
                                OutputWorkerStatus::Connected { .. }
                            )
                        );
                    live.connection = connection;
                    live.status = update;
                    if terminal {
                        this.begin_output_disconnect(id, cx);
                    }
                    let shown = !statistics || this.output_statistics_shown(cx);
                    if (changed && shown) || terminal {
                        cx.notify();
                    }
                    true
                });
                if terminal || !matches!(updated, Ok(true)) {
                    break;
                }
            }
        })
        .detach();
        cx.notify();
    }
}

fn additional_elapsed_input(
    cx: &gpui::App,
    input: &Entity<InputState>,
    offloaded: bool,
) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .gap(px(5.0))
        .child(field_label(tr().msg_output_additional_elapsed_label(), cx))
        .child(
            div().w(px(84.0)).child(
                Input::new(input)
                    .small()
                    .suffix("ms")
                    .disabled(offloaded)
                    .aria_label(tr().msg_output_additional_elapsed()),
            ),
        )
        .child(help_badge(
            cx,
            "additional-elapsed-help",
            tr().msg_output_additional_elapsed_help(),
        ))
}

fn subscribe_duration<S: TargetSettings>(
    input: &Entity<InputState>,
    window: &mut Window,
    cx: &mut Context<Player>,
    state: impl Fn(&Player) -> Option<&OutputState<S>> + 'static,
    field: fn(&mut S) -> &mut f64,
) -> gpui::Subscription {
    cx.subscribe_in(input, window, move |player, input, event, window, cx| {
        if !matches!(event, InputEvent::Blur | InputEvent::PressEnter { .. }) {
            return;
        }
        let Some(output) = state(player) else {
            return;
        };
        let mut settings = output.settings();
        let value = input.read(cx).value();
        match super::settings::parse_additional_duration(value.as_str()) {
            Ok(value) => {
                *field(&mut settings) = value;
                output.set_settings(settings);
            }
            Err(error) => {
                let previous = field(&mut settings).to_string();
                input.update(cx, |input, cx| input.set_value(previous, window, cx));
                player.errors.report(error.to_string().into());
            }
        }
        cx.notify();
    })
}

/// Every output restored from settings at startup, by kind.
pub(super) struct RestoredOutputs {
    pub serial: BTreeMap<usize, SerialOutput>,
    pub networks: BTreeMap<OutputId, NetworkOutput>,
    pub recordings: BTreeMap<usize, RecordingOutput>,
    pub buttplugs: BTreeMap<usize, ButtplugOutput>,
    pub handy: BTreeMap<usize, HandyOutput>,
}

impl RestoredOutputs {
    /// Takes each kind's primary settings and instances out of `settings`.
    pub(super) fn new(
        settings: &mut super::DesktopSettings,
        playback: &DesktopPlayback,
        runtime: &Handle,
        buttons: &ShortcutInput,
        profile: &std::path::Path,
        window: &mut Window,
        cx: &mut Context<Player>,
    ) -> Self {
        let serial = std::iter::once((0, std::mem::take(&mut settings.serial)))
            .chain(std::mem::take(&mut settings.serial_instances))
            .map(|(index, settings)| {
                let output = SerialOutput::new(
                    index,
                    settings,
                    playback,
                    runtime.clone(),
                    buttons.clone(),
                    window,
                    cx,
                );
                (index, output)
            })
            .collect();
        let instances = std::mem::take(&mut settings.network_instances);
        let networks = [
            (Transport::Udp, &mut settings.udp, instances.udp),
            (Transport::Tcp, &mut settings.tcp, instances.tcp),
            (
                Transport::WebSocket,
                &mut settings.websocket,
                instances.websocket,
            ),
            (Transport::Pipe, &mut settings.pipe, instances.pipe),
        ]
        .into_iter()
        .flat_map(|(transport, primary, extra)| {
            std::iter::once((0, std::mem::take(primary)))
                .chain(extra)
                .map(move |(index, settings)| ((transport, index), settings))
        })
        .map(|((transport, index), settings)| {
            let output = NetworkOutput::new(
                (transport, index),
                settings,
                playback,
                runtime.clone(),
                buttons.clone(),
                window,
                cx,
            );
            (
                OutputId {
                    kind: transport.kind(),
                    index,
                },
                output,
            )
        })
        .collect();
        let recordings = std::iter::once((0, std::mem::take(&mut settings.recording)))
            .chain(std::mem::take(&mut settings.recording_instances))
            .map(|(index, settings)| {
                let output = RecordingOutput::new(
                    index,
                    settings,
                    playback,
                    runtime.clone(),
                    buttons.clone(),
                    window,
                    cx,
                );
                (index, output)
            })
            .collect();
        let buttplugs = std::iter::once((0, std::mem::take(&mut settings.buttplug)))
            .chain(std::mem::take(&mut settings.buttplug_instances))
            .map(|(index, settings)| {
                let output = ButtplugOutput::new(index, settings, playback, window, cx);
                (index, output)
            })
            .collect();
        let handy = std::iter::once((0, std::mem::take(&mut settings.handy)))
            .chain(std::mem::take(&mut settings.handy_instances))
            .map(|(index, settings)| {
                let output = HandyOutput::new(index, settings, playback, profile, window, cx);
                (index, output)
            })
            .collect();
        Self {
            serial,
            networks,
            recordings,
            buttplugs,
            handy,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn automatic_attempt_is_not_engaged_until_it_connects() {
        let mut live = LiveOutput::default();
        assert!(!live.engaged());

        live.begin_connect(true);
        assert!(!live.engaged());
        live.connection = Connection::Disconnecting;
        assert!(!live.engaged());

        live.begin_connect(true);
        live.connected();
        assert!(live.engaged());
        // A connected output that reconnects or closes stays stoppable.
        live.connection = Connection::Disconnecting;
        assert!(live.engaged());

        live.disconnected();
        assert!(!live.engaged());
    }

    #[test]
    fn manual_attempt_is_engaged() {
        let mut live = LiveOutput::default();
        live.begin_connect(false);
        assert!(live.engaged());
        live.connection = Connection::Disconnecting;
        assert!(live.engaged());
    }
}
