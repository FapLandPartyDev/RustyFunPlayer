//! Per-axis smart-limit editor and animated preview.

use crate::app::theme::{Palette, colors};
use crate::app::widgets::field_label;
use crate::app::widgets::heading_features;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::{Duration, Instant},
};

use gpui::{
    App, Bounds, Context, CursorStyle, FontWeight, HitboxBehavior, IntoElement, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, PathBuilder, Pixels, Point, SharedString,
    WeakEntity, Window, canvas, div, point, prelude::*, px, rgb, svg,
};
use gpui_component::{Icon, popover::Popover};
use rfp_core::{
    axis::AxisId,
    playback::{AxisControl, LimitPoint, SmartLimitMode},
};

use super::{
    NumericKind, numeric_row, paint_dot, popup_state, popup_toolbar_button,
    selection::{Choice, Selection, selection_row, set},
};
use crate::{
    app::{AxisScript, Player, timeline::checkerboard, widgets::all_small_caps},
    i18n::tr,
};

const PLOT_SIZE: f32 = 125.0;
const POINT_RADIUS: f32 = 6.0;

pub(super) fn trigger(
    axis: &AxisScript,
    custom: Option<gpui_component::button::Button>,
    cx: &Context<Player>,
) -> impl IntoElement {
    let owner = cx.entity().downgrade();
    let id = axis.id;
    let color = if axis.settings.smart_limit_input_axis.is_some() {
        colors::ACTIVE
    } else {
        colors::BLUE_GREY_400
    };
    Popover::new("axis-smart-limit")
        .appearance(false)
        .trigger(custom.unwrap_or_else(|| {
            popup_toolbar_button(
                "axis-smart-limit-trigger",
                Icon::default()
                    .path("rfp/chart-sankey-variant.svg")
                    .text_color(rgb(color)),
                18.0,
            )
            .tooltip(tr().msg_motion_smart_limit())
            .accessibility_label(tr().msg_motion_smart_limit())
        }))
        .content(move |_, window, cx| panel(&owner, id, window, cx))
}

pub(super) fn panel<T: 'static>(
    owner: &WeakEntity<Player>,
    axis: AxisId,
    window: &mut Window,
    cx: &mut Context<T>,
) -> gpui::Div {
    let material = crate::app::ui::Interface::modern(cx);
    let panel = div()
        .w(px(215.0))
        .p(px(10.0))
        .pt(px(14.0))
        .pb(px(18.0))
        .flex()
        .flex_col()
        .bg(Palette::get(cx).panel())
        .rounded(px(3.0))
        .shadow_md()
        .text_size(px(13.0))
        .font_weight(FontWeight::NORMAL)
        .text_color(Palette::get(cx).tone(0x333333, 0xf1f1f1))
        .line_height(px(15.0));
    let Some(player) = owner.upgrade() else {
        return panel;
    };
    let player = player.read(cx);
    let Some(model) = player.axes.iter().find(|model| model.id == axis) else {
        return panel;
    };
    let input = model.settings.smart_limit_input_axis;
    let mode = model.settings.smart_limit_mode;
    let target = model.motion.fields[NumericKind::SmartLimitTarget as usize]
        .input
        .clone();
    let axes = player.axes.iter().map(|model| model.id).collect::<Vec<_>>();
    let points = model.settings.smart_limit_points.clone();

    let graph_key = SharedString::from(format!("smart-limit-graph-{axis}"));
    let graph = window
        .use_keyed_state(graph_key, cx, |_, _| Rc::new(Graph::new()))
        .read(cx)
        .clone();
    let editor_key = SharedString::from(format!("smart-limit-editor-{axis}"));
    let numeric = popup_state(editor_key, owner, axis, window, cx);
    if !window.is_window_active() {
        graph.drag.borrow_mut().take();
    }
    // The preview sweeps continuously, except while it rests at either end.
    // Skip those frames and redraw once when the sweep resumes.
    match graph.preview_hold() {
        None => window.request_animation_frame(),
        Some(remaining) if !graph.resume_scheduled.replace(true) => {
            let resume = graph.clone();
            let timer = cx.background_executor().clone();
            cx.spawn_in(window, async move |popover, cx| {
                timer.timer(remaining).await;
                resume.resume_scheduled.set(false);
                let _ = popover.update(cx, |_, cx| cx.notify());
            })
            .detach();
        }
        Some(_) => {}
    }
    let preview = graph.preview_input();
    let factor = LimitPoint::sample_curve(&points, preview).unwrap_or(100.0);
    let input_label = input.map(|input| input.to_string());
    let input_name = input_label.as_deref().unwrap_or_default();
    let text = tr();
    let when = if input_name.is_empty() {
        text.msg_motion_smart_limit_when_axis(text.percent(preview, 0))
    } else {
        text.msg_motion_smart_limit_when_input(input_name, text.percent(preview, 0))
    };
    let value_mode = mode == SmartLimitMode::Value;
    let limit = if value_mode {
        text.msg_motion_smart_limit_range(axis.to_string(), text.percent(factor, 0))
    } else {
        text.msg_motion_smart_limit_speed(axis.to_string(), text.percent(factor, 0))
    };

    panel
        .child(selection_row(
            axis,
            owner,
            Selection {
                id: "smart-limit-input",
                label: text.msg_motion_smart_limit_input_axis().into(),
                value: input_label.unwrap_or_default().into(),
                choices: axes
                    .into_iter()
                    .map(|candidate| Choice {
                        name: candidate.to_string().into(),
                        action: AxisControl::SmartLimitInput(Some(candidate)),
                        checked: input == Some(candidate),
                        disabled: axis == candidate,
                    })
                    .collect(),
                clear: input.map(|_| AxisControl::SmartLimitInput(None)),
            },
            cx,
        ))
        .child(div().mx_auto().mb(px(20.0)).child(graph_view(
            graph,
            points,
            Some(preview),
            window,
            Palette::get(cx),
            {
                let owner = owner.clone();
                move |points, cx| set(&owner, axis, AxisControl::SmartLimitPoints(points), cx)
            },
        )))
        .child(selection_row(
            axis,
            owner,
            Selection {
                id: "smart-limit-mode",
                label: text.msg_motion_smart_limit_mode().into(),
                value: mode_name(mode).into(),
                choices: [SmartLimitMode::Value, SmartLimitMode::Speed]
                    .into_iter()
                    .map(|candidate| Choice {
                        name: mode_name(candidate).into(),
                        action: AxisControl::SmartLimitMode(candidate),
                        checked: mode == candidate,
                        disabled: false,
                    })
                    .collect(),
                clear: Some(AxisControl::SmartLimitMode(SmartLimitMode::Value)),
            },
            cx,
        ))
        .when(value_mode, |panel| {
            panel.child(numeric_row(
                numeric,
                NumericKind::SmartLimitTarget,
                &target,
                window,
                cx,
            ))
        })
        // Without an input axis nothing drives the limit; the mixer says so
        // instead of explaining a rule that does not apply.
        .when(material && input.is_none(), |panel| {
            panel.child(
                div()
                    .mt(px(8.0))
                    .text_color(
                        crate::app::ui::style::Style::get(cx)
                            .scheme
                            .on_surface_variant
                            .hsla(),
                    )
                    .child(text.msg_motion_smart_limit_choose_input()),
            )
        })
        .when(!material || input.is_some(), |panel| {
            panel
                .child(caption(text.msg_motion_smart_limit_when(), cx))
                .child(
                    div()
                        .when(input.is_none() && !material, |row| row.pl(px(5.0)))
                        .child(when),
                )
                .child(caption(text.msg_motion_smart_limit_then(), cx))
                .child(div().line_height(px(18.0)).child(limit))
                .when(value_mode, |panel| {
                    panel.child(
                        div()
                            .line_height(px(19.0))
                            .child(text.msg_motion_smart_limit_from_target()),
                    )
                })
        })
}

fn caption(label: String, cx: &App) -> gpui::Div {
    div()
        .mt(px(10.0))
        .font_weight(FontWeight::BOLD)
        .font_features(heading_features(cx))
        .text_size(px(12.0))
        .child(field_label(label, cx))
}

fn mode_name(mode: SmartLimitMode) -> String {
    match mode {
        SmartLimitMode::Value => tr().msg_motion_smart_limit_mode_value(),
        SmartLimitMode::Speed => tr().msg_motion_smart_limit_mode_speed(),
    }
}

struct Graph {
    opened: Instant,
    bounds: Cell<Option<Bounds<Pixels>>>,
    drag: RefCell<Option<Drag>>,
    pointer_in_plot: Cell<bool>,
    resume_scheduled: Cell<bool>,
}

struct Drag {
    points: Vec<LimitPoint>,
    index: usize,
    offset: Point<Pixels>,
}

impl Graph {
    fn new() -> Self {
        Self {
            opened: Instant::now(),
            bounds: Cell::new(None),
            drag: RefCell::new(None),
            pointer_in_plot: Cell::new(false),
            resume_scheduled: Cell::new(false),
        }
    }

    fn preview_cycle(&self) -> f64 {
        self.opened.elapsed().as_secs_f64() % 7.0
    }

    /// Time until the preview moves again while it holds at 0% or 100%.
    fn preview_hold(&self) -> Option<Duration> {
        preview_hold_at(self.preview_cycle())
    }

    fn preview_input(&self) -> f64 {
        preview_input_at(self.preview_cycle())
    }
}

/// [`Graph::preview_hold`] at `elapsed` seconds into the 7 s preview cycle.
fn preview_hold_at(elapsed: f64) -> Option<Duration> {
    let end = if elapsed < 0.5 {
        0.5
    } else if (3.5..4.0).contains(&elapsed) {
        4.0
    } else {
        return None;
    };
    Some(Duration::from_secs_f64(end - elapsed))
}

/// [`Graph::preview_input`] at `elapsed` seconds into the 7 s preview cycle.
fn preview_input_at(elapsed: f64) -> f64 {
    match elapsed {
        elapsed if elapsed < 0.5 => 0.0,
        elapsed if elapsed < 3.5 => (elapsed - 0.5) / 3.0 * 100.0,
        elapsed if elapsed < 4.0 => 100.0,
        elapsed => (7.0 - elapsed) / 3.0 * 100.0,
    }
}

pub(in crate::app) fn configuration_graph<Save>(
    points: Vec<LimitPoint>,
    window: &mut Window,
    cx: &mut App,
    save: Save,
) -> impl IntoElement + use<Save>
where
    Save: Fn(Vec<LimitPoint>, &mut App) + Clone + 'static,
{
    let graph = window
        .use_keyed_state("shortcut-smart-limit-graph", cx, |_, _| {
            Rc::new(Graph::new())
        })
        .read(cx)
        .clone();
    if !window.is_window_active() {
        graph.drag.borrow_mut().take();
    }
    graph_view(graph, points, None, window, Palette::get(cx), save)
}

fn graph_view<Save>(
    graph: Rc<Graph>,
    mut points: Vec<LimitPoint>,
    preview: Option<f64>,
    window: &Window,
    palette: Palette,
    save: Save,
) -> impl IntoElement + use<Save>
where
    Save: Fn(Vec<LimitPoint>, &mut App) + Clone + 'static,
{
    if let Some(drag) = graph.drag.borrow().as_ref() {
        points.clone_from(&drag.points);
    }
    let tooltip = graph.bounds.get().and_then(|bounds| {
        let mouse = window.mouse_position();
        let index = graph
            .drag
            .borrow()
            .as_ref()
            .map(|drag| drag.index)
            .or_else(|| hit_point(&points, bounds, mouse))?;
        let value = *points.get(index)?;
        let position = to_plot(value, bounds) - bounds.origin;
        Some(
            div()
                .absolute()
                .top(position.y - px(5.0))
                .right(px(160.0) - position.x)
                // Give the card room to grow left of the plot even for
                // points near the left edge. The card keeps its text width.
                .w(px(100.0))
                .flex()
                .justify_end()
                .child(
                    div()
                        .flex_none()
                        .whitespace_nowrap()
                        .px(px(4.0))
                        .py(px(2.0))
                        .bg(palette.panel())
                        .rounded_sm()
                        .shadow_sm()
                        .child(tr().msg_motion_smart_limit_point(
                            tr().percent(value.input, 0),
                            tr().percent(value.output, 0),
                        )),
                ),
        )
    });
    div()
        .relative()
        .size(px(175.0))
        .child(axis_label(tr().percent(0.0, 0), 18.0, 158.0, 9.0))
        .child(
            axis_label(tr().msg_motion_smart_limit_plot_input(), 71.0, 157.0, 11.0)
                .when(palette.surfaces.is_none(), |label| {
                    label.font_features(all_small_caps())
                }),
        )
        .child(axis_label(tr().percent(100.0, 0), 139.0, 158.0, 9.0))
        .child(
            svg()
                .absolute()
                .left_0()
                .top_0()
                .w(px(25.0))
                .h(px(175.0))
                .path("charts/smart-limit-output.svg")
                .text_color(palette.tone(0x333333, 0xf1f1f1)),
        )
        .child(
            div()
                .absolute()
                .left(px(25.0))
                .top(px(25.0))
                .size(px(PLOT_SIZE))
                .shadow_sm()
                .child(
                    canvas(
                        |bounds, window, _| {
                            window.insert_hitbox(
                                bounds.dilate(px(POINT_RADIUS)),
                                HitboxBehavior::Normal,
                            )
                        },
                        move |bounds, hitbox, window, _| {
                            graph.bounds.set(Some(bounds));
                            if hit_point(&points, bounds, window.mouse_position()).is_some()
                                || graph.drag.borrow().is_some()
                            {
                                window.set_cursor_style(CursorStyle::PointingHand, &hitbox);
                            }
                            paint_plot(&points, preview, bounds, window, palette);
                            let down_graph = graph.clone();
                            let save_click = save.clone();
                            window.on_mouse_event(
                                move |event: &MouseDownEvent, phase, window, cx| {
                                    if !phase.capture()
                                        || event.button != MouseButton::Left
                                        || !hitbox.is_hovered(window)
                                    {
                                        return;
                                    }
                                    let hit = hit_point(&points, bounds, event.position);
                                    if event.click_count == 2 {
                                        let mut curve = points.clone();
                                        match hit {
                                            Some(index) if curve.len() > 1 => {
                                                curve.remove(index);
                                            }
                                            Some(_) => return,
                                            None if bounds.contains(&event.position) => {
                                                insert_point(
                                                    &mut curve,
                                                    from_plot(event.position, bounds),
                                                );
                                            }
                                            None => return,
                                        }
                                        save_click(curve, cx);
                                    } else if let Some(index) = hit {
                                        down_graph.drag.replace(Some(Drag {
                                            points: points.clone(),
                                            index,
                                            offset: event.position - to_plot(points[index], bounds),
                                        }));
                                    } else {
                                        return;
                                    }
                                    cx.stop_propagation();
                                },
                            );
                            let move_graph = graph.clone();
                            window.on_mouse_event(
                                move |event: &MouseMoveEvent, phase, window, cx| {
                                    if !phase.capture() {
                                        return;
                                    }
                                    // Hover feedback cannot rely on the preview's
                                    // animation frames, which pause at its ends.
                                    let inside =
                                        bounds.dilate(px(POINT_RADIUS)).contains(&event.position);
                                    let was_inside = move_graph.pointer_in_plot.replace(inside);
                                    if inside || was_inside {
                                        window.refresh();
                                    }
                                    let mut state = move_graph.drag.borrow_mut();
                                    if event.pressed_button != Some(MouseButton::Left)
                                        || !window.is_window_active()
                                    {
                                        state.take();
                                        return;
                                    }
                                    let Some(drag) = state.as_mut() else { return };
                                    let value = from_plot(event.position - drag.offset, bounds);
                                    if drag.points[drag.index] != value {
                                        drag.points.remove(drag.index);
                                        drag.index = insert_point(&mut drag.points, value);
                                        save(drag.points.clone(), cx);
                                    }
                                    cx.stop_propagation();
                                },
                            );
                            window.on_mouse_event(
                                move |event: &MouseUpEvent, phase, window, cx| {
                                    if phase.capture()
                                        && event.button == MouseButton::Left
                                        && graph.drag.borrow_mut().take().is_some()
                                    {
                                        window.refresh();
                                        cx.stop_propagation();
                                    }
                                },
                            );
                        },
                    )
                    .size(px(PLOT_SIZE)),
                ),
        )
        .when_some(tooltip, |graph, tooltip| graph.child(tooltip))
}

fn axis_label(label: String, x: f32, y: f32, font_size: f32) -> gpui::Div {
    div()
        .absolute()
        .left(px(x))
        .top(px(y))
        .font_weight(FontWeight::BOLD)
        .text_size(px(font_size))
        .child(label)
}

fn insert_point(points: &mut Vec<LimitPoint>, value: LimitPoint) -> usize {
    let index = points.partition_point(|point| point.input <= value.input);
    points.insert(index, value);
    index
}

fn from_plot(position: Point<Pixels>, bounds: Bounds<Pixels>) -> LimitPoint {
    let x = f64::from(f32::from(position.x - bounds.origin.x)) / f64::from(PLOT_SIZE);
    let y = f64::from(f32::from(position.y - bounds.origin.y)) / f64::from(PLOT_SIZE);
    LimitPoint {
        input: x.clamp(0.0, 1.0) * 100.0,
        output: (1.0 - y.clamp(0.0, 1.0)) * 100.0,
    }
}

fn to_plot(value: LimitPoint, bounds: Bounds<Pixels>) -> Point<Pixels> {
    bounds.origin
        + point(
            px(PLOT_SIZE * (value.input / 100.0) as f32),
            px(PLOT_SIZE * (1.0 - value.output / 100.0) as f32),
        )
}

fn hit_point(points: &[LimitPoint], bounds: Bounds<Pixels>, mouse: Point<Pixels>) -> Option<usize> {
    points.iter().rposition(|value| {
        let delta = mouse - to_plot(*value, bounds);
        f32::from(delta.x).powi(2) + f32::from(delta.y).powi(2) <= POINT_RADIUS.powi(2)
    })
}

fn paint_plot(
    points: &[LimitPoint],
    preview: Option<f64>,
    bounds: Bounds<Pixels>,
    window: &mut Window,
    palette: Palette,
) {
    checkerboard(bounds, 8.0, window, palette);
    let (Some(first), Some(last)) = (points.first(), points.last()) else {
        return;
    };
    let mut line = PathBuilder::stroke(px(1.5));
    line.move_to(to_plot(
        LimitPoint {
            input: 0.0,
            ..*first
        },
        bounds,
    ));
    for value in points {
        line.line_to(to_plot(*value, bounds));
    }
    line.line_to(to_plot(
        LimitPoint {
            input: 100.0,
            ..*last
        },
        bounds,
    ));
    if let Ok(line) = line.build() {
        window.paint_path(line, palette.tone(0x333333, 0xf1f1f1));
    }
    for value in points {
        paint_dot(
            to_plot(*value, bounds),
            POINT_RADIUS,
            colors::BLUE_GREY_400,
            window,
        );
    }
    if let Some(preview) = preview
        && let Some(output) = LimitPoint::sample_curve(points, preview)
    {
        let scrubber = to_plot(
            LimitPoint {
                input: preview,
                output,
            },
            bounds,
        );
        paint_dot(scrubber, 3.0, 0x333333, window);
        paint_dot(scrubber, 2.0, colors::WHITE, window);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_holds_only_while_resting_at_either_end() {
        let hold = |elapsed| preview_hold_at(elapsed).map(|hold| hold.as_secs_f64());
        assert_eq!(hold(0.0), Some(0.5));
        assert_eq!(hold(0.25), Some(0.25));
        assert_eq!(hold(0.5), None, "the upward sweep starts at 0.5 s");
        assert_eq!(hold(2.0), None);
        assert_eq!(hold(3.5), Some(0.5));
        assert_eq!(hold(3.75), Some(0.25));
        assert_eq!(hold(4.0), None, "the downward sweep starts at 4 s");
        assert_eq!(hold(6.99), None);
    }

    #[test]
    fn preview_input_is_constant_exactly_while_held() {
        for step in 0..700 {
            let elapsed = f64::from(step) / 100.0;
            let held = preview_hold_at(elapsed).is_some();
            let input = preview_input_at(elapsed);
            if held {
                // A skipped frame would have shown the same input.
                let resume = elapsed + preview_hold_at(elapsed).map_or(0.0, |d| d.as_secs_f64());
                let resumed = preview_input_at(resume);
                assert!((input - resumed).abs() < 1e-6, "at {elapsed} s: {resumed}");
                assert!(input == 0.0 || input == 100.0, "at {elapsed} s");
            } else {
                assert!(input > 0.0 && input < 100.0 || elapsed == 0.5 || elapsed == 4.0);
            }
        }
    }
}
