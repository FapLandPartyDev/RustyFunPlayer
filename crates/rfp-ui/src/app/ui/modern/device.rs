//! A 3D view of a multi-axis stroker's receiver. Each axis moves it the way
//! the device does, in that axis's strip color: L0 up and down, L1 forward
//! and back, L2 left and right, R0 twist, R1 roll and R2 pitch. Dragging
//! orbits the camera.

use std::{cell::RefCell, rc::Rc};

use gpui::{
    Bounds, Context, DragMoveEvent, Hsla, InteractiveElement, IntoElement, MouseButton,
    ParentElement, Path, PathBuilder, Pixels, Point, StatefulInteractiveElement, Styled, Window,
    canvas, div, point, prelude::FluentBuilder, px,
};
use gpui_component::IconName;
use rfp_core::axis::AxisId;

use super::{
    super::{
        material::{self, Type, shape},
        style::Style,
    },
    live::{self, Anchors, Slot},
    nothing, status_dot,
};
use crate::app::{AxisScript, Player};
use crate::i18n::tr;

pub(super) type Vec3 = [f32; 3];

/// Camera orientation in radians.
#[derive(Clone, Copy, Debug)]
pub(in crate::app) struct Camera {
    yaw: f32,
    pitch: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            yaw: -0.65,
            pitch: 0.38,
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct OrbitDrag;

/// Normalized device position: every axis from 0 to 1, centered at 0.5.
#[derive(Clone, Copy, Debug)]
pub(super) struct Pose {
    /// L0, L1, L2, R0, R1, R2.
    values: [f32; 6],
}

const CODES: [&str; 6] = ["L0", "L1", "L2", "R0", "R1", "R2"];

impl Pose {
    pub(super) fn from_values(axes: impl IntoIterator<Item = (AxisId, f64)>) -> Self {
        let mut values = [0.5; 6];
        for (id, value) in axes {
            let code = id.to_string();
            if let Some(slot) = CODES.iter().position(|candidate| *candidate == code)
                && value.is_finite()
            {
                values[slot] = value.clamp(0.0, 1.0) as f32;
            }
        }
        Self { values }
    }

    /// Receiver center in scene units.
    pub(super) fn center(self) -> Vec3 {
        let [up, forward, side, ..] = self.values;
        [(side - 0.5) * 1.3, (up - 0.5) * 1.9, (forward - 0.5) * 1.3]
    }

    /// Twist, roll and pitch in radians.
    fn rotation(self) -> Vec3 {
        let [.., twist, roll, pitch] = self.values;
        [
            (twist - 0.5) * std::f32::consts::PI,
            (roll - 0.5) * std::f32::consts::FRAC_PI_3,
            (pitch - 0.5) * std::f32::consts::FRAC_PI_3,
        ]
    }
}

pub(super) fn rotate_y([x, y, z]: Vec3, angle: f32) -> Vec3 {
    let (sin, cos) = angle.sin_cos();
    [x * cos + z * sin, y, -x * sin + z * cos]
}

pub(super) fn rotate_x([x, y, z]: Vec3, angle: f32) -> Vec3 {
    let (sin, cos) = angle.sin_cos();
    [x, y * cos - z * sin, y * sin + z * cos]
}

pub(super) fn rotate_z([x, y, z]: Vec3, angle: f32) -> Vec3 {
    let (sin, cos) = angle.sin_cos();
    [x * cos - y * sin, x * sin + y * cos, z]
}

pub(super) fn add(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

pub(super) fn sub(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub(super) fn cross(a: Vec3, b: Vec3) -> Vec3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

pub(super) fn dot(a: Vec3, b: Vec3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub(super) fn normalize(a: Vec3) -> Vec3 {
    let length = dot(a, a).sqrt().max(1e-6);
    [a[0] / length, a[1] / length, a[2] / length]
}

/// Perspective projection into a canvas.
struct Projection {
    camera: Camera,
    center: Point<Pixels>,
    focal: f32,
}

const DISTANCE: f32 = 6.0;

impl Projection {
    /// Camera space; a positive pitch looks down onto the device.
    fn view(&self, point: Vec3) -> Vec3 {
        rotate_x(rotate_y(point, self.camera.yaw), -self.camera.pitch)
    }

    /// Screen position and depth; larger depth is farther away.
    fn project(&self, world: Vec3) -> (Point<Pixels>, f32) {
        let [x, y, z] = self.view(world);
        let scale = self.focal / (DISTANCE + z);
        (
            point(self.center.x + px(x * scale), self.center.y - px(y * scale)),
            z,
        )
    }

    fn at(&self, world: Vec3) -> Point<Pixels> {
        self.project(world).0
    }
}

/// Fills a convex polygon. Its triangles fan out from the first corner, so
/// the scene's many small faces skip general path tessellation.
pub(super) fn polygon(points: &[Point<Pixels>], color: Hsla, window: &mut Window) {
    polygons(std::iter::once(points), color, window);
}

/// Fills convex polygons of one color as a single path.
pub(super) fn polygons<'a>(
    shapes: impl IntoIterator<Item = &'a [Point<Pixels>]>,
    color: Hsla,
    window: &mut Window,
) {
    let mut path: Option<Path<Pixels>> = None;
    for shape in shapes {
        let [first, rest @ ..] = shape else {
            continue;
        };
        if rest.len() < 2 {
            continue;
        }
        let path = path.get_or_insert_with(|| Path::new(*first));
        path.move_to(*first);
        for point in rest {
            path.line_to(*point);
        }
    }
    if let Some(path) = path {
        window.paint_path(path, color);
    }
}

/// A straight line of `width` as a quad, if it has a length.
fn segment(from: Point<Pixels>, to: Point<Pixels>, width: f32) -> Option<[Point<Pixels>; 4]> {
    let (dx, dy) = (f32::from(to.x - from.x), f32::from(to.y - from.y));
    let length = (dx * dx + dy * dy).sqrt();
    (length > 0.0).then(|| {
        let scale = width / 2.0 / length;
        let normal = point(px(-dy * scale), px(dx * scale));
        [from + normal, to + normal, to - normal, from - normal]
    })
}

pub(super) fn line(points: &[Point<Pixels>], width: f32, color: Hsla, window: &mut Window) {
    // A single segment is a quad; only longer lines need joins.
    if let [from, to] = points {
        if let Some(quad) = segment(*from, *to, width) {
            polygon(&quad, color, window);
        }
        return;
    }
    let Some((first, rest)) = points.split_first() else {
        return;
    };
    let mut path = PathBuilder::stroke(px(width));
    path.move_to(*first);
    for point in rest {
        path.line_to(*point);
    }
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

/// Colors the scene needs, resolved once per frame.
#[derive(Clone, Copy)]
struct Palette {
    axes: [Hsla; 6],
    body: Hsla,
    cap: Hsla,
    grid: Hsla,
    shadow: Hsla,
    hovered: Option<usize>,
}

const FLOOR: f32 = -1.45;
const RADIUS: f32 = 0.34;
const HALF_HEIGHT: f32 = 0.45;
const SEGMENTS: usize = 28;

fn paint(
    pose: Pose,
    camera: Camera,
    trail: &[Vec3],
    colors: Palette,
    bounds: Bounds<Pixels>,
    window: &mut Window,
) {
    let size = bounds.size;
    let projection = Projection {
        camera,
        center: point(
            bounds.origin.x + size.width / 2.0,
            bounds.origin.y + size.height * 0.52,
        ),
        focal: f32::from(size.width.min(size.height)) * 1.7,
    };
    let emphasis = |slot: usize| match colors.hovered {
        Some(hovered) if hovered == slot => 1.0,
        Some(_) => 0.35,
        None => 0.8,
    };
    // Floor grid, in one color and so one path.
    let grid: Vec<_> = (0..=6)
        .flat_map(|step| {
            let offset = -1.5 + step as f32 * 0.5;
            [
                ([offset, FLOOR, -1.5], [offset, FLOOR, 1.5]),
                ([-1.5, FLOOR, offset], [1.5, FLOOR, offset]),
            ]
        })
        .filter_map(|(from, to)| segment(projection.at(from), projection.at(to), 1.0))
        .collect();
    polygons(grid.iter().map(|quad| quad.as_slice()), colors.grid, window);
    let center = pose.center();
    // Travel guides of the linear axes through the receiver.
    let guides = [
        (0, [0.0, -0.95, 0.0], [0.0, 0.95, 0.0]),
        (1, [0.0, 0.0, -0.65], [0.0, 0.0, 0.65]),
        (2, [-0.65, 0.0, 0.0], [0.65, 0.0, 0.0]),
    ];
    for (slot, from, to) in guides {
        let offset = match slot {
            0 => [center[0], 0.0, center[2]],
            1 => [center[0], center[1], 0.0],
            _ => [0.0, center[1], center[2]],
        };
        line(
            &[
                projection.at(add(from, offset)),
                projection.at(add(to, offset)),
            ],
            if colors.hovered == Some(slot) {
                3.0
            } else {
                1.5
            },
            colors.axes[slot].opacity(emphasis(slot)),
            window,
        );
    }
    // Shadow on the floor.
    let shadow: Vec<_> = (0..SEGMENTS)
        .map(|index| {
            let angle = index as f32 / SEGMENTS as f32 * std::f32::consts::TAU;
            let (sin, cos) = angle.sin_cos();
            projection.at([center[0] + cos * 0.42, FLOOR, center[2] + sin * 0.42])
        })
        .collect();
    polygon(&shadow, colors.shadow, window);
    // Motion trail of the receiver center, fading with age.
    // Eight steps of fading let neighboring segments share a path.
    let count = trail.len();
    let segments: Vec<_> = trail
        .windows(2)
        .enumerate()
        .filter_map(|(index, pair)| {
            let age = ((index + 1) as f32 / count.max(1) as f32 * 8.0).ceil() / 8.0;
            let quad = segment(projection.at(pair[0]), projection.at(pair[1]), 2.0)?;
            Some((age, quad))
        })
        .collect();
    for run in segments.chunk_by(|a, b| a.0 == b.0) {
        polygons(
            run.iter().map(|(_, quad)| quad.as_slice()),
            colors.axes[0].opacity(0.6 * run[0].0),
            window,
        );
    }
    // The receiver: a cylinder rotated by twist, roll and pitch.
    let [twist, roll, pitch] = pose.rotation();
    let place = |local: Vec3| {
        add(
            rotate_x(rotate_z(rotate_y(local, twist), roll), pitch),
            center,
        )
    };
    let ring = |y: f32| -> Vec<Vec3> {
        (0..SEGMENTS)
            .map(|index| {
                let angle = index as f32 / SEGMENTS as f32 * std::f32::consts::TAU;
                let (sin, cos) = angle.sin_cos();
                place([cos * RADIUS, y, sin * RADIUS])
            })
            .collect()
    };
    let top = ring(HALF_HEIGHT);
    let bottom = ring(-HALF_HEIGHT);
    let eye = {
        // The camera position in world space.
        rotate_y(rotate_x([0.0, 0.0, -DISTANCE], camera.pitch), -camera.yaw)
    };
    let light = normalize([-0.4, 0.8, -0.5]);
    let mut faces: Vec<(f32, [Point<Pixels>; 4], Hsla)> = Vec::with_capacity(SEGMENTS);
    for index in 0..SEGMENTS {
        let next = (index + 1) % SEGMENTS;
        let quad = [bottom[index], bottom[next], top[next], top[index]];
        let normal = normalize(cross(sub(quad[1], quad[0]), sub(quad[3], quad[0])));
        let middle = [
            (quad[0][0] + quad[2][0]) / 2.0,
            (quad[0][1] + quad[2][1]) / 2.0,
            (quad[0][2] + quad[2][2]) / 2.0,
        ];
        // Faces pointing away from the camera are hidden by the near side.
        if dot(normal, sub(eye, middle)) < 0.0 {
            continue;
        }
        // Eight shades let neighboring faces share a path.
        let shade = 0.55 + (0.45 * dot(normal, light).max(0.0) * 8.0).round() / 8.0;
        // A stripe marks the twist angle.
        let base = if index < 3 {
            colors.axes[3].opacity(emphasis(3).max(0.6))
        } else {
            colors.body
        };
        let color = gpui::Hsla {
            l: (base.l * shade).clamp(0.0, 1.0),
            ..base
        };
        let depth = projection.project(middle).1;
        faces.push((depth, quad.map(|corner| projection.at(corner)), color));
    }
    faces.sort_by(|a, b| b.0.total_cmp(&a.0));
    for run in faces.chunk_by(|a, b| a.2 == b.2) {
        polygons(
            run.iter().map(|(_, quad, _)| quad.as_slice()),
            run[0].2,
            window,
        );
    }
    // The cap facing the camera.
    let up = sub(place([0.0, 1.0, 0.0]), center);
    let cap = if dot(up, sub(eye, center)) > 0.0 {
        &top
    } else {
        &bottom
    };
    let cap: Vec<_> = cap.iter().map(|corner| projection.at(*corner)).collect();
    polygon(&cap, colors.cap, window);
    line(&cap, 1.5, colors.axes[3].opacity(emphasis(3)), window);
    // Roll and pitch indicators: the receiver's own forward and side axes.
    let forward = [
        projection.at(place([0.0, 0.0, 0.0])),
        projection.at(place([0.0, 0.0, RADIUS + 0.35])),
    ];
    let side = [
        projection.at(place([0.0, 0.0, 0.0])),
        projection.at(place([RADIUS + 0.35, 0.0, 0.0])),
    ];
    line(
        &forward,
        if colors.hovered == Some(4) { 4.0 } else { 2.5 },
        colors.axes[4].opacity(emphasis(4)),
        window,
    );
    line(
        &side,
        if colors.hovered == Some(5) { 4.0 } else { 2.5 },
        colors.axes[5].opacity(emphasis(5)),
        window,
    );
}

/// The scene's colors: each axis's strip color in its device slot.
fn palette(axes: &[AxisScript], hovered: Option<AxisId>, style: &Style) -> Palette {
    let scheme = style.scheme;
    let mut slots = [None; 6];
    for (index, axis) in axes.iter().enumerate() {
        if let Some(slot) = CODES.iter().position(|code| *code == axis.id.to_string()) {
            slots[slot] = Some(index);
        }
    }
    let axis_colors =
        slots.map(|index| index.map_or(scheme.outline.hsla(), |index| style.axis_color(index)));
    let hovered_slot = hovered.and_then(|hovered| {
        let code = hovered.to_string();
        CODES.iter().position(|candidate| *candidate == code)
    });
    Palette {
        axes: axis_colors,
        body: scheme.secondary.hsla(),
        cap: scheme.primary.hsla().opacity(0.85),
        grid: scheme.outline_variant.hsla().opacity(0.7),
        shadow: gpui::black().opacity(if style.dark { 0.45 } else { 0.18 }),
        hovered: hovered_slot,
    }
}

/// The device view with its legend. The live layer draws the scene into the
/// view's frame.
pub(super) fn view(
    axes: &[AxisScript],
    hovered: Option<AxisId>,
    anchors: &Rc<RefCell<Anchors>>,
    style: &Style,
    cx: &mut Context<Player>,
) -> impl IntoElement + use<> {
    let scheme = style.scheme;
    let legend = axes.iter().enumerate().map(|(index, axis)| {
        let id = axis.id;
        let active = hovered == Some(id);
        div()
            .id(("modern-device-legend", index))
            .flex()
            .items_center()
            .gap(px(6.0))
            .px(px(6.0))
            .h(px(20.0))
            .rounded(shape::SMALL)
            .when(active, |chip| chip.bg(scheme.secondary_container.hsla()))
            .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                this.modern.hovered = hovered.then_some(id);
                cx.notify();
            }))
            .child(status_dot(style.axis_color(index)))
            .child(Type::LabelMedium.apply(div()).child(format!(
                "{id} {}",
                crate::app::axis::friendly_name(&axis.friendly_name)
            )))
    });
    div()
        .flex()
        .flex_col()
        .gap(px(4.0))
        .flex_1()
        .min_w(px(260.0))
        .child(
            div()
                .id("modern-device")
                .relative()
                .h(px(270.0))
                .rounded(shape::MEDIUM)
                .bg(style.container(0))
                .overflow_hidden()
                .cursor_grab()
                .on_drag(OrbitDrag, |_, _, _, cx| nothing(cx))
                .on_drag_move::<OrbitDrag>(cx.listener(
                    |this, event: &DragMoveEvent<OrbitDrag>, _, cx| {
                        let position = event.event.position;
                        if let Some((previous, _)) = this.modern.drag_origin {
                            let delta = position - previous;
                            let camera = &mut this.modern.camera;
                            camera.yaw += f32::from(delta.x) * 0.01;
                            camera.pitch =
                                (camera.pitch + f32::from(delta.y) * 0.01).clamp(-0.2, 1.2);
                            cx.notify();
                        }
                        this.modern.drag_origin = Some((position, 0.0));
                    },
                ))
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(|this, _, _, _| this.modern.drag_origin = None),
                )
                .on_mouse_up_out(
                    MouseButton::Left,
                    cx.listener(|this, _, _, _| this.modern.drag_origin = None),
                )
                .child(live::anchor(anchors, Slot::Device)),
        )
        .child(div().flex().flex_wrap().gap(px(2.0)).children(legend))
        // The faders show positions after each output's limits; the device
        // shows the motion those limits are applied to.
        .child(
            Type::BodySmall
                .apply(div())
                .px(px(4.0))
                .text_color(style.scheme.on_surface_variant.hsla())
                .child(tr().msg_ui_device_caption()),
        )
}

/// The device in `pose` with its recent trail, and the button that resets
/// the camera above it.
pub(super) fn scene(
    pose: Pose,
    axes: &[AxisScript],
    hovered: Option<AxisId>,
    camera: Camera,
    trail: Vec<Vec3>,
    style: &Style,
    cx: &mut Context<Player>,
) -> impl IntoElement + use<> {
    let colors = palette(axes, hovered, style);
    div()
        .relative()
        .size_full()
        .child(
            canvas(
                |_, _, _| {},
                move |bounds, (), window, _| {
                    paint(pose, camera, &trail, colors, bounds, window);
                },
            )
            .absolute()
            .inset_0(),
        )
        .child(
            div().absolute().top(px(4.0)).right(px(4.0)).child(
                material::icon_button(
                    "modern-device-reset",
                    IconName::Undo2,
                    tr().msg_ui_device_reset_view(),
                    false,
                    cx,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.modern.camera = Camera::default();
                    cx.notify();
                })),
            ),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotations_preserve_length_and_compose() {
        let point = [0.3, -0.2, 0.9];
        for rotated in [
            rotate_x(point, 0.7),
            rotate_y(point, -1.1),
            rotate_z(point, 2.4),
        ] {
            assert!((dot(rotated, rotated) - dot(point, point)).abs() < 1e-5);
        }
        let quarter = rotate_y([1.0, 0.0, 0.0], std::f32::consts::FRAC_PI_2);
        assert!((quarter[2] + 1.0).abs() < 1e-5);
    }

    #[test]
    fn a_centered_pose_rests_at_the_origin() {
        let pose = Pose { values: [0.5; 6] };
        assert_eq!(pose.center(), [0.0, 0.0, 0.0]);
        assert_eq!(pose.rotation(), [0.0, 0.0, 0.0]);
        let raised = Pose {
            values: [1.0, 0.5, 0.5, 0.5, 0.5, 0.5],
        };
        assert!(raised.center()[1] > 0.9);
    }

    #[test]
    fn nearer_points_project_larger() {
        let projection = Projection {
            camera: Camera {
                yaw: 0.0,
                pitch: 0.0,
            },
            center: point(px(0.0), px(0.0)),
            focal: 100.0,
        };
        let near = projection.at([1.0, 0.0, -1.0]);
        let far = projection.at([1.0, 0.0, 1.0]);
        assert!(near.x > far.x);
    }
}
