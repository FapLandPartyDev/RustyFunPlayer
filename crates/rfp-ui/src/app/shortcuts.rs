//! Capture and dispatch button and axis shortcuts.

use std::{
    collections::BTreeMap,
    io,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use gpui::{
    AnyWindowHandle, App, Context, Entity, Task, WeakEntity, Window, WindowHandle, WindowId,
};
use gpui_component::Root;
use rfp_adapters::plugin_host::{ShortcutActionInfo, ShortcutGesture, ShortcutGestureKind};
use rfp_core::{
    keyframes::Keyframe,
    math::Interpolation,
    playback::{LimitPoint, providers::CustomCurve},
};
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;

use super::settings::OutputId;
use super::{
    Player,
    output::{OutputCommand, OutputConnectionAction, RangeShortcut, RangeShortcutValue},
    plugins::Plugins,
};

mod axis_offset;
mod binding;
mod choices;
mod click;
mod editor;
pub(super) mod gamepad;
mod gesture;
mod hold;
mod input_editor;
#[cfg(any(target_os = "linux", target_os = "macos"))]
mod keyboard;
mod keys;
mod legacy;
#[cfg(any(target_os = "linux", target_os = "macos"))]
pub(crate) mod mcp;
pub(super) mod mouse;
mod native;
mod provider_shortcuts;
mod schedule;
#[cfg(target_os = "linux")]
mod wayland_global;
use axis_offset::{OffsetMode, OffsetRepeat, PERIOD as OFFSET_PERIOD};
pub(super) use binding::{
    ActionBinding, ActionValue, AxisChoiceValue, AxisCurvePoints, AxisFlagValue, AxisLimitPoints,
    AxisNumberValue, AxisTextValue, DebugLogSettings, LoopBounds, NamedFlag, ShortcutBinding,
    ShortcutSettings,
};
use binding::{DriveMode, ThresholdMode, Trigger};
pub(super) use editor::{SettingsPage, open_settings, settings_button};
use gesture::{Capture, CapturedGesture, GestureValue, InputKind, descriptor};
pub(super) use gesture::{InputGesture, InputOwner, ShortcutInput};
use hold::HoldMode;
pub(super) use keys::{
    HandyKeyRef, ServerKeyRef, ShortcutKeyRef, ShortcutKeyWrites,
    finish_writes as finish_shortcut_key_writes, start_writes as start_shortcut_key_writes,
};
pub(super) use legacy::LegacyShortcuts;
use schedule::{
    ButtonSequence, CatalogKey, OutputConnections, PendingButton, ScheduledAction,
    ScheduledShortcut, TimerChange, schedule, update_offset,
};
#[cfg(target_os = "linux")]
pub(super) use wayland_global::portal_version;

const CAPTURE_TIME: Duration = Duration::from_secs(5);

pub(super) struct Shortcuts {
    pub settings: ShortcutSettings,
    pub editor: Option<WindowHandle<Root>>,
    page: editor::SettingsPage,
    input_page: input_editor::Page,
    plugins: Entity<Plugins>,
    output_connections: OutputConnections,
    /// Changes whenever `output_connections` does; keys catalog caches.
    output_revision: u64,
    shortcut_keys: keys::ShortcutKeys,
    shortcut_key_reader: Arc<tokio::sync::Semaphore>,
    input: ShortcutInput,
    capture: Option<Capture>,
    capture_timer: Option<Task<()>>,
    dispatch: mpsc::UnboundedSender<ScheduledShortcut>,
    timed_buttons: BTreeMap<usize, PendingButton>,
    axis_offsets: BTreeMap<usize, OffsetRepeat>,
    _runner: Task<()>,
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    _keyboard: Option<tokio_util::task::AbortOnDropHandle<()>>,
    #[cfg(target_os = "linux")]
    _wayland_keyboard: Option<gpui_linux::FocusedKeyboardObserver>,
    #[cfg(target_os = "linux")]
    wayland_global: Option<wayland_global::Monitor>,
    #[cfg(target_os = "linux")]
    wayland_global_status: wayland_global::Status,
    #[cfg(target_os = "linux")]
    _wayland_global_updates: Option<Task<()>>,
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    _mouse: Option<tokio_util::task::AbortOnDropHandle<()>>,
    #[cfg(target_os = "linux")]
    pub(super) focused_mouse: Option<mouse::wayland::FocusedMouse>,
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    _gamepad: gamepad::Monitor,
}

/// A translated text, picked before the language that shows it is known.
type Text = fn(&crate::i18n::L10nLanguage) -> String;

fn shortcut_key_label(name: &str) -> Option<Text> {
    if OutputCommand::is_handy_key_setting(name) {
        Some(crate::i18n::L10nLanguage::msg_shortcut_connection_key)
    } else {
        native::server_key_label(name)
    }
}

impl Shortcuts {
    fn plugin_actions<'a>(
        &'a self,
        kind: ShortcutGestureKind,
        cx: &'a App,
    ) -> BTreeMap<&'a str, &'a ShortcutActionInfo> {
        let mut actions = self.plugins.read(cx).shortcut_actions(kind);
        actions.retain(|name, _| shortcut_key_label(name).is_none());
        actions
    }

    /// Identity of every input to `full_catalog` for one gesture kind.
    fn catalog_key(&self, kind: ShortcutGestureKind, cx: &App) -> CatalogKey {
        CatalogKey {
            kind,
            outputs: self.output_revision,
            plugins: self.plugins.read(cx).shortcut_actions_revision(),
        }
    }

    fn full_catalog<'a>(
        &'a self,
        mut actions: BTreeMap<&'a str, &'a ShortcutActionInfo>,
    ) -> BTreeMap<&'a str, &'a ShortcutActionInfo> {
        actions.extend(
            native::catalog()
                .iter()
                .map(|(name, (_, info))| (name.as_str(), info)),
        );
        actions.extend(
            self.output_connections
                .iter()
                .map(|(name, (_, info))| (name.as_str(), info)),
        );
        actions
    }

    pub(super) fn staged_shortcut_key(
        &self,
        name: &str,
        reference: ShortcutKeyRef,
    ) -> Option<String> {
        self.shortcut_keys.get(name, reference)
    }

    pub(super) fn begin_shortcut_key_read(
        &self,
        reference: ShortcutKeyRef,
    ) -> Result<tokio::sync::OwnedSemaphorePermit, String> {
        self.shortcut_key_reader
            .clone()
            .try_acquire_owned()
            .map_err(|_| {
                format!(
                    "The {} shortcut credential store is busy",
                    reference.target_label()
                )
            })
    }

    pub(super) fn take_shortcut_key_writes(
        &mut self,
        profile: &std::path::Path,
    ) -> ShortcutKeyWrites {
        self.shortcut_keys.take_writes(&self.settings, profile)
    }

    pub(super) fn add_output_connections(
        &mut self,
        id: OutputId,
        instance: u64,
        cx: &mut Context<Self>,
    ) {
        for command in OutputCommand::all().filter(|command| command.supported(id.kind)) {
            let action = OutputConnectionAction {
                id,
                instance,
                command,
            };
            let name = action.name();
            self.output_connections.insert(
                name.clone(),
                (
                    action,
                    ShortcutActionInfo {
                        name,
                        setting: command.setting(),
                        gesture: Some(command.gesture()),
                    },
                ),
            );
        }
        self.output_revision = self.output_revision.wrapping_add(1);
        cx.notify();
    }

    pub(super) fn remove_output_connections(&mut self, id: OutputId, cx: &mut Context<Self>) {
        self.output_connections
            .retain(|_, (action, _)| action.id != id);
        self.output_revision = self.output_revision.wrapping_add(1);
        cx.notify();
    }

    fn set_named_enabled(&mut self, name: &str, enabled: Option<bool>, cx: &mut Context<Self>) {
        let Some((index, binding)) = self
            .settings
            .buttons
            .iter_mut()
            .enumerate()
            .find(|(_, binding)| binding.name.as_deref() == Some(name))
        else {
            return;
        };
        binding.enabled = enabled.unwrap_or(!binding.enabled);
        if !binding.enabled {
            binding.last_press = None;
            self.timed_buttons.remove(&index);
            self.axis_offsets.remove(&index);
        }
        self.refresh_desktop_input();
        cx.notify();
    }

    pub fn new(
        settings: ShortcutSettings,
        plugins: Entity<Plugins>,
        player: WeakEntity<Player>,
        input: ShortcutInput,
        runtime: &tokio::runtime::Handle,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (dispatch, mut groups) = mpsc::unbounded_channel::<ScheduledShortcut>();
        let window_handle = window.window_handle();
        let runner = cx.spawn(async move |this, cx| {
            while let Some(group) = groups.recv().await {
                for ScheduledAction {
                    binding: action,
                    output,
                } in &group.actions
                {
                    let result = if let Some(output) = output {
                        match window_handle
                            .update(cx, |_, window, cx| {
                                player.update(cx, |player, cx| {
                                    output.execute(
                                        action.value.as_ref(),
                                        group.gesture,
                                        player,
                                        window,
                                        cx,
                                    )
                                })
                            })
                            .and_then(|result| result)
                        {
                            Ok(Some(task)) => task.await,
                            Ok(None) => Ok(()),
                            Err(error) => Err(error.to_string()),
                        }
                    } else if OutputCommand::is_handy_key_setting(&action.name) {
                        Ok(())
                    } else if let Some((native, info)) = native::catalog().get(action.name.as_str())
                        && info.accepts(group.gesture.kind())
                        && action.compatible_with_native()
                    {
                        let value = action
                            .number()
                            .or_else(|| info.setting.as_ref().map(|setting| setting.default_value));
                        match window_handle
                            .update(cx, |_, window, cx| {
                                player.update(cx, |player, cx| {
                                    native.execute(player, action, value, group.gesture, window, cx)
                                })
                            })
                            .and_then(|result| result)
                        {
                            Ok(Some(task)) => task.await,
                            Ok(None) => Ok(()),
                            Err(error) => Err(error.to_string()),
                        }
                    } else if native::server_key_label(&action.name).is_some() {
                        Ok(())
                    } else {
                        let Ok(result) = this.update(cx, |this, cx| {
                            this.plugins.read(cx).invoke_shortcut(
                                &action.name,
                                action.number(),
                                group.gesture,
                            )
                        }) else {
                            return;
                        };
                        match result {
                            Ok(Some(receipt)) => receipt
                                .await
                                .unwrap_or_else(|_| Err("Plugin stopped".into())),
                            Ok(None) => Ok(()),
                            Err(error) => Err(error),
                        }
                    };
                    if let Err(error) = result {
                        eprintln!("Shortcut action {} failed: {error}", action.name);
                        break;
                    }
                }
            }
        });
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        input.mouse_preferences.send_replace(settings.mouse);
        // Quartz reads every keyboard and pointer, whichever app is focused.
        #[cfg(target_os = "macos")]
        let (keyboard, mouse) = (
            Some(keyboard::monitor(&input, runtime)),
            Some(mouse::monitor(&input, runtime)),
        );
        #[cfg(target_os = "linux")]
        let (keyboard, mouse) = super::x11::window_id(window).map_or((None, None), |_| {
            (
                Some(keyboard::monitor(&input, runtime)),
                Some(mouse::monitor(&input, runtime)),
            )
        });
        #[cfg(target_os = "linux")]
        let wayland_keyboard = keyboard::observe_wayland(&input, window);
        #[cfg(target_os = "linux")]
        let focused_mouse = wayland_keyboard
            .as_ref()
            .map(|_| mouse::wayland::FocusedMouse::new(input.clone()));
        #[cfg(target_os = "linux")]
        let (wayland_global, wayland_global_updates) =
            wayland_keyboard.as_ref().map_or((None, None), |_| {
                let (monitor, mut updates) = wayland_global::Monitor::start(&input, runtime);
                let task = cx.spawn(async move |this, cx| {
                    while updates.changed().await.is_ok() {
                        let status = updates.borrow_and_update().clone();
                        if this
                            .update(cx, |this, cx| {
                                this.wayland_global_status = status;
                                cx.notify();
                            })
                            .is_err()
                        {
                            break;
                        }
                    }
                });
                (Some(monitor), Some(task))
            });
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        let gamepad = {
            input.gamepad_preferences.send_replace(settings.gamepad);
            gamepad::monitor(&input, runtime)
        };
        #[cfg(not(any(target_os = "linux", target_os = "macos")))]
        let _ = runtime;
        let state = Self {
            settings,
            plugins,
            output_connections: BTreeMap::new(),
            output_revision: 0,
            shortcut_keys: keys::ShortcutKeys::default(),
            shortcut_key_reader: Arc::new(tokio::sync::Semaphore::new(1)),
            input,
            editor: None,
            page: editor::SettingsPage::General,
            input_page: input_editor::Page::default(),
            capture: None,
            capture_timer: None,
            dispatch,
            timed_buttons: BTreeMap::new(),
            axis_offsets: BTreeMap::new(),
            _runner: runner,
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            _keyboard: keyboard,
            #[cfg(target_os = "linux")]
            _wayland_keyboard: wayland_keyboard,
            #[cfg(target_os = "linux")]
            wayland_global,
            #[cfg(target_os = "linux")]
            wayland_global_status: wayland_global::Status::Idle,
            #[cfg(target_os = "linux")]
            _wayland_global_updates: wayland_global_updates,
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            _mouse: mouse,
            #[cfg(target_os = "linux")]
            focused_mouse,
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            _gamepad: gamepad,
        };
        state.refresh_desktop_input();
        state
    }

    pub fn receive(&mut self, event: InputGesture, cx: &mut Context<Self>) -> Result<(), String> {
        if !self.input.accepts(&event) {
            return Ok(());
        }
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        if self.input_logging(event.owner.kind()) {
            log::trace!(
                target: "rustyfunplayer::input",
                "{:?} {} {:?}",
                event.owner,
                event.name,
                event.value
            );
        }
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        if matches!(event.value, GestureValue::SourceDisconnected) {
            match event.owner {
                InputOwner::Gamepad(slot) => {
                    self.retire_desktop_input(InputKind::Gamepad, Some(slot))
                }
                owner => self.retire_desktop_input(owner.kind(), None),
            }
            return Ok(());
        }
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        if matches!(event.value, GestureValue::ButtonCanceled) {
            // Replacing a chord retires its unfinished actions without
            // reporting a button release that the user never made.
            for (index, shortcut) in self.settings.buttons.iter_mut().enumerate() {
                if shortcut.input_kind == event.owner.kind() && shortcut.input == event.name {
                    shortcut.last_press = None;
                    self.timed_buttons.remove(&index);
                }
            }
            return Ok(());
        }
        if self.editor.is_some() {
            let now = Instant::now();
            let was_active = self.capture_deadline(now).is_some();
            if let Some(capture) = self.capture.as_mut()
                && capture.record(event)
            {
                if !was_active && capture.window.end > now {
                    self.start_capture_timer(cx);
                }
                cx.notify();
            }
            return Ok(());
        }
        for (index, shortcut) in
            self.settings
                .buttons
                .iter_mut()
                .enumerate()
                .filter(|(_, shortcut)| {
                    shortcut.enabled
                        && shortcut.input_kind == event.owner.kind()
                        && shortcut.input == event.name
                })
        {
            if let (
                Trigger::AxisOffset {
                    mode,
                    speed,
                    invert,
                },
                GestureValue::Axis { value, .. },
            ) = (shortcut.trigger, event.value)
            {
                update_offset(
                    &mut self.axis_offsets,
                    index,
                    mode.amount(value, speed, invert),
                    event.owner,
                    cx,
                );
            } else if let (Some(sequence), GestureValue::Button(pressed)) =
                (ButtonSequence::for_trigger(shortcut.trigger), event.value)
            {
                let pending = self
                    .timed_buttons
                    .entry(index)
                    .or_insert_with(|| PendingButton::new(sequence));
                pending.observe_source(event.owner);
                if pending.sequence.complete(event.received_at) {
                    schedule(
                        &self.dispatch,
                        &self.output_connections,
                        shortcut,
                        ShortcutGesture::Empty,
                    )?;
                }
                if pressed && !pending.sequence.is_pressed() {
                    pending.press_owner = Some(event.owner);
                } else if !pressed {
                    pending.press_owner = None;
                }
                let (change, invoke) = pending.sequence.update(pressed, event.received_at);
                if invoke {
                    schedule(
                        &self.dispatch,
                        &self.output_connections,
                        shortcut,
                        ShortcutGesture::Empty,
                    )?;
                }
                match change {
                    TimerChange::Unchanged => {}
                    TimerChange::Cancel => pending.timer = None,
                    TimerChange::Arm(deadline) => {
                        let delay = deadline.saturating_duration_since(Instant::now());
                        let timer = cx.background_executor().timer(delay);
                        pending.timer = Some(cx.spawn(async move |this, cx| {
                            timer.await;
                            let _ =
                                this.update(cx, |this, _| this.complete_button(index, deadline));
                        }));
                    }
                }
            } else {
                let gesture = match (shortcut.trigger, event.value) {
                    (
                        Trigger::AxisDrive { mode, invert },
                        GestureValue::Axis {
                            value,
                            delta,
                            elapsed,
                        },
                    ) => mode.apply(value, delta, elapsed, invert),
                    _ => shortcut.triggered(&event).then_some(ShortcutGesture::Empty),
                };
                if let Some(gesture) = gesture {
                    schedule(&self.dispatch, &self.output_connections, shortcut, gesture)?;
                }
            }
        }
        Ok(())
    }

    pub(super) fn input_channel(&self) -> ShortcutInput {
        self.input.clone()
    }

    pub(super) fn transport_disconnected(&mut self, id: OutputId, generation: u64) {
        // A delayed click with a completed release still represents a valid
        // gesture. A press from a retired connection cannot remain active.
        let owner = InputOwner::Output(id, generation);
        for binding in &mut self.settings.buttons {
            if binding.last_press == Some(owner) {
                binding.last_press = None;
            }
        }
        self.timed_buttons
            .retain(|_, pending| pending.press_owner != Some(owner));
        self.axis_offsets.retain(|_, repeat| repeat.owner != owner);
    }

    fn close_editor(&mut self, id: WindowId, cx: &mut Context<Self>) {
        if self
            .editor
            .is_some_and(|window| AnyWindowHandle::from(window).window_id() == id)
        {
            self.editor = None;
            self.editor_changed();
            self.capture = None;
            self.capture_timer = None;
            cx.notify();
        }
    }

    fn editor_changed(&mut self) {
        self.timed_buttons.clear();
        self.axis_offsets.clear();
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        {
            self.retire_desktop_input(InputKind::Keyboard, None);
            self.retire_desktop_input(InputKind::WaylandGlobal, None);
            self.retire_desktop_input(InputKind::Mouse, None);
            self.retire_desktop_input(InputKind::Gamepad, None);
        }
        self.input.editor_changed();
        self.refresh_desktop_input();
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    fn retire_desktop_input(&mut self, kind: InputKind, gamepad_slot: Option<u8>) {
        for (index, binding) in self.settings.buttons.iter_mut().enumerate() {
            if binding.input_kind == kind
                && gamepad_slot.is_none_or(|slot| {
                    binding
                        .input
                        .split_once('/')
                        .and_then(|(slot, _)| slot.parse().ok())
                        == Some(slot)
                })
            {
                binding.last_press = None;
                self.timed_buttons.remove(&index);
                self.axis_offsets.remove(&index);
            }
        }
    }

    fn refresh_mouse_preferences(&self) {
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        self.input.mouse_preferences.send_if_modified(|current| {
            if *current == self.settings.mouse {
                return false;
            }
            *current = self.settings.mouse;
            true
        });
    }

    fn refresh_gamepad_preferences(&self) {
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        self.input.gamepad_preferences.send_if_modified(|current| {
            if *current == self.settings.gamepad {
                return false;
            }
            *current = self.settings.gamepad;
            true
        });
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    fn input_logging(&self, kind: InputKind) -> bool {
        match kind {
            InputKind::Keyboard | InputKind::WaylandGlobal | InputKind::Mouse => {
                self.settings.mouse.logging
            }
            InputKind::Gamepad => self.settings.gamepad.logging,
            InputKind::TCode => false,
        }
    }

    fn refresh_desktop_input(&self) {
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        {
            #[cfg(target_os = "linux")]
            if self.editor.is_none() {
                self.register_wayland_shortcuts(false);
            }
            let capturing = self.capture_deadline(Instant::now()).is_some();
            for (kind, monitor) in [
                (InputKind::Keyboard, &self.input.keyboard_activity),
                (InputKind::Mouse, &self.input.mouse_activity),
                (InputKind::Gamepad, &self.input.gamepad_activity),
            ] {
                let active = if self.editor.is_some() {
                    capturing
                } else {
                    self.settings
                        .buttons
                        .iter()
                        .any(|binding| binding.input_kind == kind && binding.enabled)
                };
                let epoch = (active || self.input_logging(kind))
                    .then(|| self.input.editor_generation.load(Ordering::Relaxed));
                monitor.send_if_modified(|previous| {
                    if *previous == epoch {
                        return false;
                    }
                    *previous = epoch;
                    true
                });
            }
        }
    }

    #[cfg(target_os = "linux")]
    fn register_wayland_shortcuts(&self, retry: bool) {
        if let Some(monitor) = &self.wayland_global {
            monitor.register(
                self.settings
                    .buttons
                    .iter()
                    .filter(|binding| {
                        binding.enabled
                            && binding.input_kind == InputKind::WaylandGlobal
                            && !binding.trigger.is_axis()
                            && wayland_global::valid_trigger(&binding.input)
                    })
                    .map(|binding| binding.input.clone())
                    .collect(),
                retry,
            );
        }
    }

    fn tick_offset(&self, index: usize) -> bool {
        let Some(repeat) = self.axis_offsets.get(&index) else {
            return false;
        };
        let Some(binding) = self
            .settings
            .buttons
            .get(index)
            .filter(|binding| binding.enabled)
        else {
            return false;
        };
        let gesture = ShortcutGesture::axis(repeat.amount, OFFSET_PERIOD.as_secs_f64(), false);
        if let Err(error) = schedule(&self.dispatch, &self.output_connections, binding, gesture) {
            eprintln!("{error}");
            return false;
        }
        true
    }

    fn complete_button(&mut self, index: usize, deadline: Instant) {
        let Some(pending) = self.timed_buttons.get_mut(&index) else {
            return;
        };
        let Some(binding) = self.settings.buttons.get(index) else {
            return;
        };
        if pending.sequence.deadline() == Some(deadline)
            && binding.enabled
            && pending.sequence.complete(deadline)
            && let Err(error) = schedule(
                &self.dispatch,
                &self.output_connections,
                binding,
                ShortcutGesture::Empty,
            )
        {
            eprintln!("{error}");
        }
    }

    fn capture(&mut self, cx: &mut Context<Self>) {
        let now = Instant::now();
        if self.capture_deadline(now).is_some() {
            return;
        }
        self.capture = Some(Capture::new(now));
        self.refresh_desktop_input();
        self.start_capture_timer(cx);
        cx.notify();
    }

    fn capture_deadline(&self, now: Instant) -> Option<Instant> {
        self.capture
            .as_ref()
            .map(|capture| capture.window.end)
            .filter(|end| *end > now)
    }

    fn start_capture_timer(&mut self, cx: &mut Context<Self>) {
        // Keep the expired interval until the next capture or editor close.
        // A busy UI can deliver a button after its actual receive window ended.
        let timer = cx.background_executor().clone();
        self.capture_timer = Some(cx.spawn(async move |this, cx| {
            loop {
                timer.timer(Duration::from_millis(100)).await;
                let active = this
                    .update(cx, |this, cx| {
                        cx.notify();
                        let active = this.capture_deadline(Instant::now()).is_some();
                        if !active {
                            this.refresh_desktop_input();
                        }
                        active
                    })
                    .unwrap_or(false);
                if !active {
                    break;
                }
            }
        }));
    }
}

#[cfg(test)]
mod tests;
