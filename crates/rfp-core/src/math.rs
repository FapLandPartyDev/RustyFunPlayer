//! Upstream interpolation formulas. Operation order is intentionally preserved for parity.
//!
//! Derived from MultiFunPlayer 1.32.1, Common/Utils/MathUtils.cs (MIT, Yoooi).

use serde::{Deserialize, Serialize};

use crate::keyframes::Keyframe;

mod nan;

#[cfg(test)]
mod tests;

/// .NET record equality uses Double.Equals: all NaNs compare equal and zero signs do not matter.
pub(crate) fn number_eq(left: f64, right: f64) -> bool {
    left == right || (left.is_nan() && right.is_nan())
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Interpolation {
    Linear,
    #[default]
    Pchip,
    Makima,
    Step,
}

pub fn lerp(from: f64, to: f64, position: f64) -> f64 {
    let distance = to - from;
    let result = from + distance * position.clamp(0.0, 1.0);
    if result.is_nan() {
        // Original .NET interpolation preserves an endpoint's payload ahead
        // of the interpolation parameter. LLVM may choose another register.
        nan::lerp(from, to, position)
    } else {
        result
    }
}

pub(crate) fn add_left_nan(left: f64, right: f64) -> f64 {
    let result = left + right;
    if result.is_nan() {
        nan::first(&[left, right], result)
    } else {
        result
    }
}

pub(crate) fn add_right_nan(left: f64, right: f64) -> f64 {
    let result = left + right;
    if result.is_nan() {
        nan::first(&[right, left], result)
    } else {
        result
    }
}

pub(crate) fn multiply_right_nan(left: f64, right: f64) -> f64 {
    let result = left * right;
    if result.is_nan() {
        nan::first(&[right, left], result)
    } else {
        result
    }
}

pub fn unlerp(from: f64, to: f64, position: f64) -> f64 {
    ((position - from) / (to - from)).clamp(0.0, 1.0)
}

pub fn cubic_hermite(from: Keyframe, to: Keyframe, slope_from: f64, slope_to: f64, x: f64) -> f64 {
    let duration = to.position - from.position;
    let elapsed = x - from.position;
    let fraction = elapsed / duration;
    let remaining = 1.0 - fraction;
    let result =
        remaining * remaining * (from.value * (1.0 + 2.0 * fraction) + slope_from * elapsed)
            + fraction
                * fraction
                * (to.value * (3.0 - 2.0 * fraction) - duration * slope_to * remaining);
    if result.is_nan() {
        nan::hermite(from, to, slope_from, slope_to, x)
    } else {
        result
    }
}

pub(crate) fn linear(from: Keyframe, to: Keyframe, position: f64) -> f64 {
    let fraction = (position - from.position) / (to.position - from.position);
    // `lerp` inlined with one NaN test: any NaN from it reaches `nan::linear`.
    let result = from.value + (to.value - from.value) * fraction.clamp(0.0, 1.0);
    if result.is_nan() {
        nan::linear(from, to, position)
    } else {
        result
    }
}

pub(crate) fn pchip(points: [Keyframe; 4], position: f64) -> f64 {
    let (left, right) = pchip_slopes(points);
    cubic_hermite(points[1], points[2], left, right, position)
}

pub(crate) fn pchip_slopes(points: [Keyframe; 4]) -> (f64, f64) {
    let [a, b, c, d] = points;
    let previous_duration = b.position - a.position;
    let previous_slope = (b.value - a.value) / previous_duration;
    let duration = c.position - b.position;
    let slope = (c.value - b.value) / duration;
    let first_weight = 2.0 * duration + previous_duration;
    let second_weight = duration + 2.0 * previous_duration;
    let mut left =
        (first_weight + second_weight) / (first_weight / previous_slope + second_weight / slope);
    if !left.is_finite() || slope * previous_slope < 0.0 {
        left = 0.0;
    }
    let next_duration = d.position - c.position;
    let next_slope = (d.value - c.value) / next_duration;
    let first_weight = 2.0 * next_duration + duration;
    let second_weight = next_duration + 2.0 * duration;
    let mut right =
        (first_weight + second_weight) / (first_weight / slope + second_weight / next_slope);
    if !right.is_finite() || next_slope * slope < 0.0 {
        right = 0.0;
    }
    (left, right)
}

pub(crate) fn makima(points: [Keyframe; 6], position: f64) -> f64 {
    let (left, right) = makima_slopes(points);
    cubic_hermite(points[2], points[3], left, right, position)
}

pub(crate) fn makima_slopes(points: [Keyframe; 6]) -> (f64, f64) {
    let [a, b, c, d, e, f] = points;
    let m4 = (f.value - e.value) / (f.position - e.position);
    let m3 = (e.value - d.value) / (e.position - d.position);
    let m2 = (d.value - c.value) / (d.position - c.position);
    let m1 = (c.value - b.value) / (c.position - b.position);
    let m0 = (b.value - a.value) / (b.position - a.position);
    let w11 = (m3 - m2).abs() + (m3 + m2).abs() / 2.0;
    let w12 = (m1 - m0).abs() + (m1 + m0).abs() / 2.0;
    let mut left = (w11 * m1 + w12 * m2) / (w11 + w12);
    if !left.is_finite() {
        left = 0.0;
    }
    let w21 = (m4 - m3).abs() + (m4 + m3).abs() / 2.0;
    let w22 = (m2 - m1).abs() + (m2 + m1).abs() / 2.0;
    let mut right = (w21 * m2 + w22 * m3) / (w21 + w22);
    if !right.is_finite() {
        right = 0.0;
    }
    (left, right)
}
