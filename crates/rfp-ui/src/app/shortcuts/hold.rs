use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum HoldMode {
    OnRelease,
    WhileHolding,
}

impl HoldMode {
    pub const ALL: [Self; 2] = [Self::OnRelease, Self::WhileHolding];

    /// The name of the mode in the original settings.
    pub const fn name(self) -> &'static str {
        match self {
            Self::OnRelease => "OnRelease",
            Self::WhileHolding => "WhileHolding",
        }
    }

    pub fn label(self) -> String {
        let tr = crate::i18n::tr();
        match self {
            Self::OnRelease => tr.msg_shortcut_hold_on_release(),
            Self::WhileHolding => tr.msg_shortcut_hold_while_holding(),
        }
    }
}

#[derive(Debug, Default)]
pub(super) struct HoldSequence {
    pressed_at: Option<Instant>,
    deadline: Option<Instant>,
}

pub(super) struct HoldUpdate {
    pub(crate) timer: super::TimerChange,
    pub(crate) invoke: bool,
}

impl HoldSequence {
    pub fn update(
        &mut self,
        pressed: bool,
        received: Instant,
        minimum_ms: u32,
        maximum_ms: i32,
        mode: HoldMode,
    ) -> HoldUpdate {
        use super::TimerChange;

        let minimum = Duration::from_millis(u64::from(minimum_ms));
        let mut invoke = false;
        let timer = match (self.pressed_at, pressed) {
            (None, true) => {
                self.pressed_at = Some(received);
                if mode == HoldMode::WhileHolding {
                    let deadline = received + minimum;
                    self.deadline = Some(deadline);
                    TimerChange::Arm(deadline)
                } else {
                    TimerChange::Unchanged
                }
            }
            (Some(start), false) => {
                self.pressed_at = None;
                if mode == HoldMode::WhileHolding {
                    self.deadline = None;
                    TimerChange::Cancel
                } else {
                    let duration = received.saturating_duration_since(start);
                    let maximum = u32::try_from(maximum_ms)
                        .ok()
                        .filter(|maximum| *maximum > minimum_ms)
                        .map(|maximum| Duration::from_millis(u64::from(maximum)));
                    invoke = duration >= minimum && maximum.is_none_or(|limit| duration <= limit);
                    TimerChange::Unchanged
                }
            }
            _ => TimerChange::Unchanged,
        };
        HoldUpdate { timer, invoke }
    }

    pub fn complete(&mut self, now: Instant) -> bool {
        if self.deadline.is_some_and(|deadline| now >= deadline) {
            self.deadline = None;
            return true;
        }
        false
    }

    pub fn is_pressed(&self) -> bool {
        self.pressed_at.is_some()
    }

    pub fn deadline(&self) -> Option<Instant> {
        self.deadline
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::shortcuts::TimerChange;

    #[test]
    fn on_release_uses_inclusive_limits_and_the_first_press() {
        let start = Instant::now();
        for (elapsed, maximum, invoke) in [
            (99, 200, false),
            (100, 200, true),
            (200, 200, true),
            (201, 200, false),
            (201, 100, true),
            (201, 99, true),
            (201, -1, true),
        ] {
            let mut state = HoldSequence::default();
            let mode = HoldMode::OnRelease;
            assert!(!state.update(false, start, 100, maximum, mode).invoke);
            assert!(!state.update(true, start, 100, maximum, mode).invoke);
            assert!(
                !state
                    .update(true, start + Duration::from_millis(50), 100, maximum, mode)
                    .invoke
            );
            let release = start + Duration::from_millis(elapsed);
            assert_eq!(
                state.update(false, release, 100, maximum, mode).invoke,
                invoke
            );
            assert!(!state.update(false, release, 100, maximum, mode).invoke);
        }
    }

    #[test]
    fn while_holding_cancels_and_fires_only_once_per_press() {
        let start = Instant::now();
        let mode = HoldMode::WhileHolding;
        let mut state = HoldSequence::default();
        let deadline = start + Duration::from_millis(100);
        assert!(matches!(
            state.update(true, start, 100, 101, mode).timer,
            TimerChange::Arm(value) if value == deadline
        ));
        let before_deadline = deadline - Duration::from_millis(1);
        assert!(!state.complete(before_deadline));
        assert!(matches!(
            state.update(false, before_deadline, 100, 101, mode).timer,
            TimerChange::Cancel
        ));
        assert!(!state.complete(deadline));
        let second = deadline + Duration::from_millis(100);
        state.update(true, deadline, 100, 101, mode);
        assert!(matches!(
            state.update(true, before_deadline, 100, 101, mode).timer,
            TimerChange::Unchanged
        ));
        assert_eq!(state.deadline(), Some(second));
        assert!(state.complete(second));
        assert!(!state.complete(second));
        assert!(!state.update(false, second, 100, 101, mode).invoke);
    }
}
