use std::io;

use serde::{Deserialize, Serialize};

pub(super) mod editor;

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default)]
pub(in crate::app) struct Preferences {
    pub width: u32,
    pub height: u32,
    pub wheel_width: u32,
    pub wheel_height: u32,
    pub update_rate: u16,
    pub logging: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            width: 500,
            height: 500,
            wheel_width: 10,
            wheel_height: 20,
            update_rate: 125,
            logging: false,
        }
    }
}

impl Preferences {
    pub(in crate::app) const ZONE_RANGE: std::ops::RangeInclusive<u32> = 1..=i32::MAX as u32;
    pub(in crate::app) const RATE_RANGE: std::ops::RangeInclusive<u16> = 30..=1000;

    pub fn validate(self) -> io::Result<()> {
        if [self.width, self.height, self.wheel_width, self.wheel_height]
            .into_iter()
            .any(|value| !Self::ZONE_RANGE.contains(&value))
            || !Self::RATE_RANGE.contains(&self.update_rate)
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "mouse zones and update rate are out of range",
            ));
        }
        Ok(())
    }

    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
mod position {
    use super::{super::GestureValue, Preferences};
    use std::time::{Duration, Instant};

    pub(super) struct Position {
        axes: [f64; 2],
        wheels: [f64; 2],
        pending: [f64; 2],
        last: Option<Instant>,
    }

    impl Default for Position {
        fn default() -> Self {
            Self {
                axes: [0.5; 2],
                wheels: [0.5; 2],
                pending: [0.0; 2],
                last: None,
            }
        }
    }

    impl Position {
        pub(super) fn update(
            &mut self,
            settings: Preferences,
            motion: [f64; 2],
            scroll: [f64; 2],
            now: Instant,
            mut send: impl FnMut(&'static str, GestureValue),
        ) {
            let wheel_zones = [settings.wheel_height, settings.wheel_width];
            for (index, axis) in ["MouseWheel", "MouseHorizontalWheel"]
                .into_iter()
                .enumerate()
            {
                if scroll[index] != 0.0 {
                    let delta = normalized(scroll[index], wheel_zones[index]);
                    self.wheels[index] = (self.wheels[index] + delta).clamp(0.0, 1.0);
                    send(axis, gesture(self.wheels[index], delta));
                }
            }

            let delta = [
                normalized(motion[0], settings.width),
                normalized(motion[1], settings.height),
            ];
            self.axes[0] = (self.axes[0] + delta[0]).clamp(0.0, 1.0);
            // The original virtual Y sample is relative to the updated X.
            self.axes[1] = (self.axes[0] + delta[1]).clamp(0.0, 1.0);
            for (accumulated, delta) in self.pending.iter_mut().zip(delta) {
                *accumulated += delta;
            }
            let interval = Duration::from_secs_f64(1.0 / f64::from(settings.update_rate));
            if self
                .last
                .is_some_and(|last| now.saturating_duration_since(last) < interval)
            {
                return;
            }
            for (index, axis) in ["X", "Y"].into_iter().enumerate() {
                let delta = std::mem::take(&mut self.pending[index]);
                if delta != 0.0 {
                    send(axis, gesture(self.axes[index], delta));
                }
            }
            self.last = Some(now);
        }

        pub(super) fn reset_pending(&mut self) {
            self.pending = [0.0; 2];
            self.last = None;
        }
    }

    fn normalized(value: f64, zone: u32) -> f64 {
        (value / f64::from(zone)).clamp(-1.0, 1.0)
    }

    fn gesture(value: f64, delta: f64) -> GestureValue {
        GestureValue::Axis {
            value,
            delta,
            elapsed: 0.0,
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn mouse_and_scroll_apply_the_original_zones_clamping_and_period() {
            let mut position = Position::default();
            let settings = Preferences::default();
            let start = Instant::now();
            let mut output = Vec::new();
            let mut record = |axis, event: GestureValue| {
                if let GestureValue::Axis {
                    value,
                    delta,
                    elapsed,
                } = event
                {
                    output.push((axis, value.to_bits(), delta.to_bits(), elapsed.to_bits()));
                }
            };
            position.update(settings, [125.0, -250.0], [1.0, -2.5], start, &mut record);
            position.update(
                settings,
                [5000.0, 0.0],
                [0.0, 0.0],
                start + Duration::from_millis(1),
                &mut record,
            );
            position.update(
                settings,
                [0.0, 0.0],
                [0.0, 0.0],
                start + Duration::from_millis(8),
                &mut record,
            );
            let expected = [
                ("MouseWheel", 0.55_f64, 0.05_f64),
                ("MouseHorizontalWheel", 0.25, -0.25),
                ("X", 0.75, 0.25),
                ("Y", 0.25, -0.5),
                ("X", 1.0, 1.0),
            ];
            assert_eq!(
                output,
                expected.map(|(axis, value, delta)| (
                    axis,
                    value.to_bits(),
                    delta.to_bits(),
                    0.0_f64.to_bits()
                )),
            );
        }
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
use position::Position;
#[cfg(target_os = "linux")]
pub(super) mod wayland;

/// Raw pointer input from X11 or Quartz, whichever window is focused.
#[cfg(any(target_os = "linux", target_os = "macos"))]
mod raw {
    use std::time::Instant;

    use tokio::runtime::Handle;
    use tokio_util::task::AbortOnDropHandle;

    use super::Position;
    #[cfg(target_os = "macos")]
    use crate::app::macos::input::{Pointer, PointerEvent};
    use crate::app::shortcuts::{GestureValue, InputGesture, InputOwner, ShortcutInput};
    #[cfg(target_os = "linux")]
    use crate::app::x11::pointer::{Pointer, PointerEvent};

    pub(in crate::app::shortcuts) fn monitor(
        input: &ShortcutInput,
        runtime: &Handle,
    ) -> AbortOnDropHandle<()> {
        let mut activity = input.mouse_activity.subscribe();
        let settings = input.mouse_preferences.subscribe();
        let events = input.events.clone();
        AbortOnDropHandle::new(runtime.spawn(async move {
            let mut position = Position::default();
            loop {
                let epoch = match activity.wait_for(Option::is_some).await {
                    Ok(active) => match *active {
                        Some(epoch) => epoch,
                        None => continue,
                    },
                    Err(_) => return,
                };
                position.reset_pending();
                let send = |name: &'static str, value| {
                    let _ = events.send(InputGesture {
                        owner: InputOwner::Mouse,
                        name: name.to_owned(),
                        value,
                        received_at: Instant::now(),
                        editor_generation: epoch,
                    });
                };
                let result = async {
                    let mut pointer = Pointer::connect()?;
                    loop {
                        tokio::select! {
                            biased;
                            _ = activity.changed() => return Ok::<_, std::io::Error>(()),
                            event = pointer.next() => {
                                let (motion, scroll) = match event? {
                                    PointerEvent::Button(name, pressed) => {
                                        send(name, GestureValue::Button(pressed));
                                        ([0.0; 2], [0.0; 2])
                                    }
                                    PointerEvent::Motion { delta, wheel } => (delta, wheel),
                                    PointerEvent::TopologyChanged => {
                                        send("", GestureValue::SourceDisconnected);
                                        position.reset_pending();
                                        continue;
                                    }
                                };
                                position.update(*settings.borrow(), motion, scroll, Instant::now(), send);
                            }
                        }
                    }
                }.await;
                if let Err(error) = result {
                    send("", GestureValue::SourceDisconnected);
                    eprintln!("Cannot read desktop mouse shortcuts: {error}");
                    if activity.changed().await.is_err() {
                        return;
                    }
                }
            }
        }))
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
pub(super) use raw::monitor;
