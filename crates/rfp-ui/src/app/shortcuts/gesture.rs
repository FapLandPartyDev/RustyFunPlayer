//! Input gestures from every source, their captions and gesture capture.

use std::{
    ops::Range,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::Instant,
};

use rfp_core::tcode::input::Gesture;
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;

use super::{CAPTURE_TIME, gamepad, mouse};
use crate::app::settings::{OutputId, OutputKind};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::app) enum InputOwner {
    Output(OutputId, u64),
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    Keyboard,
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    #[cfg_attr(
        target_os = "macos",
        allow(dead_code, reason = "Wayland's desktop portal exists on Linux only")
    )]
    WaylandGlobal,
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    Mouse,
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    Gamepad(u8),
}

impl InputOwner {
    pub(super) fn kind(self) -> InputKind {
        match self {
            Self::Output(..) => InputKind::TCode,
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            Self::Keyboard => InputKind::Keyboard,
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            Self::WaylandGlobal => InputKind::WaylandGlobal,
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            Self::Mouse => InputKind::Mouse,
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            Self::Gamepad(_) => InputKind::Gamepad,
        }
    }

    pub(super) fn continues(self, previous: Self) -> bool {
        match (previous, self) {
            (Self::Output(a, old), Self::Output(b, new)) => a != b || old == new,
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            _ => self == previous,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(
    any(target_os = "linux", target_os = "macos"),
    derive(schemars::JsonSchema)
)]
pub(super) enum InputKind {
    #[default]
    TCode,
    Keyboard,
    WaylandGlobal,
    Mouse,
    Gamepad,
}

impl InputKind {
    pub(super) fn is_tcode(&self) -> bool {
        *self == Self::TCode
    }

    pub(super) fn is_keyboard(self) -> bool {
        matches!(self, Self::Keyboard | Self::WaylandGlobal)
    }
}

#[derive(Debug)]
pub(in crate::app) struct InputGesture {
    pub owner: InputOwner,
    pub name: String,
    pub(super) value: GestureValue,
    pub(super) received_at: Instant,
    pub(super) editor_generation: u64,
}

#[derive(Clone, Copy, Debug)]
pub(super) enum GestureValue {
    Button(bool),
    Axis {
        value: f64,
        delta: f64,
        elapsed: f64,
    },
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    SourceDisconnected,
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    ButtonCanceled,
}

impl GestureValue {
    fn is_axis(self) -> bool {
        matches!(self, Self::Axis { .. })
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct CapturedGesture {
    pub(super) name: String,
    pub(super) input_kind: InputKind,
    pub(super) axis: bool,
}

impl CapturedGesture {
    pub(super) fn label(&self) -> String {
        descriptor(&self.name, self.input_kind, self.axis)
    }
}

pub(super) fn descriptor(name: &str, input: InputKind, axis: bool) -> String {
    let tr = crate::i18n::tr();
    match input {
        InputKind::Keyboard => tr.msg_shortcut_gesture_keyboard(keyboard_caption(name)),
        InputKind::WaylandGlobal => tr.msg_shortcut_gesture_wayland(name),
        InputKind::Gamepad => gamepad_caption(name, axis),
        InputKind::Mouse if axis => tr.msg_shortcut_gesture_mouse_axis(name),
        InputKind::Mouse => tr.msg_shortcut_gesture_mouse_button(name),
        InputKind::TCode if axis => tr.msg_shortcut_gesture_tcode_axis(name),
        InputKind::TCode => tr.msg_shortcut_gesture_tcode_button(name),
    }
}

pub(super) fn gamepad_caption(name: &str, axis: bool) -> String {
    let Some((slot, gesture)) = name.split_once('/') else {
        return name.to_owned();
    };
    let tr = crate::i18n::tr();
    if axis {
        return tr.msg_shortcut_gesture_gamepad_axis(slot, gesture);
    }
    let buttons = gesture
        .split(", ")
        .map(gamepad_button_caption)
        .collect::<Vec<_>>()
        .join(", ");
    tr.msg_shortcut_gesture_gamepad_buttons(slot, buttons)
}

/// The shown name of a saved gamepad button. The saved names follow XInput.
pub(super) fn gamepad_button_caption(button: &str) -> String {
    let tr = crate::i18n::tr();
    if let Some((stick, direction)) = button
        .strip_prefix("LeftThumb")
        .map(|suffix| (tr.msg_shortcut_pad_left_thumb(), suffix))
        .or_else(|| {
            button
                .strip_prefix("RightThumb")
                .map(|suffix| (tr.msg_shortcut_pad_right_thumb(), suffix))
        })
    {
        return match direction {
            "Press" => stick,
            "Up" => tr.msg_shortcut_pad_up(stick),
            "Down" => tr.msg_shortcut_pad_down(stick),
            "Left" => tr.msg_shortcut_pad_left(stick),
            "Right" => tr.msg_shortcut_pad_right(stick),
            "UpLeft" => tr.msg_shortcut_pad_up_left(stick),
            "UpRight" => tr.msg_shortcut_pad_up_right(stick),
            "DownLeft" => tr.msg_shortcut_pad_down_left(stick),
            "DownRight" => tr.msg_shortcut_pad_down_right(stick),
            _ => format!("{stick} {direction}"),
        };
    }

    match button {
        "RightShoulder" => tr.msg_shortcut_pad_right_bumper(),
        "LeftShoulder" => tr.msg_shortcut_pad_left_bumper(),
        "LeftTrigger" => tr.msg_shortcut_pad_left_trigger(),
        "RightTrigger" => tr.msg_shortcut_pad_right_trigger(),
        "DirectionalPadUp" => tr.msg_shortcut_pad_dpad_up(),
        "DirectionalPadDown" => tr.msg_shortcut_pad_dpad_down(),
        "DirectionalPadLeft" => tr.msg_shortcut_pad_dpad_left(),
        "DirectionalPadRight" => tr.msg_shortcut_pad_dpad_right(),
        _ => button.to_owned(),
    }
}

pub(super) fn keyboard_caption(name: &str) -> String {
    use xkeysym::{Keysym, key};

    let mut symbols: Vec<_> = name
        .split(',')
        .filter_map(|symbol| symbol.parse().ok())
        .map(Keysym::new)
        .collect();
    symbols.sort_by_key(|symbol| !symbol.is_modifier_key());
    let tr = crate::i18n::tr();
    symbols
        .into_iter()
        .map(|symbol| match symbol.raw() {
            key::Control_L => tr.msg_shortcut_key_left_ctrl(),
            key::Control_R => tr.msg_shortcut_key_right_ctrl(),
            key::Shift_L => tr.msg_shortcut_key_left_shift(),
            key::Shift_R => tr.msg_shortcut_key_right_shift(),
            key::Alt_L => tr.msg_shortcut_key_left_alt(),
            key::Alt_R => tr.msg_shortcut_key_right_alt(),
            key::Super_L => tr.msg_shortcut_key_left_super(),
            key::Super_R => tr.msg_shortcut_key_right_super(),
            raw if (u32::from(b'a')..=u32::from(b'z')).contains(&raw) => {
                char::from((raw as u8).to_ascii_uppercase()).to_string()
            }
            raw => symbol.name().map_or_else(
                || format!("{raw:#x}"),
                |name| name.strip_prefix("XK_").unwrap_or(name).to_owned(),
            ),
        })
        .collect::<Vec<_>>()
        .join(" + ")
}

#[derive(Clone, Debug)]
pub(in crate::app) struct ShortcutInput {
    pub(super) events: mpsc::UnboundedSender<InputGesture>,
    pub(super) editor_generation: Arc<AtomicU64>,
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    pub(super) keyboard_activity: tokio::sync::watch::Sender<Option<u64>>,
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    pub(super) mouse_activity: tokio::sync::watch::Sender<Option<u64>>,
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    pub(super) mouse_preferences: tokio::sync::watch::Sender<mouse::Preferences>,
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    pub(super) gamepad_activity: tokio::sync::watch::Sender<Option<u64>>,
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    pub(super) gamepad_preferences: tokio::sync::watch::Sender<gamepad::Preferences>,
}

impl ShortcutInput {
    pub fn channel() -> (Self, mpsc::UnboundedReceiver<InputGesture>) {
        let (events, receiver) = mpsc::unbounded_channel();
        (
            Self {
                events,
                editor_generation: Arc::new(AtomicU64::new(0)),
                #[cfg(any(target_os = "linux", target_os = "macos"))]
                keyboard_activity: tokio::sync::watch::channel(None).0,
                #[cfg(any(target_os = "linux", target_os = "macos"))]
                mouse_activity: tokio::sync::watch::channel(None).0,
                #[cfg(any(target_os = "linux", target_os = "macos"))]
                mouse_preferences: tokio::sync::watch::channel(mouse::Preferences::default()).0,
                #[cfg(any(target_os = "linux", target_os = "macos"))]
                gamepad_activity: tokio::sync::watch::channel(None).0,
                #[cfg(any(target_os = "linux", target_os = "macos"))]
                gamepad_preferences: tokio::sync::watch::channel(gamepad::Preferences::default()).0,
            },
            receiver,
        )
    }

    pub fn publish(&self, id: OutputId, generation: u64, gesture: Gesture<'_>) {
        if !matches!(id.kind, OutputKind::Serial | OutputKind::Udp) {
            return;
        }
        let (name, value) = match gesture {
            Gesture::Button { name, pressed } => (name, GestureValue::Button(pressed)),
            Gesture::Axis {
                name,
                value,
                delta,
                elapsed,
            } => (
                name,
                GestureValue::Axis {
                    value,
                    delta,
                    elapsed,
                },
            ),
        };
        self.send(InputOwner::Output(id, generation), name.to_owned(), value);
    }

    pub(super) fn send(&self, owner: InputOwner, name: String, value: GestureValue) {
        self.send_at_generation(owner, name, value, self.generation());
    }

    pub(super) fn generation(&self) -> u64 {
        self.editor_generation.load(Ordering::Relaxed)
    }

    pub(super) fn send_at_generation(
        &self,
        owner: InputOwner,
        name: String,
        value: GestureValue,
        editor_generation: u64,
    ) {
        let _ = self.events.send(InputGesture {
            owner,
            name,
            value,
            received_at: Instant::now(),
            editor_generation,
        });
    }

    pub(super) fn editor_changed(&self) {
        self.editor_generation.fetch_add(1, Ordering::Relaxed);
    }

    pub(super) fn accepts(&self, event: &InputGesture) -> bool {
        // A queued gesture cannot cross the boundary between editing and
        // dispatching actions, even when the Settings window is reopened.
        event.editor_generation == self.editor_generation.load(Ordering::Relaxed)
    }
}

pub(super) struct Capture {
    pub(super) window: Range<Instant>,
    pub(super) gestures: Vec<CapturedGesture>,
}

impl Capture {
    pub(super) fn new(now: Instant) -> Self {
        Self {
            window: now..now + CAPTURE_TIME,
            gestures: Vec::new(),
        }
    }

    pub(super) fn record(&mut self, event: InputGesture) -> bool {
        if event.owner.kind().is_keyboard() && !matches!(event.value, GestureValue::Button(true)) {
            return false;
        }
        self.record_gesture(
            CapturedGesture {
                name: event.name,
                input_kind: event.owner.kind(),
                axis: event.value.is_axis(),
            },
            event.received_at,
        )
    }

    pub(super) fn record_gesture(
        &mut self,
        gesture: CapturedGesture,
        received_at: Instant,
    ) -> bool {
        if !self.window.contains(&received_at) || self.gestures.contains(&gesture) {
            return false;
        }
        self.window.end = self.window.end.max(received_at + CAPTURE_TIME);
        self.gestures.push(gesture);
        true
    }
}
