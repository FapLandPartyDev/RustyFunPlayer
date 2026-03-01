//! Keyframe storage and boundary behavior matching upstream `KeyframeCollection`.

use std::{
    cmp::Ordering,
    ops::{Deref, Range},
    sync::OnceLock,
};

use serde::{Deserialize, Serialize};

use crate::math::{self, Interpolation};
use crate::search::{compare_positions, index_after};

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Keyframe {
    pub position: f64,
    pub value: f64,
}

impl PartialEq for Keyframe {
    fn eq(&self, other: &Self) -> bool {
        math::number_eq(self.position, other.position) && math::number_eq(self.value, other.value)
    }
}

impl Keyframe {
    pub const fn new(position: f64, value: f64) -> Self {
        Self { position, value }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Keyframes {
    frames: Vec<Keyframe>,
    gap_runs: OnceLock<Vec<Range<usize>>>,
}

impl PartialEq for Keyframes {
    fn eq(&self, other: &Self) -> bool {
        self.frames == other.frames
    }
}

fn is_gap(from: &Keyframe, to: &Keyframe) -> bool {
    (to.value - from.value).abs() < 0.001 || (to.position - from.position).abs() < 0.001
}

fn gap_runs(frames: &[Keyframe]) -> Vec<Range<usize>> {
    let mut runs: Vec<Range<usize>> = Vec::new();
    for (index, pair) in frames.windows(2).enumerate() {
        if !is_gap(&pair[0], &pair[1]) {
            continue;
        }
        if let Some(run) = runs.last_mut()
            && run.end == index
        {
            run.end += 1;
        } else {
            runs.push(index..index + 1);
        }
    }
    runs
}

impl Keyframes {
    fn from_sorted(frames: Vec<Keyframe>) -> Self {
        let gap_runs = OnceLock::from(gap_runs(&frames));
        Self { frames, gap_runs }
    }

    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            frames: Vec::with_capacity(capacity),
            ..Self::default()
        }
    }

    /// Sort stably and retain the first value at duplicate timestamps, as the upstream constructor does.
    pub fn from_frames(frames: impl IntoIterator<Item = Keyframe>) -> Self {
        let mut frames: Vec<_> = frames.into_iter().collect();
        frames.sort_by(|a, b| compare_positions(a.position, b.position));
        frames.dedup_by(|a, b| compare_positions(a.position, b.position) == Ordering::Equal);
        Self::from_sorted(frames)
    }

    /// Collect reader frames with Add semantics, including the first value at
    /// duplicate timestamps. Frames with a NaN timestamp are dropped: they
    /// only come from broken scripts, and keeping upstream's order for them
    /// inserted frame by frame, which let one NaN in a large downloaded
    /// script stall loading for minutes.
    pub(crate) fn from_insertions(mut frames: Vec<Keyframe>) -> Self {
        frames.retain(|frame| !frame.position.is_nan());
        Self::from_frames(frames)
    }

    /// Insert with the upstream Add semantics. Unlike construction, NaN timestamps are not deduplicated.
    pub fn insert(&mut self, frame: Keyframe) {
        let index = self.index_after(frame.position);
        if self
            .frames
            .get(index)
            .is_some_and(|item| item.position == frame.position)
        {
            return;
        }
        self.frames.insert(index, frame);
        self.gap_runs.take();
    }

    /// Exact timestamps return their own index; between timestamps this is the next index.
    pub fn index_after(&self, position: f64) -> usize {
        index_after(&self.frames, position, |frame| frame.position)
    }

    /// This deliberately excludes an exact timestamp, matching upstream's `after - 1` contract.
    pub fn index_before(&self, position: f64) -> isize {
        self.index_after(position) as isize - 1
    }

    pub fn advance_index(&self, index: isize, position: f64) -> isize {
        let Some(tail) = index
            .checked_add(1)
            .and_then(|next| usize::try_from(next).ok())
            .and_then(|next| self.frames.get(next..))
        else {
            return index;
        };
        // The linear scan stops at a NaN. Once the next frame qualifies,
        // the sorted suffix contains only numeric timestamps.
        if !tail.first().is_some_and(|next| next.position <= position) {
            return index;
        }
        if tail.get(1).is_none_or(|next| next.position > position) {
            return index + 1;
        }
        index + tail.partition_point(|next| next.position <= position) as isize
    }

    // Linear and step inline into the caller's tick loop. The cubic kernels
    // stay out of line: inlining them more than doubled the Makima tick.
    #[inline]
    pub fn interpolate(&self, index: usize, position: f64, mode: Interpolation) -> Option<f64> {
        let &[from, to] = self.frames.get(index..index.checked_add(2)?)? else {
            return None;
        };
        let value = match mode {
            Interpolation::Linear => math::linear(from, to, position),
            Interpolation::Step => from.value,
            Interpolation::Pchip | Interpolation::Makima => {
                self.interpolate_cubic(index, from, to, position, mode)
            }
        };
        Some(value)
    }

    #[inline(never)]
    fn interpolate_cubic(
        &self,
        index: usize,
        from: Keyframe,
        to: Keyframe,
        position: f64,
        mode: Interpolation,
    ) -> f64 {
        if mode == Interpolation::Makima {
            math::makima(self.makima_points(index, from, to), position)
        } else {
            math::pchip(self.pchip_points(index, from, to), position)
        }
    }

    pub fn cubic_arrival_slope(&self, index: usize, mode: Interpolation) -> Option<f64> {
        let (from, to) = self.segment(index)?;
        let slope = match mode {
            Interpolation::Pchip => math::pchip_slopes(self.pchip_points(index, from, to)).1,
            Interpolation::Makima => math::makima_slopes(self.makima_points(index, from, to)).1,
            _ => return None,
        };
        // A script has no successor after its last point. That move must hold
        // its endpoint even when the firmware extends a nonzero gradient.
        Some(if index + 2 < self.len() { slope } else { 0.0 })
    }

    /// Whether segment `index` starts and ends at rest: a script endpoint, a
    /// hold or a reversal. TCode v0.4 recommends zero speed at these points.
    pub fn segment_rest(&self, index: usize) -> Option<[bool; 2]> {
        self.segment(index)?;
        let at_rest = |point: usize| {
            let (Some(before), Some(after)) = (
                point
                    .checked_sub(1)
                    .and_then(|before| self.frames.get(before)),
                self.frames.get(point + 1),
            ) else {
                return true;
            };
            let value = self.frames[point].value;
            (value - before.value) * (after.value - value) <= 0.0
        };
        Some([at_rest(index), at_rest(index + 1)])
    }

    fn pchip_points(&self, index: usize, from: Keyframe, to: Keyframe) -> [Keyframe; 4] {
        [
            self.take_or_extrapolate(index as isize - 1, to, from),
            from,
            to,
            self.take_or_extrapolate(index as isize + 2, from, to),
        ]
    }

    fn makima_points(&self, index: usize, from: Keyframe, to: Keyframe) -> [Keyframe; 6] {
        let previous = self.take_or_extrapolate(index as isize - 1, to, from);
        let before_previous = self.take_or_extrapolate(index as isize - 2, previous, to);
        let next = self.take_or_extrapolate(index as isize + 2, from, to);
        let after_next = self.take_or_extrapolate(index as isize + 3, to, next);
        [before_previous, previous, from, to, next, after_next]
    }

    pub fn is_gap(&self, index: usize) -> bool {
        self.segment(index)
            .is_some_and(|(from, to)| is_gap(&from, &to))
    }

    pub fn skip_gap(&self, index: usize) -> Option<usize> {
        let (from, to) = self.segment(index)?;
        if !is_gap(&from, &to) {
            return Some(index);
        }
        let runs = self.gap_runs.get_or_init(|| gap_runs(&self.frames));
        let run = &runs[runs.partition_point(|run| run.end <= index)];
        Some(run.end)
    }

    pub fn gap_duration(&self, index: usize) -> Option<f64> {
        let after = self.skip_gap(index)?;
        (after != index).then(|| self.frames[after].position - self.frames[index].position)
    }

    pub fn segment_duration(&self, index: usize) -> Option<f64> {
        self.segment(index)
            .map(|(from, to)| to.position - from.position)
    }

    fn segment(&self, index: usize) -> Option<(Keyframe, Keyframe)> {
        Some((
            *self.frames.get(index)?,
            *self.frames.get(index.checked_add(1)?)?,
        ))
    }

    fn take_or_extrapolate(&self, index: isize, from: Keyframe, to: Keyframe) -> Keyframe {
        usize::try_from(index)
            .ok()
            .and_then(|index| self.frames.get(index))
            .copied()
            .unwrap_or_else(|| Keyframe::new(3.0 * to.position - 2.0 * from.position, to.value))
    }
}

impl Deref for Keyframes {
    type Target = [Keyframe];
    fn deref(&self) -> &Self::Target {
        &self.frames
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_nan_timestamp_in_a_large_descending_script_is_dropped_at_once() {
        let frames: Vec<_> = (0..1_000_000)
            .rev()
            .map(|position| Keyframe::new(f64::from(position), 0.5))
            .chain([Keyframe::new(f64::NAN, 0.0)])
            .collect();
        let loaded = Keyframes::from_insertions(frames);
        assert_eq!(loaded.len(), 1_000_000);
        assert_eq!(loaded[0].position.to_bits(), 0.0_f64.to_bits());
    }

    #[test]
    fn rest_marks_script_ends_holds_and_reversals() {
        let frames = Keyframes::from_frames(
            [
                (0.0, 0.0),
                (1.0, 1.0),
                (2.0, 0.5),
                (3.0, 0.8),
                (4.0, 0.9),
                (5.0, 0.9),
            ]
            .map(|(position, value)| Keyframe::new(position, value)),
        );
        assert_eq!(frames.segment_rest(0), Some([true, true]));
        assert_eq!(frames.segment_rest(2), Some([true, false]));
        assert_eq!(frames.segment_rest(3), Some([false, true]));
        assert_eq!(frames.segment_rest(4), Some([true, true]));
        assert_eq!(frames.segment_rest(5), None);
    }

    #[test]
    fn fast_advance_matches_sequential_scan_at_seek_and_special_boundaries() {
        let mut frames = Keyframes::from_frames(
            (0..20_000).map(|position| Keyframe::new(f64::from(position), 0.0)),
        );
        frames.insert(Keyframe::new(f64::NAN, 0.0));
        frames.insert(Keyframe::new(f64::NAN, 1.0));
        frames.insert(Keyframe::new(f64::NEG_INFINITY, 0.0));
        frames.insert(Keyframe::new(f64::INFINITY, 0.0));
        for index in [isize::MIN, -2, -1, 0, 1, 2, 3, 19_998, 20_003, isize::MAX] {
            for position in [
                f64::NAN,
                f64::NEG_INFINITY,
                -0.0,
                0.5,
                10.0,
                19_999.0,
                f64::INFINITY,
            ] {
                let mut expected = index;
                while expected
                    .checked_add(1)
                    .and_then(|index| usize::try_from(index).ok())
                    .and_then(|next| frames.get(next))
                    .is_some_and(|frame| frame.position <= position)
                {
                    expected += 1;
                }
                assert_eq!(frames.advance_index(index, position), expected);
            }
        }
    }

    #[test]
    fn gap_runs_match_the_scan_after_inserts_and_for_special_segments() {
        let mut frames = Keyframes::from_frames(
            (0..30_000).map(|position| Keyframe::new(f64::from(position), 0.25)),
        );
        assert_eq!(frames.gap_runs.get().map(Vec::len), Some(1));
        for index in 0..frames.len() - 1 {
            assert_eq!(frames.skip_gap(index), Some(frames.len() - 1));
        }
        assert_eq!(frames.skip_gap(frames.len() - 1), None);
        assert_eq!(frames.skip_gap(usize::MAX), None);

        frames.insert(Keyframe::new(15.5, 0.75));
        assert_eq!(frames.skip_gap(0), Some(15));
        frames.insert(Keyframe::new(f64::NAN, f64::NAN));
        frames.insert(Keyframe::new(17.0, 0.75));
        let equal = frames.clone();
        for index in [0, 1, 15, 16, 17, 18, 19, frames.len() - 2] {
            let end = (index..frames.len() - 1)
                .find(|&segment| !frames.is_gap(segment))
                .unwrap_or(frames.len() - 1);
            assert_eq!(frames.skip_gap(index), Some(end));
            let expected =
                (end != index).then(|| (frames[end].position - frames[index].position).to_bits());
            assert_eq!(frames.gap_duration(index).map(f64::to_bits), expected);
        }
        assert_eq!(frames, equal);
    }

    #[test]
    fn batch_loading_matches_sequential_insertion_without_nan_timestamps() {
        let descending: Vec<_> = (0..1024)
            .rev()
            .flat_map(|position| {
                let position = f64::from(position);
                [Keyframe::new(position, -0.0), Keyframe::new(position, 1.0)]
            })
            .collect();
        let special = vec![
            Keyframe::new(f64::INFINITY, 1.0),
            Keyframe::new(f64::NAN, 0.0),
            Keyframe::new(-0.0, -0.0),
            Keyframe::new(f64::from_bits(0x7ff8_0000_0000_0001), 0.25),
            Keyframe::new(0.0, 0.5),
        ];
        // Numbers and NaNs mixed in a scrambled order, with repeats.
        let mut state = 0x2545_f491_4f6c_dd1d_u64;
        let mixed = (0..5000)
            .map(|index| {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                let position = match state % 4 {
                    0 => f64::NAN,
                    1 => -0.0,
                    _ => (state >> 40) as f64 % 700.0,
                };
                Keyframe::new(position, f64::from(index))
            })
            .collect();
        for frames in [descending, special, mixed] {
            let mut sequential = Keyframes::default();
            for &frame in frames.iter().filter(|frame| !frame.position.is_nan()) {
                sequential.insert(frame);
            }
            let batch = Keyframes::from_insertions(frames);
            assert_eq!(batch.len(), sequential.len());
            for (actual, expected) in batch.iter().zip(sequential.iter()) {
                assert_eq!(actual.position.to_bits(), expected.position.to_bits());
                assert_eq!(actual.value.to_bits(), expected.value.to_bits());
            }
        }
    }
}
