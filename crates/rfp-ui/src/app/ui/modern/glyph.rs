//! A small 3D glyph inside each fader that shows how its axis moves: an
//! arrow travelling up and down, toward and away from the viewer, or side to
//! side, and for rotations a ring arrow turning around the rotation axis.
//! The scene only imitates 3D with a perspective projection and flat
//! shading; it has no lighting model beyond that.

use std::time::Instant;

use gpui::{Bounds, Hsla, IntoElement, Pixels, Point, Styled, Window, canvas, point, px};

use super::device::{Vec3, add, cross, dot, line, normalize, polygons, rotate_x, rotate_y, sub};

/// The scene axis an axis moves along or turns around.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::app::ui) enum Direction {
    /// Up and down; twist turns around it.
    Vertical,
    /// Toward and away from the viewer; roll turns around it.
    Depth,
    /// Left and right; pitch turns around it.
    Lateral,
}

impl Direction {
    fn unit(self) -> Vec3 {
        match self {
            Self::Vertical => [0.0, 1.0, 0.0],
            Self::Depth => [0.0, 0.0, -1.0],
            Self::Lateral => [1.0, 0.0, 0.0],
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::app::ui) enum Glyph {
    Linear(Direction),
    Rotation(Direction),
}

impl Glyph {
    /// The glyph of a TCode axis, or `None` for axes without a spatial meaning.
    pub(in crate::app::ui) fn for_axis(code: &str) -> Option<Self> {
        let direction = match code.get(1..) {
            Some("0") => Direction::Vertical,
            Some("1") => Direction::Depth,
            Some("2") => Direction::Lateral,
            _ => return None,
        };
        match code.get(..1) {
            Some("L") => Some(Self::Linear(direction)),
            Some("R") => Some(Self::Rotation(direction)),
            _ => None,
        }
    }
}

/// Which way a glyph points. Ring arrows ease between frames so a change of
/// direction moves the head across instead of flipping it; straight arrows
/// flip at once. A still axis keeps its last direction, so speed noise near
/// a stroke's turning point cannot make either flicker.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(in crate::app::ui) struct Heading {
    /// How far the arrow has turned from pointing toward 1 (0) to pointing
    /// toward 0 (1).
    turn: f32,
    /// 1 once the axis last moved toward 0.
    target: f32,
    /// How much the glyph shows motion, from 0 when still to 1 when moving.
    activity: f32,
}

impl Heading {
    /// Seconds a full change of direction takes; short enough that the
    /// arrow never trails the motion noticeably.
    const TURN: f32 = 0.12;
    /// Seconds the glyph takes to brighten or dim most of the way.
    const FADE: f32 = 0.1;

    /// Advances by `elapsed` seconds toward `velocity`, the signed travel per
    /// second, positive toward 1. Returns whether it still changes.
    fn step(&mut self, velocity: f32, elapsed: f32) -> bool {
        let moving = velocity.abs() > STILL;
        // Only clear motion picks a direction; a still axis has none to
        // show, so the arrow keeps the last one, dimmed.
        if moving {
            self.target = if velocity > 0.0 { 0.0 } else { 1.0 };
        }
        let reach = elapsed / Self::TURN;
        self.turn += (self.target - self.turn).clamp(-reach, reach);
        let wanted = if moving { 1.0 } else { 0.0 };
        self.activity += (wanted - self.activity) * (1.0 - (-elapsed / Self::FADE).exp());
        if (wanted - self.activity).abs() < 0.01 {
            self.activity = wanted;
        }
        self.turn != self.target || self.activity != wanted
    }

    /// The turn eased in and out, from 0 to 1.
    fn eased(self) -> f32 {
        let t = self.turn.clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    }
}

/// The headings of a row of faders and when they last stepped.
#[derive(Debug, Default)]
pub(in crate::app::ui) struct Headings {
    headings: Vec<Heading>,
    drawn: Option<Instant>,
}

impl Headings {
    /// Steps each fader toward its axis speed, as the engine reports it: the
    /// previous value minus the current one. Returns whether any glyph still
    /// changes and needs another frame.
    pub(in crate::app::ui) fn step(&mut self, speeds: impl ExactSizeIterator<Item = f64>) -> bool {
        // A frame after a pause counts as one short step, so a glyph eases
        // from where it stopped instead of jumping.
        let now = Instant::now();
        let elapsed = self
            .drawn
            .map_or(0.0, |drawn| (now - drawn).as_secs_f32().min(0.05));
        self.drawn = Some(now);
        self.headings.resize(speeds.len(), Heading::default());
        let mut changing = false;
        for (heading, speed) in self.headings.iter_mut().zip(speeds) {
            let velocity = if speed.is_finite() {
                -speed as f32
            } else {
                0.0
            };
            changing |= heading.step(velocity, elapsed);
        }
        changing
    }

    pub(in crate::app::ui) fn get(&self, index: usize) -> Heading {
        self.headings.get(index).copied().unwrap_or_default()
    }
}

/// Everything one frame of the glyph needs.
#[derive(Clone, Copy, Debug)]
pub(in crate::app::ui) struct Frame {
    pub glyph: Glyph,
    /// Axis value from 0 to 1.
    pub value: f32,
    pub heading: Heading,
    /// Where the glyph rests, as a fraction of the track height from the top.
    pub anchor: f32,
    pub color: Hsla,
    pub shadow: Hsla,
}

const YAW: f32 = -0.55;
const PITCH: f32 = 0.45;
const DISTANCE: f32 = 4.0;
/// Pixels per scene unit at the glyph's resting depth.
const SCALE: f32 = 26.0;
/// Below this speed the glyph shows its axis without a direction.
const STILL: f32 = 0.02;

struct Camera {
    origin: Point<Pixels>,
}

impl Camera {
    fn view(point: Vec3) -> Vec3 {
        rotate_x(rotate_y(point, YAW), -PITCH)
    }

    fn eye() -> Vec3 {
        rotate_y(rotate_x([0.0, 0.0, -DISTANCE], PITCH), -YAW)
    }

    fn project(&self, world: Vec3) -> (Point<Pixels>, f32) {
        let [x, y, z] = Self::view(world);
        let scale = SCALE * DISTANCE / (DISTANCE + z);
        (
            point(self.origin.x + px(x * scale), self.origin.y - px(y * scale)),
            z,
        )
    }

    fn at(&self, world: Vec3) -> Point<Pixels> {
        self.project(world).0
    }
}

/// Two unit vectors perpendicular to `axis` and to each other.
fn basis(axis: Vec3) -> (Vec3, Vec3) {
    let helper = if axis[1].abs() < 0.9 {
        [0.0, 1.0, 0.0]
    } else {
        [1.0, 0.0, 0.0]
    };
    let first = normalize(cross(axis, helper));
    (first, cross(axis, first))
}

fn scale(a: Vec3, factor: f32) -> Vec3 {
    [a[0] * factor, a[1] * factor, a[2] * factor]
}

fn shade(color: Hsla, normal: Vec3) -> Hsla {
    let light = normalize([-0.5, 0.8, -0.6]);
    // Eight shades are enough at this size, and neighboring faces of one
    // shade share a path.
    let amount = 0.6 + (0.4 * dot(normal, light).max(0.0) * 8.0).round() / 8.0;
    Hsla {
        l: (color.l * amount).clamp(0.0, 1.0),
        ..color
    }
}

/// A face, its depth and color for painter's sorting.
type Face = (f32, Vec<Point<Pixels>>, Hsla);

fn face(camera: &Camera, corners: &[Vec3], color: Hsla, faces: &mut Vec<Face>) {
    let [a, b, c] = [corners[0], corners[1], corners[corners.len() - 1]];
    let normal = normalize(cross(sub(b, a), sub(c, a)));
    let center = scale(
        corners
            .iter()
            .fold([0.0; 3], |sum, corner| add(sum, *corner)),
        1.0 / corners.len() as f32,
    );
    // Faces turned away from the viewer stay hidden.
    if dot(normal, sub(Camera::eye(), center)) <= 0.0 {
        return;
    }
    let depth = camera.project(center).1;
    faces.push((
        depth,
        corners.iter().map(|corner| camera.at(*corner)).collect(),
        shade(color, normal),
    ));
}

/// A solid arrow along `direction` centered on `center`.
fn arrow(camera: &Camera, center: Vec3, direction: Vec3, color: Hsla, faces: &mut Vec<Face>) {
    const SIDES: usize = 10;
    let (u, v) = basis(direction);
    let ring = |along: f32, radius: f32| -> Vec<Vec3> {
        (0..SIDES)
            .map(|index| {
                let angle = index as f32 / SIDES as f32 * std::f32::consts::TAU;
                let (sin, cos) = angle.sin_cos();
                add(
                    add(center, scale(direction, along)),
                    add(scale(u, cos * radius), scale(v, sin * radius)),
                )
            })
            .collect()
    };
    let tail = ring(-0.75, 0.13);
    let neck = ring(0.15, 0.13);
    let head = ring(0.15, 0.34);
    let tip = add(center, scale(direction, 0.85));
    for index in 0..SIDES {
        let next = (index + 1) % SIDES;
        face(
            camera,
            &[tail[index], tail[next], neck[next], neck[index]],
            color,
            faces,
        );
        face(camera, &[head[index], head[next], tip], color, faces);
    }
    let mut back: Vec<Vec3> = tail.clone();
    back.reverse();
    face(camera, &back, color, faces);
    let mut base = head.clone();
    base.reverse();
    face(camera, &base, color, faces);
}

/// A ring arrow turning around `axis`, rotated to `angle`, with its head at
/// the end that leads in the direction of travel. While `backward` goes from
/// 0 to 1 the head shrinks at the forward end and grows at the other.
fn ring_arrow(
    camera: &Camera,
    axis: Vec3,
    angle: f32,
    backward: f32,
    color: Hsla,
    faces: &mut Vec<Face>,
) {
    const STEPS: usize = 28;
    const SWEEP: f32 = std::f32::consts::TAU * 0.72;
    const RADIUS: f32 = 0.62;
    const WIDTH: f32 = 0.11;
    let (u, v) = basis(axis);
    let at = |theta: f32, radius: f32, lift: f32| -> Vec3 {
        let (sin, cos) = theta.sin_cos();
        add(
            add(scale(u, cos * radius), scale(v, sin * radius)),
            scale(axis, lift),
        )
    };
    // A ribbon with a little thickness reads as a solid ring from any side.
    for step in 0..STEPS {
        let a = angle + SWEEP * step as f32 / STEPS as f32;
        let b = angle + SWEEP * (step + 1) as f32 / STEPS as f32;
        for (inner, outer, lift) in [
            (RADIUS - WIDTH, RADIUS + WIDTH, WIDTH * 0.5),
            (RADIUS + WIDTH, RADIUS - WIDTH, -WIDTH * 0.5),
        ] {
            face(
                camera,
                &[
                    at(a, inner, lift),
                    at(a, outer, lift),
                    at(b, outer, lift),
                    at(b, inner, lift),
                ],
                color,
                faces,
            );
        }
        for (radius, lift) in [(RADIUS + WIDTH, 0.0), (RADIUS - WIDTH, 0.0)] {
            let outward = radius > RADIUS;
            let quad = [
                at(a, radius, lift - WIDTH * 0.5),
                at(b, radius, lift - WIDTH * 0.5),
                at(b, radius, lift + WIDTH * 0.5),
                at(a, radius, lift + WIDTH * 0.5),
            ];
            if outward {
                face(camera, &quad, color, faces);
            } else {
                let mut reversed = quad;
                reversed.reverse();
                face(camera, &reversed, color, faces);
            }
        }
    }
    // The head points along the ring in the direction of travel.
    for (end, sign, size) in [
        (angle + SWEEP, 1.0, 1.0 - backward),
        (angle, -1.0, backward),
    ] {
        if size < 0.01 {
            continue;
        }
        let tip = at(end + sign * 0.55 * size, RADIUS, 0.0);
        for lift in [WIDTH * 0.5, -WIDTH * 0.5] {
            let corners = [
                at(end, RADIUS - 0.28 * size, lift),
                at(end, RADIUS + 0.28 * size, lift),
                add(tip, scale(axis, lift)),
            ];
            face(camera, &corners, color, faces);
            let mut reversed = corners;
            reversed.reverse();
            face(camera, &reversed, color, faces);
        }
    }
}

fn paint(frame: Frame, bounds: Bounds<Pixels>, window: &mut Window) {
    let height = f32::from(bounds.size.height);
    let camera = Camera {
        origin: point(
            bounds.origin.x + bounds.size.width / 2.0,
            bounds.origin.y + px(frame.anchor.clamp(0.0, 1.0) * height),
        ),
    };
    let color = frame
        .color
        .opacity(0.6 + 0.4 * frame.heading.activity.clamp(0.0, 1.0));
    let backward = frame.heading.eased();
    let mut faces = Vec::new();
    match frame.glyph {
        Glyph::Linear(direction) => {
            let unit = direction.unit();
            // The arrow rides its axis; vertical travel is the fader itself.
            let travel = match direction {
                Direction::Vertical => 0.0,
                Direction::Depth => 2.4,
                Direction::Lateral => 0.9,
            };
            let center = scale(unit, (frame.value - 0.5) * travel);
            // Straight arrows flip at once when the direction changes.
            let pointing = scale(unit, 1.0 - 2.0 * frame.heading.target);
            // A shadow line along the axis shows the whole travel.
            if direction != Direction::Vertical {
                line(
                    &[
                        camera.at(scale(unit, -travel * 0.5 - 0.6)),
                        camera.at(scale(unit, travel * 0.5 + 0.6)),
                    ],
                    1.5,
                    frame.shadow,
                    window,
                );
            }
            arrow(&camera, center, pointing, color, &mut faces);
        }
        Glyph::Rotation(direction) => {
            let axis = direction.unit();
            // Twist turns the ring the other way round its axis; reversing
            // the axis keeps the ring's faces wound toward the viewer.
            let spin = if direction == Direction::Vertical {
                scale(axis, -1.0)
            } else {
                axis
            };
            line(
                &[camera.at(scale(axis, -1.0)), camera.at(scale(axis, 1.0))],
                1.5,
                frame.shadow,
                window,
            );
            let angle = (frame.value - 0.5) * std::f32::consts::PI * 1.5;
            ring_arrow(&camera, spin, angle, backward, color, &mut faces);
        }
    }
    faces.sort_by(|a, b| b.0.total_cmp(&a.0));
    // A soft drop shadow keeps the glyph legible over the level of any color.
    // It has one color, so all of its faces form one path.
    let offset = point(px(1.5), px(2.5));
    let shadows: Vec<Vec<_>> = faces
        .iter()
        .map(|(_, points, _)| points.iter().map(|corner| *corner + offset).collect())
        .collect();
    polygons(
        shadows.iter().map(Vec::as_slice),
        gpui::black().opacity(0.28),
        window,
    );
    for run in faces.chunk_by(|a, b| a.2 == b.2) {
        polygons(
            run.iter().map(|(_, points, _)| points.as_slice()),
            run[0].2,
            window,
        );
    }
}

/// The glyph as an overlay; it may draw slightly beyond the track's sides.
pub(in crate::app::ui) fn overlay(frame: Frame) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, (), window, _| paint(frame, bounds, window),
    )
    .absolute()
    .top_0()
    .bottom_0()
    .left(px(-16.0))
    .right(px(-16.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tcode_axes_map_to_their_motion() {
        assert_eq!(
            Glyph::for_axis("L0"),
            Some(Glyph::Linear(Direction::Vertical))
        );
        assert_eq!(Glyph::for_axis("L1"), Some(Glyph::Linear(Direction::Depth)));
        assert_eq!(
            Glyph::for_axis("R2"),
            Some(Glyph::Rotation(Direction::Lateral))
        );
        assert_eq!(Glyph::for_axis("V0"), None);
        assert_eq!(Glyph::for_axis("L9"), None);
    }

    #[test]
    fn bases_are_orthonormal() {
        for direction in [Direction::Vertical, Direction::Depth, Direction::Lateral] {
            let axis = direction.unit();
            let (u, v) = basis(axis);
            for (a, b) in [(axis, u), (axis, v), (u, v)] {
                assert!(dot(a, b).abs() < 1e-5);
            }
            assert!((dot(u, u) - 1.0).abs() < 1e-5 && (dot(v, v) - 1.0).abs() < 1e-5);
        }
    }

    #[test]
    fn heading_turns_around_gradually() {
        let mut heading = Heading::default();
        assert!(heading.step(1.0, 0.05));
        assert_eq!(heading.turn, 0.0);
        heading.step(-1.0, Heading::TURN / 2.0);
        assert!((heading.turn - 0.5).abs() < 1e-5);
        heading.step(-1.0, Heading::TURN);
        assert_eq!(heading.turn, 1.0);
    }

    #[test]
    fn heading_keeps_its_direction_while_nearly_still() {
        let mut heading = Heading::default();
        heading.step(-1.0, 1.0);
        for velocity in [0.0, STILL / 2.0, -STILL / 2.0, STILL / 3.0] {
            heading.step(velocity, 1.0);
            assert_eq!(heading.turn, 1.0);
        }
        assert!(!heading.step(0.0, 1.0));
        assert_eq!(heading.activity, 0.0);
    }

    #[test]
    fn depth_travel_changes_apparent_size() {
        let camera = Camera {
            origin: point(px(0.0), px(0.0)),
        };
        let near = camera.project([0.0, 0.0, -1.0]).1;
        let far = camera.project([0.0, 0.0, 1.0]).1;
        assert!(near < far);
    }
}
