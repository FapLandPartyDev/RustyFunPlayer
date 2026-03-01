//! Original update-rate and polling-error accounting; storage is reused after axis registration.

use std::collections::HashMap;

use crate::{axis::AxisId, math};

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug)]
pub struct FixedUpdateStats {
    time: f64,
    count: i32,
    peak_jitter: i32,
    average_rate: i32,
    jitter: i32,
}

impl Default for FixedUpdateStats {
    fn default() -> Self {
        Self {
            time: 0.0,
            count: 0,
            peak_jitter: i32::MIN,
            average_rate: 0,
            jitter: 0,
        }
    }
}

impl FixedUpdateStats {
    pub fn average_rate(&self) -> i32 {
        self.average_rate
    }
    pub fn jitter(&self) -> i32 {
        self.jitter
    }

    pub fn update(&mut self, interval_milliseconds: i32, elapsed: f64) {
        self.time += elapsed;
        self.count = self.count.wrapping_add(1);
        let difference = (1000.0 / f64::from(interval_milliseconds) - 1.0 / elapsed).abs();
        self.peak_jitter = self.peak_jitter.max(difference.round_ties_even() as i32);
        if self.time > 0.25 {
            self.jitter = self.peak_jitter;
            self.average_rate =
                (1.0 / (self.time / f64::from(self.count))).round_ties_even() as i32;
            self.time = 0.0;
            self.count = 0;
            self.peak_jitter = i32::MIN;
        }
    }
}

#[derive(Debug)]
pub struct PolledUpdateStats {
    previous_duration: HashMap<AxisId, f64>,
    errors: [f64; 25],
    start: usize,
    length: usize,
    average_error_milliseconds: f64,
}

impl Default for PolledUpdateStats {
    fn default() -> Self {
        Self::new([])
    }
}

impl PolledUpdateStats {
    /// Preseed configured axes to avoid allocation on their first event.
    pub fn new(axes: impl IntoIterator<Item = AxisId>) -> Self {
        Self {
            previous_duration: axes.into_iter().map(|axis| (axis, f64::NAN)).collect(),
            errors: [0.0; 25],
            start: 0,
            length: 0,
            average_error_milliseconds: 0.0,
        }
    }

    pub fn average_error_milliseconds(&self) -> f64 {
        self.average_error_milliseconds
    }

    pub fn update(&mut self, axis: AxisId, duration: f64, elapsed: f64) {
        let previous = self.previous_duration.insert(axis, duration);
        let Some(previous) = previous.filter(|duration| duration.is_finite()) else {
            return;
        };
        let index = (self.start + self.length) % self.errors.len();
        self.errors[index] = elapsed - previous;
        if self.length < self.errors.len() {
            self.length += 1;
        } else {
            self.start = (self.start + 1) % self.errors.len();
        }

        // Queue<double>.Average starts with its first element. Recompute in
        // order: a rolling sum changes rounding and cannot recover from NaN.
        let mut sum = self.errors[self.start];
        for offset in 1..self.length {
            sum = math::add_left_nan(sum, self.errors[(self.start + offset) % self.errors.len()]);
        }
        self.average_error_milliseconds = sum / self.length as f64 * 1000.0;
    }
}
