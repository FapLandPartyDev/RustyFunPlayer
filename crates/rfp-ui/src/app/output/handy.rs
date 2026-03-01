use std::{collections::BTreeMap, fmt, io, path::Path, time::Duration};

use gpui::{App, Context, Entity, EntityId, Subscription, Task, Window, prelude::*};
use gpui_component::{
    input::{InputEvent, InputState},
    slider::{SliderEvent, SliderState, SliderValue},
};
use rfp_adapters::{
    outputs::handy::{Api, Feedback, Mode, MotionSettings, Session},
    storage::credentials::CredentialSlot,
};
use rfp_core::{axis::AxisId, output::AxisOutputSettings};
use serde::{Deserialize, Serialize};
use tokio::{runtime::Handle, sync::watch};

use super::{
    Connection, DesktopPlayback, LiveOutput, OutputAxis, OutputId, OutputKind, Player,
    feedback::FeedbackPacer, output_shutdown, range_shortcut::RangeAdjustment,
};
use crate::app::{
    HandyPasswordUpdate,
    credentials::{CREDENTIAL_TIMEOUT, Detached, Interrupted, PasswordUpdate, credential_slot},
    shortcuts::{HandyKeyRef, ShortcutKeyRef},
    task_result,
    widgets::range::{self, move_range, range_values},
};
use crate::i18n::tr;

mod controls;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct HandySettings {
    pub visible: bool,
    pub expanded: bool,
    pub auto_connect: bool,
    pub axis: Option<AxisId>,
    pub mode: Mode,
    #[serde(
        rename = "range",
        deserialize_with = "deserialize_legacy_range",
        skip_serializing_if = "Option::is_none"
    )]
    legacy_range: Option<OutputAxis>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    axes: BTreeMap<AxisId, HandyAxisRange>,
    pub saved_key: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key_revision: Option<HandyKeyRef>,
    interval_ms: u32,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(untagged, deny_unknown_fields)]
enum HandyAxisRange {
    EnabledOnly { enabled: bool },
    Bounds(OutputAxis),
}

impl HandyAxisRange {
    fn resolve(self, fallback: OutputAxis) -> OutputAxis {
        match self {
            Self::EnabledOnly { enabled } => OutputAxis {
                enabled,
                ..fallback
            },
            Self::Bounds(bounds) => bounds,
        }
    }
}

fn deserialize_legacy_range<'de, D: serde::Deserializer<'de>>(
    input: D,
) -> Result<Option<OutputAxis>, D::Error> {
    OutputAxis::deserialize(input).map(Some)
}

impl Default for HandySettings {
    fn default() -> Self {
        Self {
            visible: false,
            expanded: false,
            auto_connect: false,
            axis: None,
            mode: Mode::default(),
            legacy_range: None,
            axes: BTreeMap::new(),
            saved_key: false,
            key_revision: None,
            interval_ms: 20,
        }
    }
}

impl HandySettings {
    pub(in crate::app) fn imported_hdsp(
        axis: Option<AxisId>,
        axes: BTreeMap<AxisId, OutputAxis>,
    ) -> Self {
        Self {
            visible: true,
            axis,
            mode: Mode::Hdsp,
            axes: axes
                .into_iter()
                .map(|(axis, range)| (axis, HandyAxisRange::Bounds(range)))
                .collect(),
            ..Self::default()
        }
    }

    pub(in crate::app) fn validate(&self) -> io::Result<()> {
        if self
            .legacy_range
            .as_ref()
            .is_none_or(OutputAxis::valid_bounds)
            && self
                .axes
                .values()
                .all(|range| range.resolve(OutputAxis::default()).valid_bounds())
            && (16..=200).contains(&self.interval_ms)
        {
            Ok(())
        } else {
            Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Invalid Handy output range",
            ))
        }
    }

    fn range(&self, axis: AxisId) -> OutputAxis {
        let default = OutputAxis::default();
        self.axes
            .get(&axis)
            .map_or(default, |range| range.resolve(default))
    }

    fn set_range(&mut self, axis: AxisId, range: OutputAxis) {
        self.axes.insert(axis, HandyAxisRange::Bounds(range));
    }

    fn change_bounds(&mut self, axis: AxisId, range: OutputAxis) -> bool {
        let current = self.range(axis);
        if range.minimum.to_bits() == current.minimum.to_bits()
            && range.maximum.to_bits() == current.maximum.to_bits()
        {
            return false;
        }
        self.set_range(axis, range);
        true
    }

    fn toggle_axis(&mut self, axis: AxisId) {
        let range = self
            .axes
            .entry(axis)
            .or_insert(HandyAxisRange::EnabledOnly { enabled: true });
        match range {
            HandyAxisRange::EnabledOnly { enabled }
            | HandyAxisRange::Bounds(OutputAxis { enabled, .. }) => {
                *enabled = !*enabled;
            }
        }
    }

    fn apply_legacy_range(&mut self) -> Option<(AxisId, OutputAxis)> {
        let axis = self.axis?;
        let legacy = self.legacy_range.take()?;
        let range = self
            .axes
            .get(&axis)
            .map_or(legacy, |range| range.resolve(legacy));
        self.set_range(axis, range);
        Some((axis, range))
    }
}

#[derive(Deserialize, Serialize)]
struct Credentials {
    application: String,
    connection: String,
}

impl Credentials {
    // Revisioned vault entries store a length-prefixed pair. Keep the
    // existing encoding for the original indexed slots.
    const PREFIX: &str = "handy:v1\n";

    fn from_vault(value: &str) -> Option<Self> {
        if let Some(value) = value.strip_prefix(Self::PREFIX) {
            let (length, pair) = value.split_once('\n')?;
            let (application, connection) = pair.split_at_checked(length.parse().ok()?)?;
            Some(Self {
                application: application.into(),
                connection: connection.into(),
            })
        } else {
            serde_json::from_str(value).ok()
        }
    }

    fn into_vault(self, revisioned: bool) -> String {
        if revisioned {
            format!(
                "{}{}\n{}{}",
                Self::PREFIX,
                self.application.len(),
                self.application,
                self.connection
            )
        } else {
            serde_json::to_string(&self).unwrap_or_default()
        }
    }
}

fn revised_slot(profile: &Path, index: usize, revision: HandyKeyRef) -> CredentialSlot {
    credential_slot(
        "handy-card",
        profile,
        &format!("device-{index}:{}", revision.identity()),
    )
}

pub struct HandyOutput {
    pub(in crate::app) live: LiveOutput,
    pub(in crate::app) visible: bool,
    settings: HandySettings,
    slot: CredentialSlot,
    application: Entity<InputState>,
    /// The application ID field stays folded away while the built-in ID is in
    /// use, so a connection key is not pasted into it by mistake.
    show_application: bool,
    connection: Entity<InputState>,
    ranges: range::Sliders,
    interval: Entity<SliderState>,
    secret_dirty: bool,
    next_key_revision: Option<(HandyKeyRef, u64)>,
    secret_revision: u64,
    restoring_secret: bool,
    session: Option<Session>,
    feedback: Feedback,
    _subscriptions: Vec<Subscription>,
    _range_subscriptions: Vec<Subscription>,
}

#[derive(Clone, Copy)]
struct CredentialOwner {
    index: usize,
    field: EntityId,
}

impl fmt::Debug for HandyOutput {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("HandyOutput")
            .field("settings", &self.settings)
            .field("connection", &self.live.connection)
            .finish_non_exhaustive()
    }
}

impl HandyOutput {
    pub(in crate::app) fn new(
        index: usize,
        mut settings: HandySettings,
        playback: &DesktopPlayback,
        profile: &Path,
        window: &mut Window,
        cx: &mut Context<Player>,
    ) -> Self {
        settings.axis = settings
            .axis
            .filter(|id| playback.axes().iter().any(|(axis, _)| id == axis));
        settings.apply_legacy_range();
        let application = cx.new(|cx| {
            InputState::new(window, cx).masked(true).placeholder(
                if Api::has_builtin_application() {
                    tr().msg_output_handy_builtin_application_id()
                } else {
                    tr().msg_output_handy_application_id()
                },
            )
        });
        let connection = cx.new(|cx| {
            InputState::new(window, cx)
                .masked(true)
                .placeholder(tr().msg_output_handy_connection_key())
        });
        let owner = CredentialOwner {
            index,
            field: connection.entity_id(),
        };
        let slot = if let Some(revision) = settings.key_revision {
            revised_slot(profile, index, revision)
        } else if index == 0 {
            credential_slot("handy", profile, "device")
        } else {
            credential_slot("handy", profile, &format!("device-{index}"))
        };
        let interval = cx.new(|_| {
            SliderState::new()
                .min(16.0)
                .max(200.0)
                .step(1.0)
                .default_value(settings.interval_ms as f32)
        });
        let mut subscriptions: Vec<_> = [&application, &connection]
            .into_iter()
            .map(|input| {
                cx.subscribe_in(
                    input,
                    window,
                    move |player, _, event: &InputEvent, _, cx| {
                        if matches!(event, InputEvent::Change)
                            && let Some(output) = player.handy_at_mut(owner)
                        {
                            output.secret_dirty = true;
                            output.secret_revision = output.secret_revision.wrapping_add(1);
                            cx.notify();
                        }
                    },
                )
            })
            .collect();
        subscriptions.push(cx.subscribe_in(
            &interval,
            window,
            move |player, _, event: &SliderEvent, _, cx| {
                if let SliderEvent::Change(SliderValue::Single(value)) = *event
                    && let Some(output) = player.handy_at_mut(owner)
                {
                    output.settings.interval_ms = value as u32;
                    output.update_motion();
                    cx.notify();
                }
            },
        ));
        let (ranges, range_subscriptions) =
            Self::range_sliders(owner, &settings, &playback.axis_ids(), window, cx);
        Self {
            live: LiveOutput::default(),
            visible: settings.visible,
            settings,
            slot,
            application,
            show_application: !Api::has_builtin_application(),
            connection,
            ranges,
            interval,
            secret_dirty: false,
            next_key_revision: None,
            secret_revision: 0,
            restoring_secret: false,
            session: None,
            feedback: Feedback::default(),
            _subscriptions: subscriptions,
            _range_subscriptions: range_subscriptions,
        }
    }

    fn range_sliders(
        owner: CredentialOwner,
        settings: &HandySettings,
        axes: &[AxisId],
        window: &mut Window,
        cx: &mut Context<Player>,
    ) -> (range::Sliders, Vec<Subscription>) {
        range::sliders(
            axes,
            |axis| settings.range(axis),
            move |player, axis, (lower, upper), cx| {
                let output = player.handy_at_mut(owner)?;
                let range = move_range(output.settings.range(axis), lower, upper);
                if output.settings.change_bounds(axis, range) {
                    output.update_axis_motion(axis);
                    cx.notify();
                }
                Some(range_values(range))
            },
            window,
            cx,
        )
    }

    /// Rebuilds the range sliders after a live device change and drops a
    /// selected axis the device no longer has.
    pub(in crate::app) fn sync_ranges(
        &mut self,
        index: usize,
        axes: &[AxisId],
        window: &mut Window,
        cx: &mut Context<Player>,
    ) {
        if self.settings.axis.is_some_and(|axis| !axes.contains(&axis)) {
            self.settings.axis = None;
        }
        if range::follows(&self.ranges, axes) {
            return;
        }
        let owner = CredentialOwner {
            index,
            field: self.connection.entity_id(),
        };
        (self.ranges, self._range_subscriptions) =
            Self::range_sliders(owner, &self.settings, axes, window, cx);
    }

    pub(in crate::app) fn settings(&self, expanded: bool) -> HandySettings {
        if self.live.removed {
            return HandySettings::default();
        }
        let mut settings = self.settings.clone();
        settings.visible = self.visible;
        settings.expanded = expanded;
        settings
    }

    /// A blank application ID selects the built-in one when the build has it.
    fn credentials(&self, cx: &App) -> Option<Credentials> {
        let application = self.application.read(cx).value();
        let connection = self.connection.read(cx).value();
        if (application.trim().is_empty() && !Api::has_builtin_application())
            || connection.trim().is_empty()
        {
            return None;
        }
        Some(Credentials {
            application: application.trim().into(),
            connection: connection.trim().into(),
        })
    }

    pub(in crate::app) fn secret(
        &self,
        profile: &Path,
        index: usize,
        cx: &App,
    ) -> Option<HandyPasswordUpdate> {
        if !self.secret_dirty && !self.live.removed {
            return None;
        }
        let credentials = (!self.live.removed).then(|| self.credentials(cx)).flatten();
        if !self.live.removed
            && let Some((revision, applied_at)) = self.next_key_revision
            && (credentials.is_some() || applied_at == self.secret_revision)
        {
            return credentials.map(|credentials| {
                (
                    PasswordUpdate::new(
                        revised_slot(profile, index, revision),
                        credentials.into_vault(true),
                    ),
                    Some(revision),
                )
            });
        }
        let value = credentials
            .map(|credentials| credentials.into_vault(self.settings.key_revision.is_some()))
            .unwrap_or_default();
        Some((
            PasswordUpdate::new(self.slot.clone(), value),
            self.settings.key_revision,
        ))
    }

    fn select_axis(&mut self, axis: Option<AxisId>, window: &mut Window, cx: &mut Context<Player>) {
        self.settings.axis = axis;
        if let Some((axis, range)) = self.settings.apply_legacy_range()
            && let Some((_, slider)) = self.ranges.iter().find(|(target, _)| *target == axis)
        {
            slider.update(cx, |slider, cx| {
                slider.set_value(range_values(range), window, cx)
            });
        }
    }

    fn motion(&self) -> Option<MotionSettings> {
        let axis = self.settings.axis?;
        let range = self.settings.range(axis);
        Some(MotionSettings {
            axis,
            interval: Duration::from_millis(self.settings.interval_ms.into()),
            range: AxisOutputSettings {
                minimum: range.minimum,
                maximum: range.maximum,
                enabled: range.enabled,
            },
        })
    }

    fn update_axis_motion(&self, axis: AxisId) {
        if self.settings.axis == Some(axis) {
            self.update_motion();
        }
    }

    fn update_motion(&self) {
        if let (Some(session), Some(motion)) = (&self.session, self.motion()) {
            // The shared range editor validates the same bounds as the adapter.
            let _ = session.configure(motion);
        }
    }

    pub(super) fn can_auto_connect(&self, cx: &App) -> bool {
        self.visible && self.settings.auto_connect && self.ready(cx)
    }

    fn ready(&self, cx: &App) -> bool {
        self.live.connection == Connection::Disconnected
            && self.settings.axis.is_some()
            && self.credentials(cx).is_some()
    }

    pub(in crate::app) fn stop(&mut self, runtime: &Handle) {
        if let Some(session) = self.session.take() {
            session.stop();
            let (completed, receiver) = watch::channel(None);
            self.live.shutdown = Some(receiver);
            runtime.spawn(async move {
                completed.send_replace(Some(session.shutdown().await.map_err(io::Error::other)));
            });
        }
    }
}

impl Player {
    pub(super) fn set_handy_source_axis(
        &mut self,
        index: usize,
        axis: Option<AxisId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if axis.is_some_and(|axis| !self.playback.axes().iter().any(|(id, _)| *id == axis)) {
            return;
        }
        let Some(output) = self.handy_outputs.get_mut(&index) else {
            return;
        };
        if output.settings.axis == axis {
            return;
        }
        output.select_axis(axis, window, cx);
        if axis.is_some() {
            output.update_motion();
        } else {
            self.disconnect_handy(index, cx);
        }
        cx.notify();
    }

    pub(super) fn add_handy(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(index) = (0..).find(|index| {
            self.handy_outputs
                .get(index)
                .is_none_or(|output| !output.visible && !output.live.connection.busy())
        }) else {
            return;
        };
        let output = self.handy_outputs.get(&index);
        if output.is_none_or(|output| output.live.removed) {
            let mut fresh = HandyOutput::new(
                index,
                HandySettings::default(),
                &self.playback,
                &self.handy_profile,
                window,
                cx,
            );
            if let Some(previous) = output {
                fresh.live.generation = previous.live.generation;
                // This slot belonged to the retired instance. Clear it on save
                // unless the replacement has collected new credentials.
                fresh.secret_dirty = true;
            }
            self.handy_outputs.insert(index, fresh);
        }
        if let Some(output) = self.handy_outputs.get_mut(&index) {
            output.visible = true;
        }
        self.activate_added_output(
            OutputId {
                kind: OutputKind::Handy,
                index,
            },
            cx,
        );
        cx.notify();
    }

    fn handy_at(&self, owner: CredentialOwner) -> Option<&HandyOutput> {
        self.handy_outputs
            .get(&owner.index)
            .filter(|output| output.visible && output.connection.entity_id() == owner.field)
    }

    fn handy_at_mut(&mut self, owner: CredentialOwner) -> Option<&mut HandyOutput> {
        self.handy_outputs
            .get_mut(&owner.index)
            .filter(|output| output.visible && output.connection.entity_id() == owner.field)
    }

    pub(in crate::app) fn restore_handy_keys(&mut self, window: &Window, cx: &mut Context<Self>) {
        let keys = self
            .handy_outputs
            .iter()
            .filter(|(_, output)| output.settings.saved_key)
            .map(|(&index, output)| {
                (
                    CredentialOwner {
                        index,
                        field: output.connection.entity_id(),
                    },
                    output.slot.clone(),
                )
            })
            .collect::<Vec<_>>();
        for (owner, slot) in keys {
            self.restore_handy_key(owner, slot, window, cx);
        }
    }

    fn restore_handy_key(
        &mut self,
        owner: CredentialOwner,
        slot: CredentialSlot,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let Some(output) = self.handy_outputs.get_mut(&owner.index) else {
            return;
        };
        output.restoring_secret = true;
        let Ok(result) = Detached::spawn("handy-key-load", move || {
            slot.load()
                .map_err(|_| tr().msg_output_handy_credentials_unreadable())
                .and_then(|key| {
                    key.map(|key| {
                        Credentials::from_vault(&key)
                            .ok_or_else(|| tr().msg_output_handy_credentials_invalid())
                    })
                    .transpose()
                })
        }) else {
            output.restoring_secret = false;
            self.errors
                .report(tr().msg_output_handy_credential_reader_failed().into());
            return;
        };
        let read = self.runtime.spawn(async move {
            result
                .within(CREDENTIAL_TIMEOUT)
                .await
                .map_err(|error| match error {
                    Interrupted::TimedOut => tr().msg_output_handy_credential_store_timed_out(),
                    Interrupted::Stopped => tr().msg_output_handy_credential_reader_stopped(),
                })?
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = read
                .await
                .unwrap_or_else(|_| Err(tr().msg_output_handy_credential_reader_stopped()));
            let _ = Self::update_desktop(&this, cx, |this, window, cx| {
                let Some(output) = this.handy_outputs.get_mut(&owner.index).filter(|output| {
                    !output.live.removed && output.connection.entity_id() == owner.field
                }) else {
                    return;
                };
                output.restoring_secret = false;
                if output.secret_dirty {
                    return;
                }
                match result {
                    Ok(Some(key)) => {
                        output.show_application |= !key.application.trim().is_empty();
                        output
                            .application
                            .update(cx, |input, cx| input.set_value(key.application, window, cx));
                        output
                            .connection
                            .update(cx, |input, cx| input.set_value(key.connection, window, cx));
                    }
                    Ok(None) => output.settings.saved_key = false,
                    Err(error) => this.errors.report(error.into()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn apply_handy_shortcut_key(
        &mut self,
        index: usize,
        name: &str,
        reference: HandyKeyRef,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<Result<(), String>> {
        let Some(output) = self
            .handy_outputs
            .get(&index)
            .filter(|output| output.visible)
        else {
            return Task::ready(Ok(()));
        };
        if output.restoring_secret {
            return Task::ready(Err("Handy credentials are still loading".into()));
        }
        let owner = CredentialOwner {
            index,
            field: output.connection.entity_id(),
        };
        let instance = output.live.instance;
        let revision = output.secret_revision;
        let reference = ShortcutKeyRef::Handy(reference);
        let shortcuts = self.shortcuts.read(cx);
        if let Some(key) = shortcuts.staged_shortcut_key(name, reference) {
            return Task::ready(
                self.set_handy_shortcut_key(owner, key, window, cx)
                    .map_err(str::to_owned),
            );
        }
        let read = shortcuts
            .begin_shortcut_key_read(reference)
            .and_then(|permit| {
                reference.start_read(&self.handy_profile, name, permit, &self.runtime)
            });
        let read = match read {
            Ok(read) => read,
            Err(error) => return Task::ready(Err(error)),
        };
        cx.spawn_in(window, async move |this, cx| {
            let key = task_result(read.await)?;
            Self::update_desktop(&this, cx, |this, window, cx| {
                let Some(output) = this
                    .handy_at(owner)
                    .filter(|output| output.live.instance == instance)
                else {
                    return Err("The Handy target was removed");
                };
                if output.secret_revision != revision {
                    return Err("Handy credentials changed during the shortcut");
                }
                this.set_handy_shortcut_key(owner, key, window, cx)
            })
            .ok_or("The Handy shortcut window closed")??;
            Ok(())
        })
    }

    fn set_handy_shortcut_key(
        &mut self,
        owner: CredentialOwner,
        key: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), &'static str> {
        if let Some(output) = self.handy_at_mut(owner) {
            if output.connection.read(cx).value().as_str() == key {
                return Ok(());
            }
            let revision = HandyKeyRef::new()?;
            output
                .connection
                .update(cx, |input, cx| input.set_value(key, window, cx));
            output.secret_dirty = true;
            output.secret_revision = output.secret_revision.wrapping_add(1);
            output.next_key_revision = Some((revision, output.secret_revision));
            // The running session already owns its HTTP headers.
            cx.notify();
        }
        Ok(())
    }

    pub(super) fn connect_handy(&mut self, index: usize, automatic: bool, cx: &mut Context<Self>) {
        if !self.motion_output_allowed(automatic, cx) {
            return;
        }
        if !automatic {
            self.forget_stopped_output(OutputId {
                kind: OutputKind::Handy,
                index,
            });
        }
        let Some(output) = self.handy_outputs.get_mut(&index) else {
            return;
        };
        if !output.visible || !output.ready(cx) {
            return;
        }
        let (Some(key), Some(motion)) = (output.credentials(cx), output.motion()) else {
            return;
        };
        let session = Api::new(&key.application, &key.connection).and_then(|api| {
            Session::start(
                &self.runtime,
                api,
                self.playback.client(),
                motion,
                output.settings.mode,
                self.scene_catalog.subscribe(),
            )
        });
        let session = match session {
            Ok(session) => session,
            Err(error) => {
                if !automatic {
                    self.errors.report(error.to_string().into());
                    cx.notify();
                }
                return;
            }
        };
        let generation = output.live.begin_connect();
        let mut feedback = session.subscribe();
        output.session = Some(session);
        let executor = cx.background_executor().clone();
        cx.spawn(async move |view, cx| {
            let mut pacer = FeedbackPacer::new();
            while let Some(state) = pacer
                .next(
                    &mut feedback,
                    |presented, next| {
                        presented.connected == next.connected && presented.error == next.error
                    },
                    &executor,
                )
                .await
            {
                let finished = !state.connected;
                let alive = view.update(cx, |this, cx| {
                    let shown = this.output_statistics_shown(cx);
                    let Some(output) = this.handy_outputs.get_mut(&index) else {
                        return false;
                    };
                    if output.live.generation != generation {
                        return false;
                    }
                    // Statistics need no redraw where nothing shows them.
                    let statistics = output.live.connection == Connection::Connected
                        && output.feedback.connected == state.connected
                        && output.feedback.error == state.error;
                    if finished {
                        if let Some(error) = &state.error
                            && (!automatic || output.live.connection == Connection::Connected)
                        {
                            this.errors.report(error.to_string().into());
                        }
                        output.session = None;
                        output.live.disconnected();
                    } else {
                        output.live.connection = Connection::Connected;
                    }
                    output.feedback = state;
                    if shown || !statistics || finished {
                        cx.notify();
                    }
                    !finished
                });
                if !matches!(alive, Ok(true)) {
                    break;
                }
            }
        })
        .detach();
        cx.notify();
    }

    pub(super) fn disconnect_handy(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(output) = self.handy_outputs.get_mut(&index) else {
            return;
        };
        if output.session.is_none() {
            return;
        }
        output.live.connection = Connection::Disconnecting;
        output.live.generation = output.live.generation.wrapping_add(1);
        let generation = output.live.generation;
        output.stop(&self.runtime);
        let Some(completion) = output.live.shutdown.clone() else {
            return;
        };
        cx.spawn(async move |view, cx| {
            let result = output_shutdown(completion).await;
            let _ = view.update(cx, |this, cx| {
                let Some(output) = this.handy_outputs.get_mut(&index) else {
                    return;
                };
                if output.live.generation != generation {
                    return;
                }
                output.live.shutdown = None;
                output.live.disconnected();
                output.feedback = Feedback::default();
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

impl super::OutputDetail for HandyOutput {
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
        let Some(accepted) = adjustment.apply(self.settings.range(axis)) else {
            return;
        };
        if !self.settings.change_bounds(axis, accepted) {
            return;
        }
        slider.update(cx, |slider, cx| {
            slider.set_value(range_values(accepted), window, cx)
        });
        self.update_axis_motion(axis);
    }

    fn detail(&self, _: &gpui::App) -> Option<gpui::SharedString> {
        self.settings.axis.map(|axis| {
            tr().msg_output_handy_source_axis_detail(axis.to_string())
                .into()
        })
    }
    fn axis_limits(&self, axis: AxisId) -> Option<OutputAxis> {
        self.ranges
            .iter()
            .any(|(target, _)| *target == axis)
            .then(|| self.settings.range(axis))
    }

    fn toggle_axis(&mut self, axis: AxisId) -> bool {
        self.settings.toggle_axis(axis);
        self.update_axis_motion(axis);
        true
    }
}

#[cfg(test)]
mod tests;
