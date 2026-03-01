//! Interpolation settings and a disposable preview built with the playback interpolator.

use crate::app::theme::{Palette, colors};
use std::rc::Rc;

use gpui::{
    App, Bounds, CursorStyle, Entity, FontWeight, HitboxBehavior, IntoElement, MouseDownEvent,
    PathBuilder, Pixels, SharedString, WeakEntity, Window, canvas, div, point, prelude::*, px,
};
use gpui_component::{Icon, popover::Popover};
use rfp_core::{
    axis::AxisId,
    keyframes::{Keyframe, Keyframes},
    math::Interpolation,
    playback::AxisControl,
};

use super::{
    paint_dot, popup_toolbar_button,
    selection::{Choice, Selection, selection_row},
};
use crate::{
    app::{AxisScript, Player, timeline::checkerboard},
    i18n::tr,
};

pub(super) const MODES: [Interpolation; 4] = [
    Interpolation::Linear,
    Interpolation::Pchip,
    Interpolation::Makima,
    Interpolation::Step,
];

pub(super) fn trigger(
    axis: &AxisScript,
    custom: Option<gpui_component::button::Button>,
    cx: &gpui::Context<Player>,
) -> impl IntoElement {
    let owner = cx.entity().downgrade();
    let axis = axis.id;
    Popover::new("axis-interpolation")
        .appearance(false)
        .trigger(custom.unwrap_or_else(|| {
            popup_toolbar_button(
                "axis-interpolation-trigger",
                Icon::default()
                    .path("rfp/chart-bell-curve.svg")
                    .text_color(Palette::get(cx).mid),
                20.0,
            )
            .tooltip(tr().msg_motion_interpolation())
            .accessibility_label(tr().msg_motion_interpolation())
        }))
        .content(move |_, window, cx| panel(&owner, axis, window, cx))
}

pub(super) fn panel<T: 'static>(
    owner: &WeakEntity<Player>,
    axis: AxisId,
    window: &mut Window,
    cx: &mut gpui::Context<T>,
) -> gpui::Div {
    let material = crate::app::ui::Interface::modern(cx);
    let panel = div()
        .w(px(180.0))
        .px(px(10.0))
        .pt(px(18.0))
        .pb(px(17.0))
        .flex()
        .flex_col()
        .bg(Palette::get(cx).panel())
        .rounded(px(3.0))
        .shadow_md()
        .text_size(px(13.0))
        .font_weight(FontWeight::NORMAL)
        .text_color(Palette::get(cx).tone(0x333333, 0xf1f1f1))
        .line_height(px(15.0));
    let Some(owner_entity) = owner.upgrade() else {
        return panel;
    };
    let Some(current) = owner_entity
        .read(cx)
        .axes
        .iter()
        .find(|model| model.id == axis)
        .map(|model| model.settings.interpolation)
    else {
        return panel;
    };
    let key = SharedString::from(format!("interpolation-preview-{axis}"));
    let preview = window.use_keyed_state(key, cx, |_, _| Preview::new());
    panel
        .child(
            div()
                .mb(px(18.0))
                .shadow_sm()
                .child(graph(preview, current, cx)),
        )
        .child(selection_row(
            axis,
            owner,
            Selection {
                id: "interpolation-mode",
                label: tr().msg_motion_interpolation_type().into(),
                value: display_name(current, material).into(),
                choices: MODES
                    .into_iter()
                    .map(|mode| Choice {
                        name: display_name(mode, material).into(),
                        action: AxisControl::Interpolation(mode),
                        checked: mode == current,
                        disabled: false,
                    })
                    .collect(),
                clear: None,
            },
            cx,
        ))
}

/// The mode's name as the mixer interface shows it.
pub(in crate::app) fn display_name(mode: Interpolation, material: bool) -> String {
    match mode {
        Interpolation::Pchip if material => tr().msg_motion_interpolation_smooth_pchip(),
        Interpolation::Makima if material => tr().msg_motion_interpolation_smooth_makima(),
        mode => mode_name(mode),
    }
}

pub(in crate::app) fn mode_name(mode: Interpolation) -> String {
    let text = tr();
    match mode {
        Interpolation::Linear => text.msg_motion_interpolation_linear(),
        Interpolation::Pchip => text.msg_motion_interpolation_pchip(),
        Interpolation::Makima => text.msg_motion_interpolation_makima(),
        Interpolation::Step => text.msg_motion_interpolation_step(),
    }
}

struct Preview {
    seed: u64,
    frames: Rc<Keyframes>,
    sampled: Option<(Interpolation, Rc<[Keyframe]>)>,
}

impl Preview {
    fn new() -> Self {
        let seed = getrandom::u64().unwrap_or(0xe794_bb56_39a7_11c2);
        Self {
            seed,
            frames: Rc::new(example_frames(seed)),
            sampled: None,
        }
    }

    fn regenerate(&mut self) {
        self.seed = getrandom::u64().unwrap_or(self.seed.rotate_left(13).wrapping_add(1));
        self.frames = Rc::new(example_frames(self.seed));
        self.sampled = None;
    }

    fn curve(&mut self, mode: Interpolation) -> Rc<[Keyframe]> {
        if let Some((previous, curve)) = &self.sampled
            && *previous == mode
        {
            return curve.clone();
        }
        let mut points = Vec::with_capacity(105);
        for (index, pair) in self.frames.windows(2).enumerate() {
            let mut x = pair[0].position;
            while x < pair[1].position {
                if let Some(y) = self.frames.interpolate(index, x, mode) {
                    points.push(Keyframe::new(x, y.clamp(0.0, 1.0)));
                }
                x += 0.01;
            }
        }
        let points = Rc::<[Keyframe]>::from(points);
        self.sampled = Some((mode, points.clone()));
        points
    }
}

// Eight evenly spaced keyframes, grouped in level runs with fixed 50% ends.
// The original generates a new random example when the plot is pressed.
fn example_frames(seed: u64) -> Keyframes {
    let mut frames = Vec::with_capacity(8);
    frames.push(Keyframe::new(0.0, 0.5));
    let mut level = None;
    for draw in seed.to_le_bytes() {
        if frames.len() == 7 {
            break;
        }
        let next = match level {
            None => draw % 6,
            Some(previous) => (previous + 1 + draw % 5) % 6,
        };
        level = Some(next);
        let run = (1 + usize::from(draw / 6) % 3).min(7 - frames.len());
        for _ in 0..run {
            frames.push(Keyframe::new(
                frames.len() as f64 / 7.0,
                f64::from(next) / 5.0,
            ));
        }
    }
    frames.push(Keyframe::new(1.0, 0.5));
    Keyframes::from_frames(frames)
}

fn graph(preview: Entity<Preview>, mode: Interpolation, cx: &mut App) -> impl IntoElement {
    let (frames, curve) = preview.update(cx, |preview, _| {
        (preview.frames.clone(), preview.curve(mode))
    });
    canvas(
        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        move |bounds, hitbox, window, cx| {
            window.set_cursor_style(CursorStyle::PointingHand, &hitbox);
            window.on_mouse_event(move |_: &MouseDownEvent, phase, window, cx| {
                if phase.capture() && hitbox.is_hovered(window) {
                    preview.update(cx, |preview, cx| {
                        preview.regenerate();
                        cx.notify();
                    });
                    window.refresh();
                    cx.stop_propagation();
                }
            });

            checkerboard(bounds, 8.0, window, Palette::get(cx));
            let mut line = PathBuilder::stroke(px(1.5));
            if let Some((first, rest)) = curve.split_first() {
                line.move_to(plot(first, bounds));
                for sample in rest {
                    line.line_to(plot(sample, bounds));
                }
                if let Ok(line) = line.build() {
                    window.paint_path(line, Palette::get(cx).tone(0x333333, 0xf1f1f1));
                }
            }
            for frame in frames.iter() {
                let center = plot(frame, bounds);
                paint_dot(center, 3.0, 0x333333, window);
                paint_dot(center, 2.0, colors::WHITE, window);
            }
        },
    )
    .w(px(160.0))
    .h(px(80.0))
}

fn plot(frame: &Keyframe, bounds: Bounds<Pixels>) -> gpui::Point<Pixels> {
    bounds.origin
        + point(
            bounds.size.width * frame.position as f32,
            bounds.size.height * frame.value as f32,
        )
}
