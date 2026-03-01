//! Native Intiface output controls and persistent device mappings.

use std::{
    collections::{BTreeMap, BTreeSet},
    io,
    sync::Arc,
    time::Duration,
};

use gpui::{App, Context, Entity, EntityId, Subscription, Window, prelude::*};
use gpui_component::{
    Icon,
    input::InputState,
    slider::{SliderEvent, SliderState, SliderValue},
};
use rfp_adapters::outputs::{
    buttplug::{
        ActuatorType, DEFAULT_ENDPOINT, Destination, Device, Feedback, Mapping, MotionSettings,
        Session, UpdateMode,
    },
    tcp_output::TcpOutputConnector,
    websocket_output::endpoint_uri,
};
use rfp_core::{axis::AxisId, output::AxisOutputSettings};
use serde::{Deserialize, Serialize};
use tokio::{runtime::Handle, sync::watch};

use super::{
    Connection, DesktopPlayback, LiveOutput, Player, feedback::FeedbackPacer, output_shutdown,
    range_shortcut::RangeAdjustment,
};
use crate::app::{
    settings::{OutputAxis, OutputId, OutputKind},
    widgets::range::{self, move_range, range_values},
};

mod controls;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default)]
pub(in crate::app) struct ButtplugSettings {
    pub visible: bool,
    pub(in crate::app) expanded: bool,
    map_expanded: bool,
    auto_connect: bool,
    endpoint: String,
    interval_ms: u32,
    axes: BTreeMap<AxisId, OutputAxis>,
    mappings: Vec<Mapping>,
}

impl Default for ButtplugSettings {
    fn default() -> Self {
        Self {
            visible: false,
            expanded: false,
            map_expanded: false,
            auto_connect: false,
            endpoint: DEFAULT_ENDPOINT.into(),
            interval_ms: 50,
            axes: BTreeMap::new(),
            mappings: Vec::new(),
        }
    }
}

impl ButtplugSettings {
    pub(in crate::app) fn imported(
        endpoint: Option<String>,
        interval_ms: Option<u32>,
        axes: BTreeMap<AxisId, OutputAxis>,
        mappings: Vec<Mapping>,
    ) -> Self {
        let defaults = Self::default();
        Self {
            visible: true,
            endpoint: endpoint.unwrap_or(defaults.endpoint),
            interval_ms: interval_ms.unwrap_or(defaults.interval_ms),
            axes,
            mappings,
            ..defaults
        }
    }

    pub(in crate::app) fn validate(&self) -> io::Result<()> {
        endpoint_uri(&self.endpoint).map_err(io::Error::other)?;
        if !(16..=200).contains(&self.interval_ms) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Buttplug intervals must be 16–200 ms",
            ));
        }
        if self.axes.values().any(|axis| !axis.valid_bounds()) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Buttplug output ranges must span at least 1%",
            ));
        }
        let mut destinations = BTreeSet::new();
        if self.mappings.iter().any(|mapping| {
            mapping.device_name.is_empty() || !destinations.insert(&mapping.destination)
        }) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Buttplug device mappings overlap or lack a device name",
            ));
        }
        Ok(())
    }
}

#[derive(Debug)]
pub(in crate::app) struct ButtplugOutput {
    pub(in crate::app) live: LiveOutput,
    pub(in crate::app) visible: bool,
    connector: TcpOutputConnector,
    settings: ButtplugSettings,
    endpoint: Entity<InputState>,
    /// The server the output last connected to, which the field may no
    /// longer show.
    connected_endpoint: Option<String>,
    interval: Entity<SliderState>,
    ranges: range::Sliders,
    session: Option<Session>,
    feedback: Feedback,
    draft: Draft,
    _subscriptions: Vec<Subscription>,
    _range_subscriptions: Vec<Subscription>,
}

#[derive(Clone, Copy)]
struct EndpointOwner {
    index: usize,
    field: EntityId,
}

#[derive(Debug, Default)]
struct Draft {
    axis: Option<AxisId>,
    device: Option<Device>,
    actuator: Option<ActuatorType>,
    index: Option<u32>,
}

impl Draft {
    fn select_device(&mut self, device: Option<Device>) {
        self.device = device;
        self.set_actuator(None);
    }

    fn set_actuator(&mut self, kind: Option<ActuatorType>) {
        self.actuator = kind;
        self.index = None;
    }
}

impl ButtplugOutput {
    pub(super) fn set_endpoint(
        &mut self,
        uri: String,
        window: &mut Window,
        cx: &mut Context<Player>,
    ) {
        self.endpoint
            .update(cx, |input, cx| input.set_value(uri.clone(), window, cx));
        self.settings.endpoint = uri;
        cx.notify();
    }

    pub(in crate::app) fn new(
        index: usize,
        mut settings: ButtplugSettings,
        playback: &DesktopPlayback,
        window: &mut Window,
        cx: &mut Context<Player>,
    ) -> Self {
        let endpoint =
            cx.new(|cx| InputState::new(window, cx).default_value(settings.endpoint.clone()));
        let owner = EndpointOwner {
            index,
            field: endpoint.entity_id(),
        };
        let interval = cx.new(|_| {
            SliderState::new()
                .min(16.0)
                .max(200.0)
                .step(1.0)
                .default_value((216 - settings.interval_ms.clamp(16, 200)) as f32)
        });
        let subscriptions =
            vec![
                cx.subscribe(&interval, move |this, _, event: &SliderEvent, cx| {
                    if let SliderEvent::Change(SliderValue::Single(value)) = *event
                        && let Some(output) = this.buttplug_at_mut(owner)
                    {
                        output.settings.interval_ms = 216 - value as u32;
                        output.update_motion();
                        cx.notify();
                    }
                }),
            ];
        let (ranges, range_subscriptions) =
            Self::range_sliders(owner, &mut settings, &playback.axis_ids(), window, cx);
        Self {
            live: LiveOutput::default(),
            visible: settings.visible,
            connector: TcpOutputConnector::default(),
            settings,
            endpoint,
            connected_endpoint: None,
            interval,
            ranges,
            session: None,
            feedback: Feedback::default(),
            draft: Draft::default(),
            _subscriptions: subscriptions,
            _range_subscriptions: range_subscriptions,
        }
    }

    /// Range edits look up their axis in `settings`, so every slider gets an
    /// entry there.
    fn range_sliders(
        owner: EndpointOwner,
        settings: &mut ButtplugSettings,
        axes: &[AxisId],
        window: &mut Window,
        cx: &mut Context<Player>,
    ) -> (range::Sliders, Vec<Subscription>) {
        for &axis in axes {
            settings.axes.entry(axis).or_default();
        }
        range::sliders(
            axes,
            |axis| settings.axes[&axis],
            move |player, axis, (lower, upper), cx| {
                let output = player.buttplug_at_mut(owner)?;
                let range = output.settings.axes.entry(axis).or_default();
                *range = move_range(*range, lower, upper);
                let accepted = range_values(*range);
                output.update_motion();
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
        index: usize,
        axes: &[AxisId],
        window: &mut Window,
        cx: &mut Context<Player>,
    ) {
        if self.draft.axis.is_some_and(|axis| !axes.contains(&axis)) {
            self.draft.axis = None;
        }
        if range::follows(&self.ranges, axes) {
            return;
        }
        let owner = EndpointOwner {
            index,
            field: self.endpoint.entity_id(),
        };
        (self.ranges, self._range_subscriptions) =
            Self::range_sliders(owner, &mut self.settings, axes, window, cx);
    }

    pub(in crate::app) fn settings(&self, expanded: bool, cx: &App) -> ButtplugSettings {
        if self.live.removed {
            return ButtplugSettings::default();
        }
        let mut settings = self.settings.clone();
        let endpoint = self.endpoint.read(cx).value();
        if endpoint_uri(endpoint.trim()).is_ok() {
            settings.endpoint = endpoint.trim().to_owned();
        }
        settings.visible = self.visible;
        settings.expanded = expanded;
        settings
    }

    fn motion(&self) -> MotionSettings {
        MotionSettings {
            interval: Duration::from_millis(self.settings.interval_ms.into()),
            axes: self
                .settings
                .axes
                .iter()
                .map(|(&id, axis)| {
                    (
                        id,
                        AxisOutputSettings {
                            enabled: axis.enabled,
                            minimum: axis.minimum,
                            maximum: axis.maximum,
                        },
                    )
                })
                .collect(),
            mappings: self.settings.mappings.clone(),
        }
    }

    fn update_motion(&self) {
        if let Some(session) = &self.session {
            session.set_motion(self.motion());
        }
    }

    pub(super) fn can_auto_connect(&self) -> bool {
        self.visible
            && self.settings.auto_connect
            && self.live.connection == Connection::Disconnected
    }

    pub(in crate::app) fn stop(&mut self, runtime: &Handle) {
        if let Some(session) = self.session.take() {
            let (completed, receiver) = watch::channel(None);
            self.live.shutdown = Some(receiver);
            runtime.spawn(async move {
                completed.send_replace(Some(session.shutdown().await.map_err(io::Error::other)));
            });
        }
    }

    fn selected_mapping(&self) -> Option<Mapping> {
        let device = self
            .feedback
            .devices
            .iter()
            .find(|device| Some(*device) == self.draft.device.as_ref())?;
        let actuator = device.actuators.iter().find(|actuator| {
            Some(&actuator.kind) == self.draft.actuator.as_ref()
                && Some(actuator.index) == self.draft.index
        })?;
        let destination = Destination {
            device_index: device.index,
            actuator: actuator.clone(),
        };
        self.settings
            .mappings
            .iter()
            .all(|mapping| mapping.destination != destination)
            .then_some(Mapping {
                device_name: device.name.clone(),
                destination,
                axis: self.draft.axis?,
                mode: UpdateMode::Fixed,
            })
    }
}

impl Player {
    /// Lists a new Intiface output and returns its index.
    pub(super) fn add_buttplug(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<usize> {
        let index = (0..).find(|index| {
            self.buttplugs
                .get(index)
                .is_none_or(|output| !output.visible && !output.live.connection.busy())
        })?;
        if self
            .buttplugs
            .get(&index)
            .is_none_or(|output| output.live.removed)
        {
            let mut output = ButtplugOutput::new(
                index,
                ButtplugSettings::default(),
                &self.playback,
                window,
                cx,
            );
            if let Some(previous) = self.buttplugs.get_mut(&index) {
                output.live.generation = previous.live.generation;
                std::mem::swap(&mut output.connector, &mut previous.connector);
            }
            self.buttplugs.insert(index, output);
        }
        if let Some(output) = self.buttplugs.get_mut(&index) {
            output.visible = true;
        }
        self.activate_added_output(
            OutputId {
                kind: OutputKind::Buttplug,
                index,
            },
            cx,
        );
        cx.notify();
        Some(index)
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    /// Rebuilds the idle Intiface output `index` from `settings`.
    pub(super) fn replace_buttplug(
        &mut self,
        index: usize,
        settings: ButtplugSettings,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut output = ButtplugOutput::new(index, settings, &self.playback, window, cx);
        if let Some(previous) = self.buttplugs.get_mut(&index) {
            output.live.carry_from(&mut previous.live);
            std::mem::swap(&mut output.connector, &mut previous.connector);
        }
        self.buttplugs.insert(index, output);
    }

    /// The listed Intiface output set to the server at `endpoint`, a
    /// connected one first.
    fn buttplug_for(&self, endpoint: &str) -> Option<usize> {
        self.buttplugs
            .iter()
            .filter(|(_, output)| {
                let current = output
                    .connected_endpoint
                    .as_deref()
                    .unwrap_or(&output.settings.endpoint);
                output.visible && rfp_adapters::sources::funlink::same_endpoint(current, endpoint)
            })
            .min_by_key(|(index, output)| {
                (output.live.connection != Connection::Connected, **index)
            })
            .map(|(index, _)| *index)
    }

    /// The state of the Intiface output set to the server at `endpoint`.
    pub(in crate::app) fn buttplug_connection(&self, endpoint: &str) -> Option<Connection> {
        let index = self.buttplug_for(endpoint)?;
        Some(self.buttplugs.get(&index)?.live.connection)
    }

    /// Whether the Intiface output set to the server at `endpoint` connects
    /// it by itself.
    pub(in crate::app) fn buttplug_auto_connects(&self, endpoint: &str) -> bool {
        self.buttplug_for(endpoint).is_some_and(|index| {
            self.buttplugs
                .get(&index)
                .is_some_and(|output| output.settings.auto_connect)
                && !self.auto_connect_suspended(OutputId {
                    kind: OutputKind::Buttplug,
                    index,
                })
        })
    }

    /// Connects an Intiface output to the server at `endpoint`, adding one
    /// set to it when none is.
    pub(in crate::app) fn connect_buttplug_endpoint(
        &mut self,
        endpoint: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let index = match self.buttplug_for(endpoint) {
            Some(index) => index,
            None => {
                let Some(index) = self.add_buttplug(window, cx) else {
                    return;
                };
                if let Some(output) = self.buttplugs.get_mut(&index) {
                    output.set_endpoint(endpoint.to_owned(), window, cx);
                }
                index
            }
        };
        self.connect_buttplug(index, false, cx);
    }

    fn buttplug_at(&self, owner: EndpointOwner) -> Option<&ButtplugOutput> {
        self.buttplugs
            .get(&owner.index)
            .filter(|output| output.visible && output.endpoint.entity_id() == owner.field)
    }

    fn buttplug_at_mut(&mut self, owner: EndpointOwner) -> Option<&mut ButtplugOutput> {
        self.buttplugs
            .get_mut(&owner.index)
            .filter(|output| output.visible && output.endpoint.entity_id() == owner.field)
    }

    pub(super) fn connect_buttplug(
        &mut self,
        index: usize,
        automatic: bool,
        cx: &mut Context<Self>,
    ) {
        if !self.motion_output_allowed(automatic, cx) {
            return;
        }
        if !automatic {
            self.forget_stopped_output(OutputId {
                kind: OutputKind::Buttplug,
                index,
            });
        }
        let Some(output) = self.buttplugs.get_mut(&index) else {
            return;
        };
        if !output.visible || output.live.connection != Connection::Disconnected {
            return;
        }
        let endpoint = output.endpoint.read(cx).value().trim().to_owned();
        output.connected_endpoint = Some(endpoint.clone());
        let session = match Session::start(
            &self.runtime,
            endpoint,
            output.connector.clone(),
            automatic,
            self.playback.client(),
            output.motion(),
        ) {
            Ok(session) => session,
            Err(error) => {
                if !automatic {
                    self.errors.report(error.to_string().into());
                    cx.notify();
                }
                return;
            }
        };
        let generation = output.live.begin_connect(automatic);
        let mut feedback = session.feedback();
        output.session = Some(session);
        let executor = cx.background_executor().clone();
        cx.spawn(async move |view, cx| {
            let mut pacer = FeedbackPacer::new();
            let mut state = feedback.borrow_and_update().clone();
            pacer.presented(&state);
            loop {
                let terminal = state.error.is_some();
                let alive = view.update(cx, |this, cx| {
                    let shown = this.output_statistics_shown(cx);
                    let Some(output) = this.buttplugs.get_mut(&index) else {
                        return false;
                    };
                    if output.live.generation != generation {
                        return false;
                    }
                    // Statistics need no redraw where nothing shows them.
                    let statistics = output.live.connection == Connection::Connected
                        && output.feedback.connected == state.connected
                        && output.feedback.scanning == state.scanning
                        && Arc::ptr_eq(&output.feedback.devices, &state.devices)
                        && output.feedback.error == state.error;
                    if let Some(error) = &state.error {
                        if !automatic || output.live.connection == Connection::Connected {
                            this.errors.report(error.to_string().into());
                        }
                        output.session = None;
                        output.live.disconnected();
                    } else if state.connected {
                        output.live.connected();
                    }
                    if output
                        .draft
                        .device
                        .as_ref()
                        .is_some_and(|selected| !state.devices.contains(selected))
                    {
                        output.draft.select_device(None);
                    }
                    output.feedback = state;
                    if shown || !statistics {
                        cx.notify();
                    }
                    true
                });
                if terminal || !matches!(alive, Ok(true)) {
                    break;
                }
                let Some(next) = pacer
                    .next(
                        &mut feedback,
                        |presented, next| {
                            presented.connected == next.connected
                                && presented.scanning == next.scanning
                                && Arc::ptr_eq(&presented.devices, &next.devices)
                                && presented.error == next.error
                        },
                        &executor,
                    )
                    .await
                else {
                    break;
                };
                state = next;
            }
        })
        .detach();
        cx.notify();
    }

    pub(super) fn disconnect_buttplug(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(output) = self.buttplugs.get_mut(&index) else {
            return;
        };
        if output.session.is_none() {
            return;
        }
        output.live.generation = output.live.generation.wrapping_add(1);
        output.live.connection = Connection::Disconnecting;
        let generation = output.live.generation;
        output.stop(&self.runtime);
        let Some(completion) = output.live.shutdown.clone() else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let result = output_shutdown(completion).await;
            let _ = this.update(cx, |this, cx| {
                let Some(output) = this.buttplugs.get_mut(&index) else {
                    return;
                };
                if output.live.generation != generation {
                    return;
                }
                output.live.shutdown = None;
                output.live.disconnected();
                output.feedback = Feedback::default();
                output.draft.select_device(None);
                if let Err(error) = result {
                    this.errors.report(error.to_string().into());
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}

fn update_label(mode: UpdateMode) -> String {
    match mode {
        UpdateMode::Fixed => crate::i18n::tr().msg_output_buttplug_fixed_update_mode(),
        UpdateMode::Polled => crate::i18n::tr().msg_output_buttplug_polled_update_mode(),
    }
}

fn glyph(name: &'static str) -> Icon {
    Icon::default().path(format!("rfp/{name}.svg"))
}

impl super::OutputDetail for ButtplugOutput {
    output_detail_fields!();

    fn set_visible(&mut self, visible: bool) {
        self.visible = visible;
    }

    fn set_auto_connect(&mut self, enabled: Option<bool>) {
        self.settings.auto_connect = enabled.unwrap_or(!self.settings.auto_connect);
    }

    fn set_range(
        &mut self,
        axis: AxisId,
        adjustment: RangeAdjustment,
        window: &mut Window,
        cx: &mut Context<Player>,
    ) {
        let Some((_, slider)) = self.ranges.iter().find(|(target, _)| *target == axis) else {
            return;
        };
        let Some(range) = self.settings.axes.get_mut(&axis) else {
            return;
        };
        let Some(accepted) = adjustment.apply(*range) else {
            return;
        };
        *range = accepted;
        slider.update(cx, |slider, cx| {
            slider.set_value(range_values(accepted), window, cx)
        });
        self.update_motion();
    }

    fn detail(&self, cx: &gpui::App) -> Option<gpui::SharedString> {
        let endpoint = self.endpoint.read(cx).value();
        (!endpoint.is_empty()).then(|| endpoint.clone())
    }
    fn axis_limits(&self, axis: AxisId) -> Option<crate::app::settings::OutputAxis> {
        self.ranges
            .iter()
            .any(|(target, _)| *target == axis)
            .then(|| self.settings.axes.get(&axis).copied().unwrap_or_default())
    }

    fn toggle_axis(&mut self, axis: AxisId) -> bool {
        let range = self.settings.axes.entry(axis).or_default();
        range.enabled = !range.enabled;
        self.update_motion();
        true
    }
}
