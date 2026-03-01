//! Script detail around the pointer, independent of the live scrubber.

use std::sync::Arc;

use gpui::{
    Anchor, AnyElement, IntoElement, PathBuilder, Pixels, Point, anchored, canvas, deferred, div,
    point, prelude::*, px,
};
use rfp_core::{keyframes::Keyframes, math::Interpolation, time::TimeSpan};

use super::{AxisScript, Palette, Scrubber, checkerboard};

const WIDTH: f32 = 200.0;
const HEIGHT: f32 = 50.0;
const SECONDS: f64 = 12.0;
const SAMPLES: usize = 300;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Hover {
    pub pointer: Point<Pixels>,
    pub time: TimeSpan,
    pub axis: usize,
}

#[derive(Debug)]
struct Curve {
    center: TimeSpan,
    interpolation: Interpolation,
    frames: Arc<Keyframes>,
    points: Arc<[Option<Point<Pixels>>]>,
}

#[derive(Debug, Default)]
pub(super) struct Preview {
    pub hover: Option<Hover>,
    curve: Option<Curve>,
    scrubber: Scrubber,
}

impl Preview {
    pub fn clear(&mut self) {
        self.hover = None;
        self.curve = None;
    }

    pub fn view(
        &mut self,
        axis: &AxisScript,
        enabled: bool,
        position: f64,
        palette: Palette,
    ) -> Option<AnyElement> {
        let hover = self.hover?;
        let center = hover.time.seconds();
        let start = center - SECONDS / 2.0;
        let time = crate::app::markers::time(hover.time);
        let label_width = if enabled { WIDTH } else { 80.0 };
        let mut card = div()
            .p(px(5.0))
            .rounded(px(3.0))
            .shadow_md()
            .bg(palette.panel())
            .text_color(palette.ink())
            .text_size(px(13.0));
        if enabled {
            self.update_curve(axis, hover.time);
            let points = self.curve.as_ref().map(|curve| curve.points.clone());
            let scrubber = self.scrubber.clone();
            let has_script = points.is_some();
            card = card.child(
                canvas(
                    |_, _, _| (),
                    move |bounds, (), window, _| {
                        checkerboard(bounds, 8.0, window, palette);
                        if let Some(points) = &points {
                            let mut line = PathBuilder::stroke(px(1.5));
                            let mut start = true;
                            for point in points.iter().copied() {
                                let Some(vertex) = point else {
                                    start = true;
                                    continue;
                                };
                                if start {
                                    line.move_to(bounds.origin + vertex);
                                    start = false;
                                } else {
                                    line.line_to(bounds.origin + vertex);
                                }
                            }
                            if let Ok(path) = line.build() {
                                window.paint_path(path, palette.ink());
                            }
                        }
                        let local = position - start;
                        if has_script && (0.0..=SECONDS).contains(&local) {
                            scrubber.paint(bounds, local, SECONDS, true, window);
                        }
                    },
                )
                .w(px(WIDTH))
                .h(px(HEIGHT))
                .mb(px(5.0)),
            );
        } else {
            self.curve = None;
        }
        let axis_label = axis.id.to_string();
        card = card.child(
            div()
                .relative()
                .w(px(label_width))
                .line_height(px(16.0))
                .text_center()
                .when(enabled, |row| {
                    row.child(div().absolute().left_0().child(axis_label))
                })
                .child(time),
        );
        let offset = if enabled { 100.0 } else { 40.0 };
        Some(
            deferred(
                anchored()
                    .anchor(Anchor::TopCenter)
                    .position(hover.pointer - point(px(0.0), px(offset)))
                    .snap_to_window_with_margin(px(3.0))
                    .child(card),
            )
            .into_any_element(),
        )
    }

    fn update_curve(&mut self, axis: &AxisScript, center: TimeSpan) {
        let Some(frames) = axis
            .resource
            .as_ref()
            .and_then(|resource| resource.keyframes.as_ref())
        else {
            self.curve = None;
            return;
        };
        let interpolation = axis.settings.interpolation;
        if self.curve.as_ref().is_some_and(|curve| {
            curve.center == center
                && curve.interpolation == interpolation
                && Arc::ptr_eq(&curve.frames, frames)
        }) {
            return;
        }
        self.curve = Some(Curve {
            center,
            interpolation,
            frames: frames.clone(),
            points: trace(frames, interpolation, center.seconds() - SECONDS / 2.0),
        });
    }
}

fn graph_point(position: f64, value: f64, start: f64) -> Point<Pixels> {
    point(
        px(((position - start) / SECONDS) as f32 * WIDTH),
        px((1.0 - value.clamp(0.0, 1.0) as f32) * HEIGHT),
    )
}

fn trace(
    frames: &Keyframes,
    interpolation: Interpolation,
    start: f64,
) -> Arc<[Option<Point<Pixels>>]> {
    let mut points = Vec::with_capacity(SAMPLES);
    let (Some(first), Some(last)) = (frames.first(), frames.last()) else {
        return points.into();
    };
    let left = first.position.max(start);
    let right = last.position.min(start + SECONDS);
    if right <= left {
        return points.into();
    }
    let mut previous: Option<(usize, f64)> = None;
    for position in sample_positions(frames, start, left, right) {
        let index = frames.index_after(position);
        let (index, value) = match frames.get(index) {
            Some(frame) if frame.position == position => (index, frame.value),
            _ => {
                let index = index.saturating_sub(1);
                (
                    index,
                    frames
                        .interpolate(index, position, interpolation)
                        .unwrap_or(f64::NAN),
                )
            }
        };
        if interpolation == Interpolation::Step
            && let Some((previous_index, previous_value)) = previous
            && previous_index != index
            && previous_value.is_finite()
            && value.is_finite()
        {
            let edge = frames[index].position;
            points.push(Some(graph_point(edge, previous_value, start)));
            points.push(Some(graph_point(edge, value, start)));
        }
        points.push(
            value
                .is_finite()
                .then(|| graph_point(position, value, start)),
        );
        previous = Some((index, value));
    }
    points.into()
}

fn sample_positions(frames: &Keyframes, start: f64, left: f64, right: f64) -> Vec<f64> {
    let mut positions = Vec::with_capacity(SAMPLES * 2);
    positions.extend(
        (0..=SAMPLES)
            .map(|sample| (start + SECONDS * sample as f64 / SAMPLES as f64).clamp(left, right)),
    );
    let first = frames.index_after(left);
    let last = frames.index_after(right);
    let end = last
        + usize::from(
            frames
                .get(last)
                .is_some_and(|frame| frame.position == right),
        );
    let visible = &frames[first..end];
    if visible.len() <= SAMPLES {
        // Include off-grid extrema and both sides of short stepped moves.
        positions.extend(visible.iter().map(|frame| frame.position));
    } else {
        let pixel =
            |position: f64| ((position - start) / SECONDS * f64::from(WIDTH)).floor() as usize;
        for column in visible.chunk_by(|left, right| pixel(left.position) == pixel(right.position))
        {
            let Some((first, rest)) = column.split_first() else {
                continue;
            };
            let (mut lower, mut upper, mut last) = (first, first, first);
            for frame in rest {
                if frame.value < lower.value {
                    lower = frame;
                }
                if frame.value > upper.value {
                    upper = frame;
                }
                last = frame;
            }
            positions.extend([
                first.position,
                lower.position,
                upper.position,
                last.position,
            ]);
        }
    }
    positions.sort_unstable_by(f64::total_cmp);
    positions.dedup();
    positions
}

#[cfg(test)]
mod tests {
    use super::*;
    use rfp_core::keyframes::Keyframe;

    #[test]
    fn step_has_an_exact_vertical_edge_between_samples() {
        let frames = Keyframes::from_frames([
            Keyframe::new(-1.0, 0.2),
            Keyframe::new(2.003, 0.8),
            Keyframe::new(5.0, 0.4),
        ]);
        let start = -2.0;
        let stepped = trace(&frames, Interpolation::Step, start);
        assert!(stepped.windows(2).any(|pair| pair
            == [
                Some(graph_point(2.003, 0.2, start)),
                Some(graph_point(2.003, 0.8, start)),
            ]));
        let linear = trace(&frames, Interpolation::Linear, start);
        assert!(
            !linear
                .windows(2)
                .any(|pair| pair[0].map(|p| p.x) == pair[1].map(|p| p.x))
        );
        assert_eq!(linear.first(), Some(&Some(graph_point(-1.0, 0.2, start))));
        assert_eq!(linear.last(), Some(&Some(graph_point(5.0, 0.4, start))));
        assert_ne!(linear, trace(&frames, Interpolation::Pchip, start));
        assert_ne!(linear, trace(&frames, Interpolation::Makima, start));
    }

    #[test]
    fn dense_scripts_and_positions_past_the_end_limit_visible_work() {
        let frames = Keyframes::from_frames(
            (0..10_000).map(|index| Keyframe::new(f64::from(index) * 0.0001, f64::from(index % 2))),
        );
        let points = trace(&frames, Interpolation::Step, -5.0);
        assert!(points.len() <= 3 * (SAMPLES + 1 + 4 * (WIDTH as usize + 1)));
        assert!(points.iter().flatten().any(|point| point.y == px(0.0)));
        assert!(trace(&frames, Interpolation::Pchip, 12.0).is_empty());
    }

    #[test]
    fn narrow_peak_between_samples_survives_in_every_interpolator() {
        let frames = Keyframes::from_frames([
            Keyframe::new(0.0, 0.0),
            Keyframe::new(0.012, 1.0),
            Keyframe::new(0.030, 0.0),
            Keyframe::new(1.0, 0.0),
        ]);
        for interpolation in [
            Interpolation::Step,
            Interpolation::Linear,
            Interpolation::Pchip,
            Interpolation::Makima,
        ] {
            let points = trace(&frames, interpolation, 0.0);
            assert!(points.contains(&Some(graph_point(0.012, 1.0, 0.0))));
            assert!(points.contains(&Some(graph_point(0.030, 0.0, 0.0))));
        }
    }
}
