use std::time::{Duration, Instant};

#[derive(Debug, Default)]
pub(super) struct ClickSequence {
    pressed: bool,
    released: u32,
    deadline: Option<Instant>,
}

use super::TimerChange;

impl ClickSequence {
    pub fn update(&mut self, pressed: bool, received: Instant, interval: Duration) -> TimerChange {
        match (self.pressed, pressed) {
            (false, true) => {
                self.pressed = true;
                self.deadline = None;
                TimerChange::Cancel
            }
            (true, false) => {
                self.pressed = false;
                self.released = self.released.saturating_add(1);
                let deadline = received + interval;
                self.deadline = Some(deadline);
                TimerChange::Arm(deadline)
            }
            _ => TimerChange::Unchanged,
        }
    }

    pub fn complete(&mut self, now: Instant, count: u32) -> bool {
        if self.deadline.is_some_and(|deadline| now >= deadline) {
            self.deadline = None;
            return std::mem::take(&mut self.released) == count;
        }
        false
    }

    pub fn is_pressed(&self) -> bool {
        self.pressed
    }

    pub fn deadline(&self) -> Option<Instant> {
        self.deadline
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_clicks_dispatch_once_after_the_last_release() {
        let first = Instant::now();
        let interval = Duration::from_millis(200);
        let gap = Duration::from_millis(50);
        let mut state = ClickSequence::default();
        assert!(matches!(
            state.update(true, first, interval),
            TimerChange::Cancel
        ));
        assert!(matches!(
            state.update(true, first, interval),
            TimerChange::Unchanged
        ));
        let first_release = first + gap;
        assert!(matches!(
            state.update(false, first_release, interval),
            TimerChange::Arm(_)
        ));
        let second_press = first_release + gap;
        assert!(!state.complete(second_press, 2));
        assert!(matches!(
            state.update(true, second_press, interval),
            TimerChange::Cancel
        ));
        assert_eq!(state.deadline(), None);
        let second_release = second_press + gap;
        let next = second_release + interval;
        assert!(matches!(
            state.update(false, second_release, interval),
            TimerChange::Arm(deadline) if deadline == next
        ));
        assert!(!state.complete(next - Duration::from_millis(1), 2));
        assert!(state.complete(next, 2));
        assert!(!state.complete(next, 2));
    }

    #[test]
    fn release_without_press_and_extra_clicks_do_not_trigger() {
        let start = Instant::now();
        let interval = Duration::from_millis(200);
        let mut state = ClickSequence::default();
        assert!(matches!(
            state.update(false, start, interval),
            TimerChange::Unchanged
        ));
        for offset in [0, 50] {
            let press = start + Duration::from_millis(offset);
            state.update(true, press, interval);
            state.update(false, press + Duration::from_millis(10), interval);
        }
        let next = start + Duration::from_millis(60) + interval;
        assert_eq!(state.deadline(), Some(next));
        assert!(!state.complete(next, 1));
        let second = next + interval;
        state.update(true, second, interval);
        state.update(false, second, interval);
        assert!(state.complete(second + interval, 1));
    }
}
