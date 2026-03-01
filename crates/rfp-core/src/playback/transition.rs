use crate::math;

use super::UNDEFINED;

/// The original external-value transition, including append and completion semantics.
#[derive(Clone, Copy, Debug, Default)]
pub struct Transition {
    current: f64,
    from: f64,
    to: f64,
    duration: f64,
    time: f64,
    initialized: bool,
    /// Whether the axis follows this transition over its script and motion
    /// provider, as it does motion from another program.
    overrides: bool,
}

impl Transition {
    pub fn is_initialized(&self) -> bool {
        self.initialized
    }

    pub fn is_finished(&self) -> bool {
        self.initialized && self.time >= 0.0 && self.time >= self.duration
    }

    pub fn overrides(&self) -> bool {
        self.overrides
    }

    pub fn set(&mut self, from: f64, to: f64, duration: f64) {
        self.set_with_priority(from, to, duration, false);
    }

    pub fn set_with_priority(&mut self, from: f64, to: f64, duration: f64, overrides: bool) {
        self.overrides = overrides;
        self.initialized = true;
        self.current = from;
        self.from = from;
        self.to = to;
        self.duration = duration;
        self.time = -1.0;
    }

    pub fn append(&mut self, offset: f64, duration: f64) {
        if !self.initialized {
            return;
        }
        self.from = self.current;
        self.to += offset;
        self.duration += duration - self.time;
        self.time = -1.0;
    }

    /// Completion returns the target once. Inactive/finished transitions return NaN.
    pub fn update(&mut self, elapsed: f64) -> f64 {
        if !self.initialized || self.is_finished() {
            return UNDEFINED;
        }
        let next = if self.time < 0.0 {
            elapsed
        } else {
            self.time + elapsed
        };
        let at_end = self.time < self.duration && next >= self.duration;
        self.time = next;
        if at_end {
            self.initialized = false;
            return self.to;
        }
        self.current = math::lerp(
            self.from,
            self.to,
            (self.time / self.duration).clamp(0.0, 1.0),
        );
        self.current
    }
}
