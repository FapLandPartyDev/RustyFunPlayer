//! Turns an axis script into the actions the Handy plays, with the axis's
//! interpolation, speed limit, transform and range already applied, so the
//! device's straight lines between points reproduce the axis output.

use rfp_core::{
    keyframes::Keyframes,
    math::{self, Interpolation},
    output::AxisOutputSettings,
};
use serde::Serialize;

use super::{super::HandyError, Transform};

/// Sampling step for scripts that straight lines between keyframes do not
/// reproduce.
const STEP_MS: u64 = 20;
/// Largest position error, in device units, that merging points may add.
const TOLERANCE: f64 = 0.5;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub(super) struct Action {
    pub(super) at: u64,
    pub(super) pos: u8,
}

/// Everything besides the keyframes that shapes the uploaded script.
#[derive(Clone, Copy, Debug)]
pub(super) struct Shape {
    pub(super) range: AxisOutputSettings,
    pub(super) transform: Transform,
    pub(super) interpolation: Interpolation,
    /// Axis units per second, as the axis's speed limit applies them.
    pub(super) speed_limit: Option<f64>,
}

impl PartialEq for Shape {
    fn eq(&self, other: &Self) -> bool {
        self.range.minimum.to_bits() == other.range.minimum.to_bits()
            && self.range.maximum.to_bits() == other.range.maximum.to_bits()
            && self.transform == other.transform
            && self.interpolation == other.interpolation
            && self.speed_limit.map(f64::to_bits) == other.speed_limit.map(f64::to_bits)
    }
}

pub(super) fn render(script: &Keyframes, shape: &Shape) -> Result<Vec<Action>, HandyError> {
    let range = shape.range;
    let transform = shape.transform;
    let low = (range.minimum * 100.0).ceil();
    let high = (range.maximum * 100.0).floor();
    if low > high
        || !transform.scale.is_finite()
        || !transform.default.is_finite()
        || shape
            .speed_limit
            .is_some_and(|limit| !limit.is_finite() || limit <= 0.0)
        || script
            .iter()
            .any(|key| !key.position.is_finite() || !key.value.is_finite())
    {
        return Err(HandyError::ScriptFormat);
    }
    let device = |value: f64| {
        (math::lerp(range.minimum, range.maximum, value.clamp(0.0, 1.0)) * 100.0)
            .round()
            .clamp(low, high) as u8
    };
    let actions = if shape.interpolation == Interpolation::Linear && shape.speed_limit.is_none() {
        corners(script, |value| device(transform.apply(value)))?
    } else {
        simplify(sampled(script, *shape)?.map(|(at, value)| Action {
            at,
            pos: device(value),
        }))
    };
    if actions.len() < 2 {
        return Err(HandyError::ScriptFormat);
    }
    Ok(actions)
}

/// The keyframes themselves, which the device joins with straight lines.
fn corners(script: &Keyframes, device: impl Fn(f64) -> u8) -> Result<Vec<Action>, HandyError> {
    let mut actions: Vec<Action> = Vec::with_capacity(script.len() + 1);
    for key in script.iter().filter(|key| key.position >= 0.0) {
        let at = milliseconds(key.position).ok_or(HandyError::ScriptFormat)?;
        let action = Action {
            at,
            pos: device(key.value),
        };
        if let Some(previous) = actions.last_mut()
            && previous.at == at
        {
            *previous = action;
        } else {
            actions.push(action);
        }
    }
    let first_positive = script.index_after(0.0);
    if let Some(index) = first_positive.checked_sub(1)
        && let Some(to) = script.get(first_positive)
        && to.position > 0.0
        && actions.first().is_some_and(|action| action.at > 0)
        && let Some(value) = script.interpolate(index, 0.0, Interpolation::Linear)
    {
        actions.insert(
            0,
            Action {
                at: 0,
                pos: device(value),
            },
        );
    }
    Ok(actions)
}

/// The axis output on a fine grid and at every keyframe, from time zero or
/// the first keyframe to the last, as the playback engine produces it.
fn sampled(
    script: &Keyframes,
    shape: Shape,
) -> Result<impl Iterator<Item = (u64, f64)> + '_, HandyError> {
    let (Some(first), Some(last)) = (script.first(), script.last()) else {
        return Err(HandyError::ScriptFormat);
    };
    let start = milliseconds(first.position.max(0.0)).ok_or(HandyError::ScriptFormat)?;
    let end = milliseconds(last.position).ok_or(HandyError::ScriptFormat)?;
    if end <= start {
        return Err(HandyError::ScriptFormat);
    }
    let mut times: Vec<u64> = (start..=end).step_by(STEP_MS as usize).collect();
    times.extend(
        script
            .iter()
            .filter_map(|key| milliseconds(key.position))
            .filter(|at| (start..=end).contains(at)),
    );
    times.push(end);
    times.sort_unstable();
    times.dedup();
    let last_index = script.len() as isize - 2;
    let mut output: Option<(u64, f64)> = None;
    Ok(times.into_iter().filter_map(move |at| {
        let position = at as f64 / 1000.0;
        let index = script.index_before(position).clamp(0, last_index) as usize;
        let target =
            shape
                .transform
                .apply(script.interpolate(index, position, shape.interpolation)?);
        let value = match (output, shape.speed_limit) {
            (Some((previous_at, previous)), Some(limit)) => {
                let step = limit * (at - previous_at) as f64 / 1000.0;
                previous + (target - previous).clamp(-step, step)
            }
            _ => target,
        };
        output = Some((at, value));
        Some((at, value))
    }))
}

/// Drops points that a straight line between their neighbours passes within
/// `TOLERANCE` of. Each kept segment's slope lies in every merged point's
/// tolerance window, so no merged point strays further.
fn simplify(points: impl Iterator<Item = Action>) -> Vec<Action> {
    let mut kept = Vec::new();
    let mut points = points.peekable();
    let Some(mut anchor) = points.next() else {
        return kept;
    };
    kept.push(anchor);
    let window = |anchor: Action, point: Action| {
        let span = (point.at - anchor.at) as f64;
        let rise = f64::from(point.pos) - f64::from(anchor.pos);
        (
            (rise - TOLERANCE) / span,
            rise / span,
            (rise + TOLERANCE) / span,
        )
    };
    let mut slopes = (f64::NEG_INFINITY, f64::INFINITY);
    let mut previous = anchor;
    for point in points {
        let (low, slope, high) = window(anchor, point);
        let merged = (slopes.0.max(low), slopes.1.min(high));
        if previous != anchor && !(merged.0..=merged.1).contains(&slope) {
            kept.push(previous);
            anchor = previous;
            let (low, _, high) = window(anchor, point);
            slopes = (low, high);
        } else {
            slopes = merged;
        }
        previous = point;
    }
    if previous != anchor {
        kept.push(previous);
    }
    kept
}

pub(super) fn milliseconds(value: f64) -> Option<u64> {
    let value = (value * 1000.0).round();
    (value.is_finite() && value >= 0.0 && value < u64::MAX as f64).then_some(value as u64)
}

#[cfg(test)]
mod tests {
    use rfp_core::keyframes::Keyframe;

    use super::*;

    fn shape(interpolation: Interpolation, speed_limit: Option<f64>) -> Shape {
        Shape {
            range: AxisOutputSettings {
                enabled: true,
                minimum: 0.0,
                maximum: 1.0,
            },
            transform: Transform {
                default: 0.5,
                scale: 1.0,
                invert: false,
            },
            interpolation,
            speed_limit,
        }
    }

    fn stroke() -> Keyframes {
        Keyframes::from_frames([
            Keyframe::new(0.0, 0.0),
            Keyframe::new(0.5, 1.0),
            Keyframe::new(1.0, 0.0),
        ])
    }

    #[test]
    fn linear_scripts_keep_their_keyframes() -> Result<(), HandyError> {
        let actions = render(&stroke(), &shape(Interpolation::Linear, None))?;
        assert_eq!(
            actions,
            [
                Action { at: 0, pos: 0 },
                Action { at: 500, pos: 100 },
                Action { at: 1000, pos: 0 },
            ]
        );
        Ok(())
    }

    #[test]
    fn speed_limits_are_baked_into_the_script() -> Result<(), HandyError> {
        // At one unit per second the output keeps rising until the falling
        // script meets it, then falls at the limit, as the engine does.
        let actions = render(&stroke(), &shape(Interpolation::Linear, Some(1.0)))?;
        assert_eq!(
            actions,
            [
                Action { at: 0, pos: 0 },
                Action { at: 660, pos: 66 },
                Action { at: 1000, pos: 32 },
            ]
        );
        Ok(())
    }

    #[test]
    fn curves_are_sampled_and_straight_runs_merged() -> Result<(), HandyError> {
        let script = Keyframes::from_frames([
            Keyframe::new(0.0, 0.0),
            Keyframe::new(1.0, 1.0),
            Keyframe::new(2.0, 0.0),
            Keyframe::new(10.0, 0.0),
        ]);
        let actions = render(&script, &shape(Interpolation::Pchip, None))?;
        assert!(actions.len() > 10, "{actions:?}");
        assert_eq!(actions.first(), Some(&Action { at: 0, pos: 0 }));
        assert_eq!(actions.last(), Some(&Action { at: 10_000, pos: 0 }));
        // The long rest collapses to its ends.
        assert!(actions.iter().filter(|action| action.at > 2000).count() <= 1);
        // The curve reaches its peak.
        assert_eq!(actions.iter().map(|action| action.pos).max(), Some(100));
        let steps = render(&script, &shape(Interpolation::Step, None))?;
        assert!(steps.windows(2).all(|pair| pair[0].at < pair[1].at));
        Ok(())
    }

    #[test]
    fn merged_points_stay_within_tolerance() {
        let points: Vec<_> = (0..200)
            .map(|index| Action {
                at: index * 20,
                pos: ((index as f64 * 0.37).sin() * 40.0 + 50.0).round() as u8,
            })
            .collect();
        let kept = simplify(points.iter().copied());
        assert!(kept.len() < points.len());
        for point in &points {
            let after = kept.partition_point(|kept| kept.at < point.at);
            let line = if kept[after].at == point.at {
                f64::from(kept[after].pos)
            } else {
                let (from, to) = (kept[after - 1], kept[after]);
                math::lerp(
                    f64::from(from.pos),
                    f64::from(to.pos),
                    (point.at - from.at) as f64 / (to.at - from.at) as f64,
                )
            };
            assert!((line - f64::from(point.pos)).abs() <= TOLERANCE + 1e-9);
        }
    }
}
