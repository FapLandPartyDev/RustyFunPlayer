use std::io;

use serde::{Deserialize, Serialize};

pub(super) mod editor;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub(in crate::app) struct Preferences {
    pub right_dead_zone: f64,
    pub left_dead_zone: f64,
    pub trigger_dead_zone: f64,
    pub logging: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            right_dead_zone: 8689.0 / 32767.0,
            left_dead_zone: 7849.0 / 32767.0,
            trigger_dead_zone: 30.0 / 255.0,
            logging: false,
        }
    }
}

impl Preferences {
    pub(in crate::app) const DEAD_ZONE_RANGE: std::ops::RangeInclusive<f64> = 0.0..=1.0;

    pub fn validate(self) -> io::Result<()> {
        if [
            self.right_dead_zone,
            self.left_dead_zone,
            self.trigger_dead_zone,
        ]
        .into_iter()
        .all(|value| Self::DEAD_ZONE_RANGE.contains(&value))
        {
            Ok(())
        } else {
            Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "gamepad dead zones must be finite percentages between zero and one",
            ))
        }
    }

    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
mod input {
    use std::{
        collections::BTreeSet,
        time::{Duration, Instant},
    };

    use gilrs::{
        Axis, Button, Event, EventType, GamepadId, Gilrs, GilrsBuilder,
        ev::filter::{Filter, axis_dpad_to_button},
    };
    use tokio::{runtime::Handle, sync::watch};
    use tokio_util::{sync::CancellationToken, task::AbortOnDropHandle};

    use super::Preferences;
    use crate::app::shortcuts::{GestureValue, InputGesture, InputOwner, ShortcutInput};

    const SAMPLE_PERIOD: Duration = Duration::from_millis(33);
    const REPEAT_DELAY: Duration = Duration::from_millis(500);
    const AXES: [&str; 6] = [
        "RightThumbX",
        "RightThumbY",
        "LeftThumbX",
        "LeftThumbY",
        "RightTrigger",
        "LeftTrigger",
    ];

    type ButtonKey = (u8, &'static str);

    // Canonical XInput virtual-button order used for saved chords.
    const LEFT_THUMB_KEYS: [ButtonKey; 8] = [
        (0x20, "LeftThumbUp"),
        (0x21, "LeftThumbDown"),
        (0x22, "LeftThumbRight"),
        (0x23, "LeftThumbLeft"),
        (0x24, "LeftThumbUpLeft"),
        (0x25, "LeftThumbUpRight"),
        (0x26, "LeftThumbDownRight"),
        (0x27, "LeftThumbDownLeft"),
    ];
    const RIGHT_THUMB_KEYS: [ButtonKey; 8] = [
        (0x30, "RightThumbUp"),
        (0x31, "RightThumbDown"),
        (0x32, "RightThumbRight"),
        (0x33, "RightThumbLeft"),
        (0x34, "RightThumbUpLeft"),
        (0x35, "RightThumbUpRight"),
        (0x36, "RightThumbDownRight"),
        (0x37, "RightThumbDownLeft"),
    ];

    #[derive(Default)]
    struct Pad {
        id: Option<GamepadId>,
        pressed: BTreeSet<ButtonKey>,
        thumb_buttons: [Option<ButtonKey>; 2],
        repeat_at: Option<Instant>,
        raw_axes: [f64; 6],
        sampled_axes: [f64; 6],
    }

    impl Pad {
        fn chord(&self, slot: usize) -> String {
            let names = self
                .pressed
                .iter()
                .map(|(_, name)| *name)
                .collect::<Vec<_>>();
            format!("{slot}/{}", names.join(", "))
        }

        fn apply(
            &mut self,
            event: EventType,
            index: usize,
            mut emit: impl FnMut(usize, String, GestureValue),
        ) {
            match event {
                EventType::ButtonPressed(button, _) => {
                    if let Some(key) = button_key(button) {
                        self.update_button(index, key, true, &mut emit);
                    }
                }
                EventType::ButtonReleased(button, _) => {
                    if let Some(key) = button_key(button) {
                        self.update_button(index, key, false, &mut emit);
                    }
                }
                EventType::ButtonChanged(Button::RightTrigger2, value, _) => {
                    self.raw_axes[4] = f64::from(value);
                }
                EventType::ButtonChanged(Button::LeftTrigger2, value, _) => {
                    self.raw_axes[5] = f64::from(value);
                }
                EventType::AxisChanged(axis, value, _) => {
                    let value = f64::from(value);
                    match axis {
                        Axis::RightStickX => self.raw_axes[0] = value,
                        Axis::RightStickY => self.raw_axes[1] = value,
                        Axis::LeftStickX => self.raw_axes[2] = value,
                        Axis::LeftStickY => self.raw_axes[3] = value,
                        Axis::RightZ => self.raw_axes[4] = (value + 1.0) * 0.5,
                        Axis::LeftZ => self.raw_axes[5] = (value + 1.0) * 0.5,
                        _ => {}
                    }
                }
                EventType::Disconnected => {
                    *self = Self::default();
                    emit(index, String::new(), GestureValue::SourceDisconnected);
                }
                _ => {}
            }
        }

        fn update_button(
            &mut self,
            index: usize,
            key: ButtonKey,
            down: bool,
            emit: &mut impl FnMut(usize, String, GestureValue),
        ) {
            if down && !self.pressed.contains(&key) {
                if !self.pressed.is_empty() {
                    emit(index, self.chord(index), GestureValue::ButtonCanceled);
                }
                self.pressed.insert(key);
                self.repeat_at = Some(Instant::now() + REPEAT_DELAY);
                emit(index, self.chord(index), GestureValue::Button(true));
            } else if !down && self.pressed.contains(&key) {
                emit(index, self.chord(index), GestureValue::Button(false));
                self.pressed.remove(&key);
                if self.pressed.is_empty() {
                    self.repeat_at = None;
                }
            }
        }

        fn update_thumb_buttons(
            &mut self,
            index: usize,
            mut emit: impl FnMut(usize, String, GestureValue),
        ) {
            for (thumb, (x, y, keys)) in [(2, 3, &LEFT_THUMB_KEYS), (0, 1, &RIGHT_THUMB_KEYS)]
                .into_iter()
                .enumerate()
            {
                let next = thumb_button(self.raw_axes[x], self.raw_axes[y], keys);
                let previous = std::mem::replace(&mut self.thumb_buttons[thumb], next);
                if previous == next {
                    continue;
                }
                if let Some(key) = previous {
                    self.update_button(index, key, false, &mut emit);
                }
                if let Some(key) = next {
                    self.update_button(index, key, true, &mut emit);
                }
            }
        }

        fn repeat(
            &mut self,
            index: usize,
            now: Instant,
            mut emit: impl FnMut(usize, String, GestureValue),
        ) {
            if self.repeat_at.is_some_and(|repeat| now >= repeat) {
                self.repeat_at = Some(now + SAMPLE_PERIOD);
                emit(index, self.chord(index), GestureValue::Button(true));
            }
        }

        fn sample(
            &mut self,
            index: usize,
            settings: Preferences,
            elapsed: f64,
            mut emit: impl FnMut(usize, String, GestureValue),
        ) {
            for (axis, name) in AXES.into_iter().enumerate() {
                let raw = self.raw_axes[axis];
                let previous = std::mem::replace(&mut self.sampled_axes[axis], raw);
                if raw == previous {
                    continue;
                }
                let (dead_zone, stick) = match axis {
                    0 | 1 => (settings.right_dead_zone, true),
                    2 | 3 => (settings.left_dead_zone, true),
                    _ => (settings.trigger_dead_zone, false),
                };
                let value = normalize(raw, dead_zone, stick);
                let delta = (value - normalize(previous, dead_zone, stick)).clamp(-1.0, 1.0);
                if delta != 0.0 {
                    emit(
                        index,
                        format!("{index}/{name}"),
                        GestureValue::Axis {
                            value,
                            delta,
                            elapsed,
                        },
                    );
                }
            }
        }
    }

    fn thumb_button(x: f64, y: f64, keys: &[ButtonKey; 8]) -> Option<ButtonKey> {
        // A digital stroke needs deliberate movement independently of the
        // dead zones used to scale analog axis gestures.
        fn direction(axis: f64) -> i8 {
            if axis > 0.5 {
                1
            } else if axis < -0.5 {
                -1
            } else {
                0
            }
        }

        let index = match (direction(x), direction(y)) {
            (0, 1) => 0,
            (0, -1) => 1,
            (1, 0) => 2,
            (-1, 0) => 3,
            (-1, 1) => 4,
            (1, 1) => 5,
            (1, -1) => 6,
            (-1, -1) => 7,
            _ => return None,
        };
        Some(keys[index])
    }

    fn button_key(button: Button) -> Option<ButtonKey> {
        Some(match button {
            Button::South => (0x00, "A"),
            Button::East => (0x01, "B"),
            Button::West => (0x02, "X"),
            Button::North => (0x03, "Y"),
            Button::RightTrigger => (0x04, "RightShoulder"),
            Button::LeftTrigger => (0x05, "LeftShoulder"),
            Button::LeftTrigger2 => (0x06, "LeftTrigger"),
            Button::RightTrigger2 => (0x07, "RightTrigger"),
            Button::DPadUp => (0x10, "DirectionalPadUp"),
            Button::DPadDown => (0x11, "DirectionalPadDown"),
            Button::DPadLeft => (0x12, "DirectionalPadLeft"),
            Button::DPadRight => (0x13, "DirectionalPadRight"),
            Button::Start => (0x14, "Start"),
            Button::Select => (0x15, "Back"),
            Button::LeftThumb => (0x16, "LeftThumbPress"),
            Button::RightThumb => (0x17, "RightThumbPress"),
            _ => return None,
        })
    }

    fn normalize(raw: f64, dead_zone: f64, stick: bool) -> f64 {
        if dead_zone >= 1.0 || !raw.is_finite() {
            return if stick { 0.5 } else { 0.0 };
        }
        if stick {
            let magnitude = rfp_core::math::unlerp(dead_zone, 1.0, raw.abs());
            0.5 + 0.5 * magnitude.copysign(raw)
        } else {
            rfp_core::math::unlerp(dead_zone, 1.0, raw)
        }
    }

    fn observe(
        hardware: &mut Gilrs,
        pads: &mut [Pad; 4],
        epoch: u64,
        activity: &mut watch::Receiver<Option<u64>>,
        settings: &watch::Receiver<Preferences>,
        canceled: &CancellationToken,
        send: impl Fn(usize, String, GestureValue),
    ) {
        let mut last = Instant::now();
        while !canceled.is_cancelled() && *activity.borrow_and_update() == Some(epoch) {
            for attempt in 0..256 {
                let event = if attempt == 0 {
                    hardware.next_event_blocking(Some(SAMPLE_PERIOD.saturating_sub(last.elapsed())))
                } else {
                    hardware.next_event()
                };
                let Some(event) = event else { break };
                let Some(event) = event.filter_ev(&axis_dpad_to_button, hardware) else {
                    continue;
                };
                if let Some(index) = find_pad(pads, event) {
                    hardware.update(&event);
                    pads[index].apply(event.event, index, &send);
                }
            }

            let now = Instant::now();
            let elapsed = now.saturating_duration_since(last);
            if elapsed >= SAMPLE_PERIOD {
                last = now;
                for (index, pad) in pads.iter_mut().enumerate() {
                    pad.update_thumb_buttons(index, &send);
                    pad.repeat(index, now, &send);
                    pad.sample(index, *settings.borrow(), elapsed.as_secs_f64(), &send);
                }
                hardware.inc();
            }
        }
    }

    fn find_pad(pads: &mut [Pad; 4], event: Event) -> Option<usize> {
        if let Some(index) = pads.iter().position(|pad| pad.id == Some(event.id)) {
            return Some(index);
        }
        if event.event == EventType::Disconnected {
            return None;
        }
        let index = pads.iter().position(|pad| pad.id.is_none())?;
        pads[index].id = Some(event.id);
        Some(index)
    }

    pub(in crate::app::shortcuts) struct Monitor {
        canceled: CancellationToken,
        _thread: AbortOnDropHandle<()>,
    }

    impl Drop for Monitor {
        fn drop(&mut self) {
            self.canceled.cancel();
        }
    }

    pub(in crate::app::shortcuts) fn monitor(input: &ShortcutInput, runtime: &Handle) -> Monitor {
        let mut activity = input.gamepad_activity.subscribe();
        let settings = input.gamepad_preferences.subscribe();
        let events = input.events.clone();
        let scheduler = runtime.clone();
        let canceled = CancellationToken::new();
        let stop = canceled.clone();
        let thread = AbortOnDropHandle::new(runtime.spawn_blocking(move || {
            loop {
                let activation = scheduler.block_on(async {
                    tokio::select! {
                        _ = stop.cancelled() => None,
                        next = activity.wait_for(Option::is_some) => next.ok().and_then(|next| *next),
                    }
                });
                let Some(epoch) = activation else { return };
                let mut hardware = match GilrsBuilder::new().with_default_filters(false).set_update_state(false).build() {
                    Ok(hardware) => hardware,
                    Err(error) => {
                        eprintln!("Cannot read desktop gamepad shortcuts: {error}");
                        if !scheduler.block_on(async {
                            tokio::select! {
                                _ = stop.cancelled() => false,
                                change = activity.changed() => change.is_ok(),
                            }
                        }) {
                            return;
                        }
                        continue;
                    }
                };
                let mut pads: [Pad; 4] = Default::default();
                for (slot, (id, _)) in pads.iter_mut().zip(hardware.gamepads()) {
                    slot.id = Some(id);
                }
                observe(&mut hardware, &mut pads, epoch, &mut activity, &settings, &stop, |index, name, value| {
                    let _ = events.send(InputGesture {
                        owner: InputOwner::Gamepad(index as u8),
                        name,
                        value,
                        received_at: Instant::now(),
                        editor_generation: epoch,
                    });
                });
            }
        }));
        Monitor {
            canceled,
            _thread: thread,
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn thumb_switch_releases_previous_direction_and_rest_preserves_held_buttons() {
            let mut pad = Pad::default();
            let mut observed = Vec::new();
            let mut emit = |_, name, state| observed.push((name, state));
            pad.update_button(0, (0, "A"), true, &mut emit);
            pad.raw_axes[0] = 0.8;
            pad.update_thumb_buttons(0, &mut emit);
            pad.raw_axes[1] = -0.8;
            pad.update_thumb_buttons(0, &mut emit);
            pad.raw_axes = [0.0; 6];
            pad.update_thumb_buttons(0, &mut emit);
            pad.update_button(0, (0, "A"), false, &mut emit);
            let emitted: Vec<_> = observed.iter().map(|(name, _)| name.as_str()).collect();
            assert_eq!(
                emitted,
                [
                    "0/A",
                    "0/A",
                    "0/A, RightThumbRight",
                    "0/A, RightThumbRight",
                    "0/A",
                    "0/A, RightThumbDownRight",
                    "0/A, RightThumbDownRight",
                    "0/A"
                ]
            );
            assert!(matches!(observed[2].1, GestureValue::Button(true)));
            assert!(matches!(observed[3].1, GestureValue::Button(false)));
            assert!(matches!(observed[5].1, GestureValue::Button(true)));
            assert!(matches!(observed[6].1, GestureValue::Button(false)));
            assert!(pad.pressed.is_empty() && pad.repeat_at.is_none());
        }

        #[test]
        fn signed_stick_and_unsigned_trigger_use_independent_dead_zones() {
            assert_eq!(normalize(-1.0, 0.2, true), 0.0);
            assert_eq!(normalize(1.0, 0.2, true), 1.0);
            assert_eq!(normalize(-0.2, 0.2, true), 0.5);
            assert_eq!(normalize(0.75, 0.5, false), 0.5);
            assert_eq!(normalize(1.0, 1.0, true), 0.5);
        }
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
pub(super) use input::{Monitor, monitor};
