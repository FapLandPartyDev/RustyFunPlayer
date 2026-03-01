//! Preserve original arithmetic payload choices independently of LLVM register allocation.
//!
//! Only NaN results enter this path. The ordinary formulas keep their original
//! operation order and exact finite/signed-zero results.

use crate::keyframes::Keyframe;

#[cold]
pub(super) fn first(values: &[f64], fallback: f64) -> f64 {
    for value in values {
        if value.is_nan() {
            // Arithmetic quiets signaling NaNs without changing sign/payload.
            return f64::from_bits(value.to_bits() | 0x0008_0000_0000_0000);
        }
    }
    // With no NaN input, an invalid operation generates the original x64
    // runtime's negative quiet NaN. ARM's default generated sign differs.
    if fallback.is_nan() {
        f64::from_bits(0xfff8_0000_0000_0000)
    } else {
        fallback
    }
}

fn add(left: f64, right: f64) -> f64 {
    first(&[left, right], left + right)
}
fn subtract(left: f64, right: f64) -> f64 {
    first(&[left, right], left - right)
}
fn multiply(left: f64, right: f64) -> f64 {
    first(&[left, right], left * right)
}
fn divide(left: f64, right: f64) -> f64 {
    first(&[left, right], left / right)
}

#[cold]
pub(super) fn lerp(from: f64, to: f64, position: f64) -> f64 {
    let distance = subtract(to, from);
    let scaled = multiply(distance, position.clamp(0.0, 1.0));
    add(scaled, from)
}

#[cold]
pub(super) fn linear(from: Keyframe, to: Keyframe, position: f64) -> f64 {
    let elapsed = subtract(position, from.position);
    let duration = subtract(to.position, from.position);
    lerp(from.value, to.value, divide(elapsed, duration))
}

#[cold]
pub(super) fn hermite(from: Keyframe, to: Keyframe, slope_from: f64, slope_to: f64, x: f64) -> f64 {
    // Replay the original .NET 9 FullOpts source-operand order. In particular,
    // the final add puts the right term first: its generated NaN can outrank
    // even a marked NaN in the left endpoint. Raw-argument priority is insufficient.
    let duration = subtract(to.position, from.position);
    let elapsed = subtract(x, from.position);
    let fraction = divide(elapsed, duration);
    let remaining = subtract(1.0, fraction);
    let twice = add(fraction, fraction);
    let right_inner = subtract(
        multiply(subtract(3.0, twice), to.value),
        multiply(multiply(duration, slope_to), remaining),
    );
    let right = multiply(right_inner, multiply(fraction, fraction));
    let left_inner = add(
        multiply(slope_from, elapsed),
        multiply(add(twice, 1.0), from.value),
    );
    let left = multiply(left_inner, multiply(remaining, remaining));
    add(right, left)
}
