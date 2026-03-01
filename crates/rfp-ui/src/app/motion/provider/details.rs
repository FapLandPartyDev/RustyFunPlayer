//! Compact settings bound to the generators owned by the playback thread.

use crate::app::widgets::field_label;
use std::{cell::Cell, rc::Rc};

use gpui::{
    App, Context, Entity, SharedString, Subscription, WeakEntity, Window, div, prelude::*, px,
};
use gpui_base::StepAction;
use gpui_component::{
    input::{InputEvent, InputState},
    slider::{SliderEvent, SliderState, SliderValue},
};
use rfp_adapters::playback::PlaybackAction;
use rfp_core::{
    axis::AxisId,
    playback::providers::{PatternKind, ProviderConfiguration, ProviderEdit, ProviderKind},
};

use super::{
    Player,
    curve_plot::{self, CurvePlot},
    custom_curve, expander, looping_script, preview,
};
use crate::{
    app::{
        motion::{
            MotionPopup, popup_state,
            selection::{Choice, Selection, selection_row_with},
            step_button,
        },
        theme::Palette,
        widgets::{
            number::{NumberStyle, field_row, number_field},
            range,
        },
    },
    i18n::tr,
};

pub(super) fn panel<T: 'static>(
    owner: &WeakEntity<Player>,
    axis: AxisId,
    kind: ProviderKind,
    configuration: ProviderConfiguration,
    window: &mut Window,
    cx: &mut Context<T>,
) -> gpui::Div {
    let key = SharedString::from(format!("motion-provider-details-{axis}-{kind:?}"));
    let editors = window.use_keyed_state(key, cx, |window, cx| {
        Editors::new(owner, axis, kind, configuration, window, cx)
    });
    let controls = editors.read(cx);
    let numeric = controls.numbers.clone();
    let range = controls.range.clone();
    let range_value = controls.range_value.clone();
    let actions = popup_state(
        SharedString::from(format!("motion-provider-detail-actions-{axis}")),
        owner,
        axis,
        window,
        cx,
    );
    let palette = Palette::get(cx);
    let mut panel = div()
        .flex()
        .flex_col()
        .pt(px(7.0))
        .border_t_1()
        .border_color(palette.mid.opacity(0.2));
    if kind == ProviderKind::Pattern {
        panel = panel.child(selection_row_with(
            axis,
            owner,
            Selection {
                id: "motion-waveform",
                label: tr().msg_motion_pattern_label().into(),
                value: pattern_name(configuration.waveform).into(),
                choices: PATTERNS
                    .iter()
                    .map(|&pattern| Choice {
                        name: pattern_name(pattern).into(),
                        action: ProviderEdit::Pattern(pattern),
                        checked: configuration.waveform == pattern,
                        disabled: false,
                    })
                    .collect(),
                clear: None,
            },
            dispatch,
            cx,
        ));
    }
    if kind == ProviderKind::LoopingScript {
        panel = panel.child(looping_script::panel(
            owner,
            axis,
            configuration.script_interpolation,
            window,
            cx,
        ));
    }
    if kind == ProviderKind::CustomCurve {
        panel = panel
            .child(custom_curve::interpolation(
                owner,
                axis,
                configuration.curve_shape.interpolation,
                cx,
            ))
            .child(number_row(
                actions.clone(),
                kind,
                Field::CurveDuration,
                &numeric[4],
                window,
                cx,
            ));
    }
    let drag_range = range.clone();
    let drag_value = range_value.clone();
    let drag_owner = owner.clone();
    let range_control = range::control(
        &range,
        range::Appearance {
            label: tr().msg_motion_provider_range().into(),
            height: None,
            disabled: false,
        },
        move |next, window, cx| {
            if drag_value.get() != next {
                drag_value.set(next);
                drag_range.update(cx, |slider, cx| {
                    slider.set_value((next[0], next[1]), window, cx)
                });
                dispatch_range(&drag_owner, axis, kind, next, cx);
            }
        },
        window,
        cx,
    );
    panel = panel.child(number_row(
        actions.clone(),
        kind,
        Field::Speed,
        &numeric[0],
        window,
        cx,
    ));
    if kind == ProviderKind::CustomCurve {
        panel = panel.child(custom_curve::toggles(
            owner,
            axis,
            configuration.curve_shape,
            cx,
        ));
    }
    let material = crate::app::ui::Interface::modern(cx);
    let [lower, upper] = range_value.get();
    panel = panel.child(
        div()
            .flex()
            .items_center()
            .gap(px(10.0))
            .h(px(if material { 48.0 } else { 30.0 }))
            .child(field_label(tr().msg_motion_range_label(), cx))
            // Material insets the slider so its handles stay in the card,
            // and states the values.
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .when(material, |slider| slider.px(px(10.0)))
                    .child(range_control),
            )
            .when(material, |row| {
                row.child(div().flex_shrink_0().w(px(72.0)).text_right().child(
                    tr().msg_motion_range_values(
                        tr().number(f64::from(lower), 0),
                        tr().number(f64::from(upper), 0),
                    ),
                ))
            }),
    );
    if kind == ProviderKind::CustomCurve
        && let Some(plot) = owner.upgrade().and_then(|player| {
            player
                .read(cx)
                .axes
                .iter()
                .find(|model| model.id == axis)
                .map(|model| CurvePlot {
                    points: model
                        .curve_points
                        .clone()
                        .unwrap_or_else(|| std::sync::Arc::from([])),
                    parameters: configuration.curve_shape,
                    played_time: Some(model.curve_time),
                })
        })
    {
        let owner = owner.clone();
        panel = panel.child(
            curve_plot::render(
                plot,
                format!("curve-plot-{axis}"),
                move |points, cx| {
                    let _ = owner.update(cx, |player, cx| {
                        player.playback_command(
                            PlaybackAction::SetMotionCurvePoints {
                                axis,
                                points,
                                shape: None,
                            },
                            cx,
                        );
                    });
                },
                window,
                cx,
            )
            .mt(px(20.0)),
        );
    }
    if kind == ProviderKind::Random {
        let (card, disclosure) = expander(
            "provider-advanced",
            tr().msg_motion_provider_advanced_settings(),
            window,
            cx,
        );
        panel = panel.child(card.children(disclosure.body(|| {
            let fields = [Field::Octaves, Field::Persistence, Field::Lacunarity]
                .into_iter()
                .zip(&numeric[1..])
                .map(|(field, input)| number_row(actions.clone(), kind, field, input, window, cx))
                .collect::<Vec<_>>();
            div()
                .px(px(2.0))
                .pt(px(5.0))
                .pb(px(4.0))
                .children(fields)
                .child(
                    div()
                        .mt(px(10.0))
                        .overflow_hidden()
                        .shadow_sm()
                        .child(preview::render(configuration.noise, window, cx)),
                )
        })));
    }
    panel
}

const PATTERNS: [PatternKind; 6] = [
    PatternKind::Triangle,
    PatternKind::Sine,
    PatternKind::DoubleBounce,
    PatternKind::SharpBounce,
    PatternKind::Saw,
    PatternKind::Square,
];

fn pattern_name(pattern: PatternKind) -> String {
    let text = tr();
    match pattern {
        PatternKind::Triangle => text.msg_motion_pattern_triangle(),
        PatternKind::Sine => text.msg_motion_pattern_sine(),
        PatternKind::DoubleBounce => text.msg_motion_pattern_double_bounce(),
        PatternKind::SharpBounce => text.msg_motion_pattern_sharp_bounce(),
        PatternKind::Saw => text.msg_motion_pattern_saw(),
        PatternKind::Square => text.msg_motion_pattern_square(),
        PatternKind::Unknown(_) => String::new(),
    }
}

pub(super) fn dispatch(owner: &WeakEntity<Player>, axis: AxisId, edit: ProviderEdit, cx: &mut App) {
    let _ = owner.update(cx, |player, cx| {
        player.playback_command(PlaybackAction::ConfigureMotionProvider { axis, edit }, cx);
    });
}

fn dispatch_range(
    owner: &WeakEntity<Player>,
    axis: AxisId,
    kind: ProviderKind,
    percentages: [f32; 2],
    cx: &mut App,
) {
    let bounds = percentages.map(|value| f64::from((value * 100.0).round()) / 10_000.0);
    dispatch(owner, axis, ProviderEdit::Range(kind, bounds), cx);
}

#[derive(Clone, Copy)]
enum Field {
    Speed,
    Octaves,
    Persistence,
    Lacunarity,
    CurveDuration,
}

impl Field {
    const ALL: [Self; 5] = [
        Self::Speed,
        Self::Octaves,
        Self::Persistence,
        Self::Lacunarity,
        Self::CurveDuration,
    ];

    fn label(self) -> String {
        let text = tr();
        match self {
            Self::Speed => text.msg_motion_field_provider_speed(),
            Self::Octaves => text.msg_motion_field_octaves(),
            Self::Persistence => text.msg_motion_field_persistence(),
            Self::Lacunarity => text.msg_motion_field_lacunarity(),
            Self::CurveDuration => text.msg_motion_field_curve_duration(),
        }
    }

    fn bounds(self) -> (f64, f64) {
        match self {
            Self::Speed => (1.0, f64::MAX),
            Self::Octaves => (1.0, 8.0),
            Self::Persistence => (0.01, f64::MAX),
            Self::Lacunarity => (0.1, 2.0),
            Self::CurveDuration => (1.0, 60.0),
        }
    }

    fn value(self, config: ProviderConfiguration, kind: ProviderKind) -> f64 {
        match self {
            Self::Speed => config.settings(kind).speed * 100.0,
            Self::Octaves => f64::from(config.noise.octaves),
            Self::Persistence => config.noise.persistence,
            Self::Lacunarity => config.noise.lacunarity,
            Self::CurveDuration => config.curve_shape.duration,
        }
    }

    fn current(
        self,
        kind: ProviderKind,
        owner: &WeakEntity<Player>,
        axis: AxisId,
        cx: &App,
    ) -> Option<f64> {
        let player = owner.upgrade()?;
        let axis = player.read(cx).axes.iter().find(|model| model.id == axis)?;
        Some(self.value(axis.provider_configuration, kind))
    }

    fn format(self, value: f64) -> String {
        match self {
            Self::Speed | Self::Octaves => format!("{value:.0}"),
            Self::Persistence | Self::Lacunarity => format!("{value:.2}"),
            Self::CurveDuration => value.to_string(),
        }
    }

    fn parse(self, text: &str) -> Option<f64> {
        let value = match self {
            Self::Octaves => f64::from(text.parse::<i32>().ok()?),
            _ => text.parse::<f64>().ok()?,
        };
        let (minimum, maximum) = self.bounds();
        (minimum..=maximum).contains(&value).then_some(value)
    }

    fn edit(self, kind: ProviderKind, value: f64) -> ProviderEdit {
        match self {
            Self::Speed => ProviderEdit::Speed(kind, value / 100.0),
            Self::Octaves => ProviderEdit::Octaves(value as i32),
            Self::Persistence => ProviderEdit::Persistence(value),
            Self::Lacunarity => ProviderEdit::Lacunarity(value),
            Self::CurveDuration => ProviderEdit::CurveDuration(value),
        }
    }

    fn suffix(self) -> &'static str {
        match self {
            Self::Speed => "%",
            Self::CurveDuration => "s",
            _ => "",
        }
    }
}

fn number_row(
    actions: WeakEntity<MotionPopup>,
    kind: ProviderKind,
    field: Field,
    input: &Entity<InputState>,
    window: &mut Window,
    cx: &mut App,
) -> gpui::Div {
    let editor = input.clone();
    let palette = Palette::get(cx);
    let step = move |popup: &MotionPopup,
                     action: StepAction,
                     factor: f64,
                     window: &mut Window,
                     cx: &mut App| {
        let owner = &popup.owner;
        let axis = popup.axis;
        let (minimum, maximum) = field.bounds();
        let current = field
            .parse(&editor.read(cx).value())
            .or_else(|| field.current(kind, owner, axis, cx))
            .unwrap_or(minimum);
        let step = match field {
            Field::Speed | Field::Octaves | Field::CurveDuration => 1.0,
            _ => 0.01,
        };
        let delta = if action == StepAction::Increment {
            step
        } else {
            -step
        };
        let next = (current + delta * factor).clamp(minimum, maximum);
        editor.update(cx, |editor, cx| {
            editor.set_value(field.format(next), window, cx);
        });
        dispatch(owner, axis, field.edit(kind, next), cx);
    };
    let increment = step_button(
        actions.clone(),
        input,
        StepAction::Increment,
        step.clone(),
        window,
        cx,
    );
    let decrement = step_button(
        actions.clone(),
        input,
        StepAction::Decrement,
        step.clone(),
        window,
        cx,
    );
    let material = crate::app::ui::Interface::modern(cx);
    let (first, second) = if material {
        (decrement, increment)
    } else {
        (increment, decrement)
    };
    let focus = gpui::Focusable::focus_handle(input.read(cx), cx);
    let focused = focus.is_focused(window);
    let scheme = crate::app::ui::style::Style::get(cx).scheme;
    let suffix = field.suffix();
    let trailing = (!suffix.is_empty())
        .then(|| {
            let suffix = if material {
                format!(" {}", suffix.trim_start())
            } else {
                suffix.to_owned()
            };
            suffix.into_any_element()
        })
        .into_iter()
        .chain([first.into_any_element(), second.into_any_element()]);
    let number = number_field(
        input,
        field.label(),
        NumberStyle {
            height: 22.0,
            text_size: 13.0,
            underline: None,
            tight: false,
            flex: true,
        },
        trailing,
    )
    .on_step(move |action, window, cx| {
        let _ = actions.update(cx, |popup, cx| step(popup, action, 1.0, window, cx));
    });
    field_row(field_label(field.label(), cx), 10.0)
        .h(px(if material { 48.0 } else { 28.0 }))
        .when(material, |row| row.justify_between())
        .child(
            div()
                .relative()
                .flex_1()
                .min_w_0()
                .children(crate::app::widgets::reveal_when(&focus, cx))
                .map(|field| {
                    if material {
                        // A focused outlined field takes a 2 px primary
                        // outline; the padding gives way to it.
                        field
                            .flex_none()
                            .w(px(168.0))
                            .h(px(40.0))
                            .flex()
                            .items_center()
                            .rounded(px(4.0))
                            .when(focused, |field| {
                                field
                                    .px(px(11.0))
                                    .border_2()
                                    .border_color(scheme.primary.hsla())
                            })
                            .when(!focused, |field| {
                                field
                                    .px(px(12.0))
                                    .border_1()
                                    .border_color(scheme.outline.hsla())
                            })
                    } else {
                        field.border_b_1().border_color(palette.mid.opacity(0.6))
                    }
                })
                .child(number),
        )
}

struct Editors {
    numbers: [Entity<InputState>; Field::ALL.len()],
    range: Entity<SliderState>,
    range_value: Rc<Cell<[f32; 2]>>,
    _subscriptions: Vec<Subscription>,
}

impl Editors {
    fn new(
        owner: &WeakEntity<Player>,
        axis: AxisId,
        kind: ProviderKind,
        config: ProviderConfiguration,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut subscriptions = Vec::with_capacity(Field::ALL.len() + 1);
        let numbers = Field::ALL.map(|field| {
            let initial = field.value(config, kind);
            let mut displayed = field.format(initial);
            let editor = cx.new(|cx| InputState::new(window, cx).default_value(displayed.clone()));
            let owner = owner.clone();
            subscriptions.push(cx.subscribe_in(
                &editor,
                window,
                move |_, input, event, window, cx| {
                    if !matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                        return;
                    }
                    let text = input.read(cx).value();
                    if text.as_str() == displayed {
                        return;
                    }
                    let fallback = field.current(kind, &owner, axis, cx).unwrap_or(initial);
                    let next = field.parse(&text);
                    displayed = field.format(next.unwrap_or(fallback));
                    input.update(cx, |input, cx| {
                        input.set_value(displayed.clone(), window, cx);
                    });
                    if let Some(next) = next {
                        dispatch(&owner, axis, field.edit(kind, next), cx);
                    }
                },
            ));
            editor
        });
        let settings = config.settings(kind);
        let initial = [
            settings.minimum as f32 * 100.0,
            settings.maximum as f32 * 100.0,
        ];
        let range = cx.new(|_| {
            SliderState::new()
                .min(0.0)
                .max(100.0)
                .step(0.01)
                .default_value((initial[0], initial[1]))
        });
        let owner = owner.clone();
        let range_value = Rc::new(Cell::new(initial));
        let current = range_value.clone();
        subscriptions.push(
            cx.subscribe_in(&range, window, move |_, slider, event, window, cx| {
                if let SliderEvent::Change(SliderValue::Range(lower, upper)) = event {
                    let previous = current.get();
                    let changed = [*lower, *upper];
                    let accepted = if upper - lower >= 1.0 {
                        changed
                    } else if (lower - previous[0]).abs() >= (upper - previous[1]).abs() {
                        [(upper - 1.0).max(0.0), (*upper).max(1.0)]
                    } else {
                        [(*lower).min(99.0), (lower + 1.0).min(100.0)]
                    };
                    if accepted != changed {
                        slider.update(cx, |slider, cx| {
                            slider.set_value((accepted[0], accepted[1]), window, cx)
                        });
                    }
                    if accepted != previous {
                        current.set(accepted);
                        dispatch_range(&owner, axis, kind, accepted, cx);
                    }
                    window.refresh();
                }
            }),
        );
        Self {
            numbers,
            range,
            range_value,
            _subscriptions: subscriptions,
        }
    }
}
