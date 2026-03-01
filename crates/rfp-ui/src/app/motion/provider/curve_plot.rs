//! Native drag-and-drop curve editor with the current playback scrubber.

use std::{cell::RefCell, rc::Rc, sync::Arc};

use gpui::{
    App, Bounds, CursorStyle, ElementId, HitboxBehavior, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, PathBuilder, Pixels, Point, Window, canvas, div, fill, point,
    prelude::*, px, size,
};
use rfp_core::{
    keyframes::{Keyframe, Keyframes},
    math::Interpolation,
    playback::providers::{CurveParameters, build_curve_frames},
};

use crate::{
    app::{
        motion::paint_dot,
        theme::{Palette, colors},
        timeline::checkerboard,
    },
    i18n::tr,
};

pub(in crate::app) struct CurvePlot {
    pub points: Arc<[Keyframe]>,
    pub parameters: CurveParameters,
    pub played_time: Option<f64>,
}

#[derive(Default)]
struct State {
    bounds: Option<Bounds<Pixels>>,
    drag: Option<Drag>,
    hovered: Option<usize>,
    cached: Option<Cached>,
}

struct Drag {
    points: Arc<[Keyframe]>,
    index: usize,
    offset: Point<Pixels>,
}

struct Cached {
    points: Arc<[Keyframe]>,
    parameters: CurveParameters,
    preview: Option<Rc<Preview>>,
}

struct Preview {
    keys: Keyframes,
    line: Vec<Keyframe>,
}

impl State {
    fn preview(
        &mut self,
        points: &Arc<[Keyframe]>,
        parameters: CurveParameters,
    ) -> Option<Rc<Preview>> {
        if let Some(cache) = &self.cached
            && Arc::ptr_eq(&cache.points, points)
            && cache.parameters == parameters
        {
            return cache.preview.clone();
        }
        let preview = build_curve_frames(
            points,
            parameters.duration,
            parameters.interpolation,
            parameters.looping,
        )
        .map(|keys| {
            let duration = parameters.duration;
            let line = if parameters.interpolation == Interpolation::Linear {
                sample_line(
                    &keys,
                    parameters.interpolation,
                    std::iter::once(0.0)
                        .chain(
                            keys.iter()
                                .map(|key| key.position)
                                .filter(|&x| 0.0 < x && x < duration),
                        )
                        .chain(std::iter::once(duration)),
                )
            } else {
                sample_line(
                    &keys,
                    parameters.interpolation,
                    (0..100).map(|sample| f64::from(sample) * duration / 99.0),
                )
            };
            Rc::new(Preview { keys, line })
        });
        self.cached = Some(Cached {
            points: points.clone(),
            parameters,
            preview: preview.clone(),
        });
        preview
    }
}

pub(in crate::app) fn render(
    view: CurvePlot,
    key: impl Into<ElementId>,
    publish: impl Fn(Arc<[Keyframe]>, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> gpui::Div {
    let state = window
        .use_keyed_state(key, cx, |_, _| Rc::new(RefCell::new(State::default())))
        .read(cx)
        .clone();
    let parameters = view.parameters;
    let palette = Palette::get(cx);
    let duration = parameters.duration;
    let (points, preview, tip) = {
        let mut state = state.borrow_mut();
        let points = state
            .drag
            .as_ref()
            .map_or_else(|| view.points.clone(), |drag| drag.points.clone());
        let preview = state.preview(&points, parameters);
        let tip = state.bounds.and_then(|bounds| {
            let index = state
                .drag
                .as_ref()
                .map(|drag| drag.index)
                .or_else(|| nearest(&points, bounds, duration, window.mouse_position()))?;
            let value = points[index];
            let position = screen_position(value, bounds, duration) - bounds.origin;
            Some(
                div()
                    .absolute()
                    .top(position.y - px(9.0))
                    .right(bounds.size.width - position.x + px(5.0))
                    .px(px(4.0))
                    .py(px(2.0))
                    .rounded_sm()
                    .bg(palette.panel())
                    .shadow_sm()
                    .whitespace_nowrap()
                    .child(tr().msg_motion_curve_point(
                        tr().number(value.position, 1),
                        tr().percent(100.0 * value.value, 0),
                    )),
            )
        });
        (points, preview, tip)
    };
    let publish = Rc::new(publish);
    div()
        .relative()
        .w_full()
        .h(px(150.0))
        .shadow_sm()
        .child(
            canvas(
                |bounds, window, _| {
                    window.insert_hitbox(bounds.dilate(px(5.0)), HitboxBehavior::Normal)
                },
                move |bounds, hitbox, window, _| {
                    state.borrow_mut().bounds = Some(bounds);
                    if state.borrow().drag.is_some()
                        || nearest(&points, bounds, duration, window.mouse_position()).is_some()
                    {
                        window.set_cursor_style(CursorStyle::PointingHand, &hitbox);
                    }
                    checkerboard(bounds, 10.0, window, palette);
                    if let Some(preview) = &preview {
                        paint_curve(window, bounds, preview, &view, palette);
                    }
                    for &key in points.iter() {
                        let center = screen_position(key, bounds, duration);
                        let radius = px(6.0);
                        let handle = Bounds::new(
                            center - point(radius, radius),
                            size(radius * 2.0, radius * 2.0),
                        );
                        window.paint_quad(fill(handle, palette.mid).corner_radii(radius));
                    }

                    let press_state = state.clone();
                    let publish_press = publish.clone();
                    let press_points = points.clone();
                    window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                        if !phase.capture()
                            || event.button != MouseButton::Left
                            || !hitbox.is_hovered(window)
                        {
                            return;
                        }
                        let nearest = nearest(&press_points, bounds, duration, event.position);
                        if event.click_count == 2 {
                            press_state.borrow_mut().drag = None;
                            let mut replacement = press_points.to_vec();
                            match nearest {
                                Some(index) if replacement.len() > 1 => {
                                    replacement.remove(index);
                                }
                                Some(_) => return,
                                None if bounds.contains(&event.position) => {
                                    insert(
                                        &mut replacement,
                                        keyframe_at(event.position, bounds, duration),
                                    );
                                }
                                None => return,
                            }
                            publish_press(Arc::from(replacement), cx);
                        } else if let Some(index) = nearest {
                            press_state.borrow_mut().drag = Some(Drag {
                                points: press_points.clone(),
                                index,
                                offset: event.position
                                    - screen_position(press_points[index], bounds, duration),
                            });
                        } else {
                            return;
                        }
                        window.refresh();
                        cx.stop_propagation();
                    });

                    let drag_state = state.clone();
                    let publish_drag = publish.clone();
                    let hover_points = points.clone();
                    window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                        if !phase.capture() {
                            return;
                        }
                        if event.pressed_button != Some(MouseButton::Left)
                            || !window.is_window_active()
                        {
                            let mut state = drag_state.borrow_mut();
                            let point = nearest(&hover_points, bounds, duration, event.position);
                            let stopped = state.drag.take().is_some();
                            if stopped || state.hovered != point {
                                state.hovered = point;
                                window.refresh();
                            }
                            return;
                        }
                        let mut state = drag_state.borrow_mut();
                        let Some(drag) = state.drag.as_mut() else {
                            return;
                        };
                        let next = keyframe_at(event.position - drag.offset, bounds, duration);
                        if drag.points[drag.index] != next {
                            let mut points = drag.points.to_vec();
                            points.remove(drag.index);
                            drag.index = insert(&mut points, next);
                            drag.points = Arc::from(points);
                            publish_drag(drag.points.clone(), cx);
                        }
                        window.refresh();
                        cx.stop_propagation();
                    });
                    let release_state = state.clone();
                    window.on_mouse_event(move |event: &MouseUpEvent, phase, window, _| {
                        if phase.capture()
                            && event.button == MouseButton::Left
                            && release_state.borrow_mut().drag.take().is_some()
                        {
                            window.refresh();
                        }
                    });
                },
            )
            .w_full()
            .h_full(),
        )
        .children(tip)
}

fn nearest(
    points: &[Keyframe],
    bounds: Bounds<Pixels>,
    duration: f64,
    cursor: Point<Pixels>,
) -> Option<usize> {
    points.iter().enumerate().rev().find_map(|(index, &key)| {
        let delta = cursor - screen_position(key, bounds, duration);
        (delta.x.abs() <= px(6.0) && delta.y.abs() <= px(6.0)).then_some(index)
    })
}

fn insert(points: &mut Vec<Keyframe>, point: Keyframe) -> usize {
    let index = points.partition_point(|previous| previous.position <= point.position);
    points.insert(index, point);
    index
}

fn screen_position(key: Keyframe, bounds: Bounds<Pixels>, duration: f64) -> Point<Pixels> {
    bounds.origin
        + point(
            bounds.size.width * (key.position / duration) as f32,
            bounds.size.height * (1.0 - key.value) as f32,
        )
}

fn keyframe_at(cursor: Point<Pixels>, bounds: Bounds<Pixels>, duration: f64) -> Keyframe {
    let from_origin = cursor - bounds.origin;
    Keyframe::new(
        f64::from((from_origin.x / bounds.size.width).clamp(0.0, 1.0)) * duration,
        1.0 - f64::from((from_origin.y / bounds.size.height).clamp(0.0, 1.0)),
    )
}

fn paint_curve(
    window: &mut Window,
    bounds: Bounds<Pixels>,
    preview: &Preview,
    view: &CurvePlot,
    palette: Palette,
) {
    let duration = view.parameters.duration;
    let interpolation = view.parameters.interpolation;
    let color = palette.tone(0x333333, 0xf1f1f1);
    let mut line = PathBuilder::stroke(px(1.5));
    if let Some((&first, rest)) = preview.line.split_first() {
        line.move_to(screen_position(first, bounds, duration));
        for &node in rest {
            line.line_to(screen_position(node, bounds, duration));
        }
    }
    let keys = &preview.keys;
    if let Ok(line) = line.build() {
        window.paint_path(line, color);
    }
    let Some(time) = view.played_time else {
        return;
    };
    let position = time.clamp(0.0, duration);
    let index = keys.advance_index(keys.index_before(position), position);
    if let Some(value) = usize::try_from(index)
        .ok()
        .and_then(|index| keys.interpolate(index, position, interpolation))
    {
        let marker = screen_position(
            Keyframe::new(position, value.clamp(0.0, 1.0)),
            bounds,
            duration,
        );
        paint_dot(marker, 3.5, 0x333333, window);
        paint_dot(marker, 2.5, colors::WHITE, window);
    }
}

fn sample_line(
    keys: &Keyframes,
    interpolation: Interpolation,
    positions: impl Iterator<Item = f64>,
) -> Vec<Keyframe> {
    let mut index = keys.index_before(0.0);
    positions
        .filter_map(|position| {
            index = keys.advance_index(index, position);
            let index = usize::try_from(index).ok()?;
            let value = keys
                .interpolate(index, position, interpolation)
                .or_else(|| keys.get(index).map(|key| key.value))?;
            Some(Keyframe::new(position, value.clamp(0.0, 1.0)))
        })
        .collect()
}
