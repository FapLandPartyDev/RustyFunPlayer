//! Range thumbs keep GPUI keyboard support. The selected interval can also be dragged.

use std::{cell::Cell, rc::Rc};

use gpui::{
    App, Context, CursorStyle, Div, Entity, FontWeight, HitboxBehavior, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, SharedString, Subscription, Window,
    canvas, div, prelude::*, px, relative,
};
use gpui_component::{
    Disableable,
    button::{Button, ButtonVariants},
    slider::{Slider, SliderEvent, SliderState, SliderValue},
};
use rfp_core::axis::AxisId;

use crate::{
    app::{
        Player,
        settings::{OUTPUT_MINIMUM_SPAN, OutputAxis},
        theme::{Palette, foreground},
    },
    i18n::tr,
};

#[derive(Clone, Copy)]
enum Target {
    Lower,
    Upper,
    Interval,
}

#[derive(Clone, Copy)]
struct Gesture {
    target: Target,
    origin: Pixels,
    value: [f32; 2],
}

pub(in crate::app) struct Appearance {
    pub label: SharedString,
    pub height: Option<Pixels>,
    pub disabled: bool,
}

pub(in crate::app) fn grid(columns: u16, column_gap: Pixels) -> Div {
    div()
        .grid()
        .grid_cols(columns)
        .gap_x(column_gap)
        .when(columns < 3, |grid| grid.gap_y(px(8.0)))
}

/// The "Output Range" heading and, per axis, an enable button and range
/// slider. Every output kind shares it.
#[allow(clippy::too_many_arguments)]
pub(in crate::app) fn axis_grid(
    label: &str,
    columns: u16,
    ranges: &[(AxisId, Entity<SliderState>)],
    is_enabled: impl Fn(AxisId) -> bool,
    locked: bool,
    toggle: impl Fn(&mut Player, AxisId, &mut Context<Player>) + 'static,
    window: &mut Window,
    cx: &mut Context<Player>,
) -> [Div; 2] {
    let palette = Palette::get(cx);
    let toggle = Rc::new(toggle);
    let rows: Vec<_> = ranges
        .iter()
        .map(|(axis, slider)| {
            let axis = *axis;
            let enabled = is_enabled(axis);
            let moved_slider = slider.clone();
            let range_control = control(
                slider,
                Appearance {
                    label: tr()
                        .msg_widget_output_range_accessible(label, axis.to_string())
                        .into(),
                    height: Some(px(15.0)),
                    disabled: !enabled,
                },
                // Dragging the interval bypasses the slider. Report it as a
                // slider change so the output's own subscription applies it.
                move |[lower, upper], window, cx| {
                    moved_slider.update(cx, |slider, cx| {
                        slider.set_value((lower, upper), window, cx);
                        cx.emit(SliderEvent::Change(SliderValue::Range(lower, upper)));
                    });
                },
                window,
                cx,
            );
            let toggle = toggle.clone();
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(
                    Button::new(SharedString::from(format!("{label}-axis-{axis}")))
                        .text()
                        .w(px(20.0))
                        .flex_shrink_0()
                        .h(px(14.0))
                        .p_0()
                        .text_size(px(10.0))
                        .font_weight(FontWeight::BOLD)
                        .bg(if enabled {
                            palette.mid
                        } else {
                            palette.tone(0xe4e4e4, 0x646464).into()
                        })
                        .text_color(if enabled {
                            foreground(palette.mid)
                        } else {
                            palette.tone(0x343434, 0xf1f1f1).into()
                        })
                        .label(axis.to_string())
                        .accessibility_label(
                            tr().msg_widget_output_range_enable(label, axis.to_string()),
                        )
                        .toggled(enabled)
                        .disabled(locked)
                        .on_click(cx.listener(move |player, _, _, cx| toggle(player, axis, cx))),
                )
                .child(range_control.when(columns == 3, |range| range.max_w(px(140.0))))
        })
        .collect();
    [
        div()
            .font_features(super::all_small_caps())
            .font_weight(FontWeight::BOLD)
            .child(tr().msg_widget_output_range()),
        grid(columns, px(18.0)).children(rows),
    ]
}

pub(in crate::app) type Sliders = Vec<(AxisId, Entity<SliderState>)>;

/// One range slider per device axis, in device order. `change` applies a
/// moved range and returns the endpoints the output accepted.
pub(in crate::app) fn sliders(
    axes: &[AxisId],
    limits: impl Fn(AxisId) -> OutputAxis,
    change: impl Fn(&mut Player, AxisId, (f32, f32), &mut Context<Player>) -> Option<(f32, f32)>
    + Clone
    + 'static,
    window: &mut Window,
    cx: &mut Context<Player>,
) -> (Sliders, Vec<Subscription>) {
    axes.iter()
        .map(|&axis| {
            let slider = cx.new(|_| slider_state(limits(axis)));
            let change = change.clone();
            let subscription = cx.subscribe_in(
                &slider,
                window,
                move |player, slider, event: &SliderEvent, window, cx| {
                    if let SliderEvent::Change(SliderValue::Range(lower, upper)) = *event
                        && let Some(accepted) = change(player, axis, (lower, upper), cx)
                    {
                        restore_slider(slider, (lower, upper), accepted, window, cx);
                    }
                },
            );
            ((axis, slider), subscription)
        })
        .unzip()
}

/// Whether `sliders` already follow the device's axes.
pub(in crate::app) fn follows(sliders: &[(AxisId, Entity<SliderState>)], axes: &[AxisId]) -> bool {
    sliders.iter().map(|(axis, _)| axis).eq(axes)
}

pub(in crate::app) fn slider_state(range: OutputAxis) -> SliderState {
    SliderState::new()
        .min(0.0)
        .max(100.0)
        .step(0.01)
        .default_value(range_values(range))
}

pub(in crate::app) fn restore_slider(
    slider: &Entity<SliderState>,
    requested: (f32, f32),
    accepted: (f32, f32),
    window: &mut Window,
    cx: &mut App,
) {
    if requested != accepted {
        slider.update(cx, |slider, cx| slider.set_value(accepted, window, cx));
    }
}

pub(in crate::app) fn range_values(range: OutputAxis) -> (f32, f32) {
    (
        (range.minimum * 100.0) as f32,
        (range.maximum * 100.0) as f32,
    )
}

pub(in crate::app) fn move_range(mut range: OutputAxis, lower: f32, upper: f32) -> OutputAxis {
    let previous = range_values(range);
    let changed_lower = lower != previous.0;
    let changed_upper = upper != previous.1;
    // Slider steps are one hundredth of a percent. Keep the untouched endpoint
    // exact even when its saved value has finer precision than the UI slider.
    let to_value = |percent| (f64::from(percent) * 100.0).round() / 10000.0;
    if changed_lower {
        range.minimum = to_value(lower);
    }
    if changed_upper {
        range.maximum = to_value(upper);
    }
    if range.maximum - range.minimum < OUTPUT_MINIMUM_SPAN - f64::EPSILON {
        if changed_lower && !changed_upper {
            range.minimum = (range.maximum - OUTPUT_MINIMUM_SPAN).max(0.0);
        } else {
            range.minimum = range.minimum.min(1.0 - OUTPUT_MINIMUM_SPAN);
            range.maximum = (range.minimum + OUTPUT_MINIMUM_SPAN).min(1.0);
        }
    }
    range
}

fn endpoints(slider: &Entity<SliderState>, cx: &App) -> [f32; 2] {
    let value = slider.read(cx).value();
    [value.start(), value.end()]
}

pub(in crate::app) fn control(
    slider: &Entity<SliderState>,
    appearance: Appearance,
    on_change: impl Fn([f32; 2], &mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> gpui::Div {
    let gesture = window
        .use_keyed_state(("range-gesture", slider.entity_id()), cx, |_, _| {
            Rc::new(Cell::new(None::<Gesture>))
        })
        .read(cx)
        .clone();
    let palette = Palette::get(cx);
    let on_change = Rc::new(on_change);
    let [lower, upper] = endpoints(slider, cx);
    let text = tr();
    let feedback = gesture.get().map(|gesture| match gesture.target {
        Target::Lower => (lower, text.percent(f64::from(lower), 2)),
        Target::Upper => (upper, text.percent(f64::from(upper), 2)),
        Target::Interval => (
            (lower + upper) * 0.5,
            text.msg_widget_range_interval(
                text.percent(f64::from(lower), 2),
                text.percent(f64::from(upper), 2),
            ),
        ),
    });
    let track = slider.clone();
    let pointer = (!appearance.disabled).then(|| {
        canvas(
            |mut bounds, window, _| {
                // The ends of the track are the centers of the outermost thumbs.
                // Their overhang must still light the endpoint feedback.
                bounds.origin.x -= px(8.0);
                bounds.size.width += px(16.0);
                window.insert_hitbox(bounds, HitboxBehavior::Normal)
            },
            move |bounds, hitbox, window, _| {
                let gesture = gesture.clone();
                if gesture
                    .get()
                    .is_some_and(|event| matches!(event.target, Target::Interval))
                {
                    window.set_cursor_style(CursorStyle::ClosedHand, &hitbox);
                }
                let down_state = gesture.clone();
                let down_track = track.clone();
                window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                    if !phase.capture()
                        || event.button != MouseButton::Left
                        || !hitbox.is_hovered(window)
                        || bounds.size.width <= px(0.0)
                    {
                        return;
                    }
                    let [lower, upper] = endpoints(&down_track, cx);
                    let pointer = event.position.x - bounds.origin.x;
                    let left = bounds.size.width * (lower / 100.0);
                    let right = bounds.size.width * (upper / 100.0);
                    let target = if pointer > left + px(8.0) && pointer < right - px(8.0) {
                        Target::Interval
                    } else if (pointer - left).abs() <= (pointer - right).abs() {
                        Target::Lower
                    } else {
                        Target::Upper
                    };
                    down_state.set(Some(Gesture {
                        target,
                        origin: event.position.x,
                        value: [lower, upper],
                    }));
                    window.refresh();
                    if matches!(target, Target::Interval) {
                        cx.stop_propagation();
                    }
                });

                let moving = gesture.clone();
                let change = on_change.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                    if phase.capture()
                        && let Some(Gesture {
                            target: Target::Interval,
                            origin,
                            value,
                        }) = moving.get()
                    {
                        let delta = ((event.position.x - origin) / bounds.size.width) * 100.0;
                        let delta =
                            ((delta * 100.0).round() / 100.0).clamp(-value[0], 100.0 - value[1]);
                        change(value.map(|endpoint| endpoint + delta), window, cx);
                        window.refresh();
                        cx.stop_propagation();
                    }
                });

                window.on_mouse_event(move |event: &MouseUpEvent, phase, window, _| {
                    if phase.capture()
                        && event.button == MouseButton::Left
                        && gesture.take().is_some()
                    {
                        window.refresh();
                    }
                });
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    });
    div()
        .relative()
        .flex_1()
        .min_w_0()
        .child(
            Slider::new(slider)
                .accessibility_label(appearance.label)
                .disabled(appearance.disabled)
                .when_some(appearance.height, |slider, height| slider.h(height))
                .bg(palette.mid)
                .text_color(palette.mid),
        )
        .children(pointer)
        .when_some(feedback, |range, (percent, label)| {
            range.child(
                div()
                    .absolute()
                    .bottom(px(24.0))
                    .left(relative((percent / 100.0).clamp(0.12, 0.78)))
                    .ml(px(-18.0))
                    .px(px(5.0))
                    .py(px(1.0))
                    .rounded(px(3.0))
                    .bg(palette.panel())
                    .shadow_sm()
                    .text_size(px(11.0))
                    .child(label),
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn range_retains_exact_unmoved_endpoint_and_minimum_span() {
        let initial = OutputAxis {
            minimum: 0.222_222_22,
            maximum: 0.768_123_45,
            enabled: true,
        };
        let (lower, upper) = range_values(initial);
        let moved_lower = move_range(initial, upper, upper);
        assert_eq!(moved_lower.maximum.to_bits(), initial.maximum.to_bits());
        assert!(moved_lower.maximum - moved_lower.minimum >= OUTPUT_MINIMUM_SPAN - f64::EPSILON);
        let moved_upper = move_range(initial, lower, lower);
        assert_eq!(moved_upper.minimum.to_bits(), initial.minimum.to_bits());
        assert!(moved_upper.maximum - moved_upper.minimum >= OUTPUT_MINIMUM_SPAN - f64::EPSILON);
    }
}
