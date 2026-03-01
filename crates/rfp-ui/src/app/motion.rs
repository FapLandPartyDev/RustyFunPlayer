//! Original per-axis speed and auto-home popup groups. Numeric editors share
//! GPUI's spin-button keyboard handling, with the original right-hand controls.

use gpui::{
    App, Bounds, Context, Entity, IntoElement, MouseButton, Pixels, Point, Subscription,
    WeakEntity, Window, div, fill, point, prelude::*, px, relative, rgb, size,
};
use gpui_base::{Slider, SliderIndicator, SliderThumb, SliderTrack, StepAction};
use gpui_component::{
    Icon,
    button::Button,
    input::{InputEvent, InputState},
    popover::Popover,
    slider::{SliderEvent, SliderState},
};
use rfp_adapters::playback::PlaybackAction;
use rfp_core::{
    axis::AxisId,
    playback::{AxisControl, AxisSettings},
};

use super::{
    NARROW_PANE_WIDTH, Player,
    widgets::{popup_toolbar_button, toggle_switch},
};
use crate::i18n::tr;

mod bypass;
mod interpolation;
mod link;
mod popup;
mod provider;
mod selection;
mod smart_limit;
pub(super) use interpolation::mode_name as interpolation_name;
pub(super) use popup::step_mark;
use popup::{MotionPopup, numeric_input, numeric_row, popup, popup_state, step_button};
pub(super) use provider::{CurvePlot, display_name as provider_name, render_curve};
pub(super) use smart_limit::configuration_graph as shortcut_limit_graph;

fn paint_dot(center: Point<Pixels>, radius: f32, color: u32, window: &mut Window) {
    let radius = px(radius);
    let bounds = Bounds::new(
        center - point(radius, radius),
        size(radius * 2.0, radius * 2.0),
    );
    window.paint_quad(fill(bounds, rgb(color)).corner_radii(radius));
}

fn motion_slider(
    state: &Entity<SliderState>,
    label: gpui::SharedString,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement + use<> {
    let percentage = state.read(cx).percentage().end;
    let focus = window
        .use_keyed_state(("axis-slider-focus", state.entity_id()), cx, |_, cx| {
            cx.focus_handle()
        })
        .read(cx)
        .clone();
    let material = super::ui::Interface::modern(cx);
    let (primary, rail): (gpui::Hsla, gpui::Hsla) = if material {
        let scheme = super::ui::style::Style::get(cx).scheme;
        (
            scheme.primary.hsla(),
            scheme.surface_container_highest.hsla(),
        )
    } else {
        (super::theme::Palette::get(cx).mid, rgb(0xc4cdd2).into())
    };
    // Keyboard focus rings the thumb: a light inner edge, then primary.
    let ring = (material && focus.is_focused(window) && window.last_input_was_keyboard())
        .then(|| super::ui::style::Style::get(cx).scheme.on_primary.hsla());
    let reveal = super::widgets::reveal_when(&focus, cx);
    Slider::new(state)
        .accessibility_label(label)
        .track_focus(&focus.tab_stop(true))
        .children(reveal)
        .flex_1()
        .child(
            SliderTrack::new(state)
                .flex()
                .items_center()
                .w_full()
                .h(px(24.0))
                .child(
                    div()
                        .relative()
                        .w_full()
                        .h(px(5.0))
                        .rounded_full()
                        .bg(rail)
                        .child(
                            // Reserve half the thumb at each end, so the same
                            // inner bounds drive pointer mapping and painting.
                            SliderIndicator::new(state)
                                .absolute()
                                .left(px(10.0))
                                .right(px(10.0))
                                .h_full()
                                .child(
                                    div()
                                        .absolute()
                                        .left(px(-10.0))
                                        .right(relative(1.0 - percentage))
                                        .h_full()
                                        .rounded_full()
                                        .bg(primary),
                                )
                                .child(
                                    SliderThumb::new(state)
                                        .absolute()
                                        .top(px(-7.5))
                                        .left(relative(percentage))
                                        .ml(px(-10.0))
                                        .size(px(20.0))
                                        .rounded_full()
                                        .bg(primary)
                                        .shadow_sm()
                                        .when_some(ring, |thumb, inner| {
                                            thumb.border_2().border_color(inner).shadow(vec![
                                                gpui::BoxShadow {
                                                    color: primary,
                                                    offset: gpui::point(px(0.0), px(0.0)),
                                                    blur_radius: px(0.0),
                                                    spread_radius: px(2.0),
                                                    inset: false,
                                                },
                                            ])
                                        }),
                                ),
                        ),
                ),
        )
}

#[derive(Clone, Copy, Debug)]
#[repr(usize)]
pub(super) enum NumericKind {
    Speed,
    HomeDelay,
    HomeDuration,
    HomeTarget,
    SmartLimitTarget,
    Offset,
    ProviderMinimumGap,
}

impl NumericKind {
    const ALL: [Self; 7] = [
        Self::Speed,
        Self::HomeDelay,
        Self::HomeDuration,
        Self::HomeTarget,
        Self::SmartLimitTarget,
        Self::Offset,
        Self::ProviderMinimumGap,
    ];

    fn is_percent(self) -> bool {
        matches!(self, Self::HomeTarget | Self::SmartLimitTarget)
    }

    fn label(self) -> String {
        let text = tr();
        match self {
            Self::Speed => text.msg_motion_field_speed_limit(),
            Self::HomeDelay => text.msg_motion_field_home_delay(),
            Self::HomeDuration => text.msg_motion_field_home_duration(),
            Self::HomeTarget | Self::SmartLimitTarget => text.msg_motion_field_target(),
            Self::Offset => text.msg_motion_field_offset(),
            Self::ProviderMinimumGap => text.msg_motion_field_minimum_gap(),
        }
    }
    fn value(self, settings: &AxisSettings) -> f64 {
        match self {
            Self::Speed => settings.speed_limit_units_per_second,
            Self::HomeDelay => settings.auto_home_delay,
            Self::HomeDuration => settings.auto_home_duration,
            Self::HomeTarget => settings.auto_home_target,
            Self::SmartLimitTarget => settings.smart_limit_target,
            Self::Offset => settings.offset,
            Self::ProviderMinimumGap => settings.motion_provider_minimum_gap_duration,
        }
    }
    fn step(self) -> f64 {
        match self {
            Self::Speed | Self::Offset => 0.1,
            Self::HomeDelay | Self::HomeDuration => 0.5,
            Self::HomeTarget | Self::SmartLimitTarget => 0.01,
            Self::ProviderMinimumGap => 1.0,
        }
    }
    fn bounded(self, value: f64) -> f64 {
        match self {
            Self::HomeTarget | Self::SmartLimitTarget => value.clamp(0.0, 1.0),
            Self::Offset => value,
            _ => value.max(0.0),
        }
    }
    fn parse(self, display: &str) -> Option<f64> {
        let value: f64 = display.parse().ok()?;
        let value = if self.is_percent() {
            value / 100.0
        } else {
            value
        };
        (value.is_finite() && self.bounded(value) == value).then_some(value)
    }
    fn format(self, value: f64) -> String {
        match self {
            Self::HomeTarget | Self::SmartLimitTarget => format!("{:.0}", value * 100.0),
            Self::ProviderMinimumGap => format!("{value:.0}"),
            Self::Speed if value == f64::INFINITY => "Infinity".into(),
            _ => format!("{value:.2}"),
        }
    }
    fn suffix(self) -> String {
        match self {
            Self::Speed => format!(" {}", tr().msg_motion_unit_units_per_second()),
            Self::HomeTarget | Self::SmartLimitTarget => "%".into(),
            _ => "s".into(),
        }
    }
    fn control(self, value: f64) -> AxisControl {
        match self {
            Self::Speed => AxisControl::SpeedLimitUnitsPerSecond(value),
            Self::HomeDelay => AxisControl::AutoHomeDelay(value),
            Self::HomeDuration => AxisControl::AutoHomeDuration(value),
            Self::HomeTarget => AxisControl::AutoHomeTarget(value),
            Self::SmartLimitTarget => AxisControl::SmartLimitTarget(value),
            Self::Offset => AxisControl::OffsetChanged(value),
            Self::ProviderMinimumGap => AxisControl::MotionProviderMinimumGap(value),
        }
    }
}

#[derive(Debug)]
struct NumericEditor {
    input: Entity<InputState>,
    submitted: f64,
    dirty: bool,
}

#[derive(Debug)]
pub(super) struct MotionEditor {
    fields: [NumericEditor; NumericKind::ALL.len()],
    scale: Entity<SliderState>,
    blend: Entity<SliderState>,
}

impl MotionEditor {
    pub(super) fn sync_inputs(
        &mut self,
        before: &AxisSettings,
        after: &AxisSettings,
        window: &mut Window,
        cx: &mut Context<Player>,
    ) {
        if before.script_scale != after.script_scale {
            self.scale.update(cx, |slider, cx| {
                slider.set_value((after.script_scale * 100.0) as f32, window, cx)
            });
        }
        if before.motion_provider_blend != after.motion_provider_blend {
            self.blend.update(cx, |slider, cx| {
                slider.set_value((after.motion_provider_blend * 100.0) as f32, window, cx)
            });
        }
        for kind in [NumericKind::Offset, NumericKind::ProviderMinimumGap] {
            let field = &mut self.fields[kind as usize];
            let value = kind.value(after);
            if kind.value(before) != value && !field.dirty && field.submitted != value {
                field.submitted = value;
                field.input.update(cx, |input, cx| {
                    input.set_value(kind.format(value), window, cx);
                });
            }
        }
    }
    pub(super) fn new(
        settings: &AxisSettings,
        window: &mut Window,
        cx: &mut Context<Player>,
    ) -> Self {
        Self {
            fields: std::array::from_fn(|index| {
                let kind = NumericKind::ALL[index];
                let value = kind.value(settings);
                let input = cx.new(|cx| {
                    let input = InputState::new(window, cx).default_value(kind.format(value));
                    match kind {
                        NumericKind::Offset => input,
                        kind if kind.is_percent() => input.min(0.0).max(100.0),
                        _ => input.min(0.0),
                    }
                });
                NumericEditor {
                    input,
                    submitted: value,
                    dirty: false,
                }
            }),
            scale: cx.new(|_| {
                SliderState::new()
                    .min(1.0)
                    .max(400.0)
                    .step(1.0)
                    .default_value((settings.script_scale * 100.0).clamp(1.0, 400.0) as f32)
            }),
            blend: cx.new(|_| {
                SliderState::new()
                    .min(0.0)
                    .max(100.0)
                    .step(1.0)
                    .default_value((settings.motion_provider_blend * 100.0) as f32)
            }),
        }
    }

    pub(super) fn subscribe(
        &self,
        axis: AxisId,
        window: &mut Window,
        cx: &mut Context<Player>,
    ) -> Vec<Subscription> {
        let mut subscriptions = self
            .fields
            .iter()
            .enumerate()
            .map(|(index, field)| {
                let kind = NumericKind::ALL[index];
                cx.subscribe_in(&field.input, window, move |this, _, event, window, cx| {
                    if matches!(event, InputEvent::Change)
                        && let Some(model) = this.axes.iter_mut().find(|item| item.id == axis)
                    {
                        model.motion.fields[kind as usize].dirty = true;
                    }
                    if matches!(
                        event,
                        InputEvent::Change | InputEvent::Blur | InputEvent::PressEnter { .. }
                    ) {
                        this.commit_motion_input(
                            axis,
                            kind,
                            !matches!(event, InputEvent::Change),
                            cx,
                        );
                        if !matches!(event, InputEvent::Change)
                            && let Some(model) = this.axes.iter_mut().find(|item| item.id == axis)
                        {
                            let editor = &mut model.motion.fields[kind as usize];
                            if !editor.dirty {
                                editor.input.update(cx, |input, cx| {
                                    input.set_value(kind.format(editor.submitted), window, cx)
                                });
                            }
                        }
                    }
                    if matches!(event, InputEvent::Focus | InputEvent::Blur) {
                        cx.notify();
                    }
                })
            })
            .collect::<Vec<_>>();
        subscriptions.push(cx.subscribe_in(
            &self.scale,
            window,
            move |this, _, event: &SliderEvent, _, cx| {
                if let SliderEvent::Change(value) = event {
                    this.change_scale(axis, value.end(), cx);
                }
            },
        ));
        subscriptions.push(cx.subscribe_in(
            &self.blend,
            window,
            move |this, _, event: &SliderEvent, _, cx| {
                if let SliderEvent::Change(value) = event {
                    this.playback_command(
                        PlaybackAction::AxisControl {
                            axis,
                            control: AxisControl::MotionProviderBlend(
                                f64::from(value.end().round()) / 100.0,
                            ),
                        },
                        cx,
                    );
                }
            },
        ));
        subscriptions
    }
}

impl Player {
    fn change_scale(&mut self, axis: AxisId, percent: f32, cx: &mut Context<Self>) {
        // The slider's steps are whole percentage points. Convert to double
        // only after snapping so binary32 does not change the engine's value.
        self.playback_command(
            PlaybackAction::AxisControl {
                axis,
                control: AxisControl::ScaleChanged(f64::from(percent.round()) / 100.0),
            },
            cx,
        );
        cx.notify();
    }

    pub(super) fn axis_adjustments(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let axis = &self.axes[self.selected];
        let id = axis.id;
        let owner = cx.entity().downgrade();
        let model = window.use_keyed_state(("axis-offset-actions", self.selected), cx, |_, _| {
            MotionPopup {
                owner,
                popover: None,
                axis: id,
                repeat: None,
            }
        });
        let material = super::ui::Interface::modern(cx);
        let offset_input = &axis.motion.fields[NumericKind::Offset as usize].input;
        // The mixer's row names the field; the classic form labels it itself.
        let offset = if material {
            numeric_input(
                model.downgrade(),
                NumericKind::Offset,
                offset_input,
                window,
                cx,
            )
            .into_any_element()
        } else {
            numeric_row(
                model.downgrade(),
                NumericKind::Offset,
                offset_input,
                window,
                cx,
            )
            .into_any_element()
        };
        let scale = axis.motion.scale.clone();
        let reset_scale = scale.clone();
        let percent = scale.read(cx).value().end();
        let narrow = self.pane_width(window) < NARROW_PANE_WIDTH;
        if material {
            let scheme = super::ui::style::Style::get(cx).scheme;
            let text = tr();
            let row = |label: String| {
                div()
                    .flex()
                    .items_center()
                    .gap(px(16.0))
                    .min_h(px(48.0))
                    .px(px(8.0))
                    .child(
                        div()
                            .w(px(64.0))
                            .flex_shrink_0()
                            .text_size(px(16.0))
                            .text_color(scheme.on_surface.hsla())
                            .child(label),
                    )
            };
            let reset = reset_scale.clone();
            // Script files to pick among exist only once a library search
            // found some for this axis.
            let candidates = self.has_script_candidates(id);
            return div()
                .flex()
                .flex_col()
                .text_size(px(14.0))
                .text_color(scheme.on_surface.hsla())
                .when(candidates, |card| {
                    card.child(
                        row(text.msg_motion_script_file()).child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(self.script_file_selector(cx)),
                        ),
                    )
                })
                .child(row(text.msg_motion_script_offset()).child(div().w(px(168.0)).child(offset)))
                .child(
                    row(text.msg_motion_script_scale())
                        .child(
                            div()
                                .id("axis-script-scale")
                                .flex()
                                .flex_1()
                                .min_w_0()
                                .tooltip(|window, cx| {
                                    gpui_component::tooltip::Tooltip::new(
                                        tr().msg_motion_script_scale_reset(tr().percent(100.0, 0)),
                                    )
                                    .build(window, cx)
                                })
                                .capture_any_mouse_down(cx.listener(
                                    move |this, event: &gpui::MouseDownEvent, window, cx| {
                                        if event.button == MouseButton::Left
                                            && event.click_count == 2
                                        {
                                            if reset.read(cx).value().end() != 100.0 {
                                                reset.update(cx, |state, cx| {
                                                    state.set_value(100.0, window, cx)
                                                });
                                                this.change_scale(id, 100.0, cx);
                                            }
                                            cx.stop_propagation();
                                        }
                                    },
                                ))
                                .child(motion_slider(
                                    &scale,
                                    tr().msg_motion_script_scale_accessible().into(),
                                    window,
                                    cx,
                                )),
                        )
                        .child(
                            div()
                                .w(px(48.0))
                                .text_right()
                                .text_color(scheme.on_surface_variant.hsla())
                                .child(text.percent(f64::from(percent), 0)),
                        ),
                )
                .into_any_element();
        }
        div()
            .h(px(if narrow { 128.0 } else { 94.0 }))
            .px(px(20.0))
            .pt(px(14.0))
            .flex()
            .flex_col()
            .gap(px(6.0))
            .border_t_1()
            .border_color(super::theme::Palette::get(cx).mid)
            .text_size(px(13.0))
            .text_color(super::theme::Palette::get(cx).tone(0x383838, 0xf1f1f1))
            .child(
                div()
                    .flex()
                    .items_center()
                    .h(px(28.0))
                    .gap(px(10.0))
                    .child(tr().msg_motion_script_file_label())
                    .child(self.script_file_selector(cx)),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .map(|row| {
                        if narrow {
                            row.flex_col().items_start().gap(px(6.0))
                        } else {
                            row.gap(px(20.0)).h(px(28.0))
                        }
                    })
                    .child(div().w(px(149.0)).flex_shrink_0().child(offset))
                    .child(
                        div()
                            .flex()
                            .flex_1()
                            .min_w_0()
                            .items_center()
                            .gap(px(10.0))
                            .when(narrow, |row| row.w_full().h(px(28.0)))
                            .child(tr().msg_motion_script_scale_label())
                            .child(
                                div()
                                    .id("axis-script-scale")
                                    .flex()
                                    .flex_1()
                                    .min_w_0()
                                    .capture_any_mouse_down(cx.listener(
                                        move |this, event: &gpui::MouseDownEvent, window, cx| {
                                            if event.button == MouseButton::Left
                                                && event.click_count == 2
                                            {
                                                if reset_scale.read(cx).value().end() != 100.0 {
                                                    reset_scale.update(cx, |state, cx| {
                                                        state.set_value(100.0, window, cx)
                                                    });
                                                    this.change_scale(id, 100.0, cx);
                                                }
                                                cx.stop_propagation();
                                            }
                                        },
                                    ))
                                    .child(motion_slider(
                                        &scale,
                                        tr().msg_motion_script_scale_accessible().into(),
                                        window,
                                        cx,
                                    )),
                            )
                            .child(
                                div()
                                    .w(px(40.0))
                                    .text_right()
                                    .child(tr().percent(f64::from(percent), 0)),
                            ),
                    ),
            )
            .into_any_element()
    }

    fn commit_motion_input(
        &mut self,
        axis: AxisId,
        kind: NumericKind,
        show_error: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(axis_state) = self.axes.iter_mut().find(|item| item.id == axis) else {
            return;
        };
        let editor = &mut axis_state.motion.fields[kind as usize];
        // Display formatting must never quantize a setting merely because the
        // user focuses and leaves its editor.
        if !editor.dirty {
            return;
        }
        let value = kind.parse(&editor.input.read(cx).value());
        match value {
            Some(value) if value != editor.submitted => {
                editor.submitted = value;
                editor.dirty = false;
                self.playback_command(
                    PlaybackAction::AxisControl {
                        axis,
                        control: kind.control(value),
                    },
                    cx,
                );
            }
            Some(_) => editor.dirty = false,
            None if show_error => {
                self.errors
                    .report(tr().msg_motion_invalid_value(kind.label()).into());
                cx.notify();
            }
            _ => {}
        }
    }

    fn step_motion_input(
        &mut self,
        axis: AxisId,
        kind: NumericKind,
        action: StepAction,
        factor: f64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(axis_state) = self.axes.iter_mut().find(|item| item.id == axis) else {
            return;
        };
        let editor = &mut axis_state.motion.fields[kind as usize];
        let current = if editor.dirty {
            kind.parse(&editor.input.read(cx).value())
                .unwrap_or(editor.submitted)
        } else {
            editor.submitted
        };
        let delta = if action == StepAction::Increment {
            kind.step()
        } else {
            -kind.step()
        };
        let value = kind.bounded(current + delta * factor);
        if !value.is_finite() {
            return;
        }
        let changed = value != editor.submitted;
        if !changed && !editor.dirty {
            return;
        }
        editor.input.update(cx, |input, cx| {
            input.set_value(kind.format(value), window, cx)
        });
        editor.submitted = value;
        editor.dirty = false;
        if changed {
            self.playback_command(
                PlaybackAction::AxisControl {
                    axis,
                    control: kind.control(value),
                },
                cx,
            );
        }
    }

    pub(super) fn motion_popups(&self, cx: &Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .children(MotionSetting::ALL.map(|setting| self.motion_setting(setting, None, cx)))
    }

    /// The popover of one motion setting for the selected axis. `custom`
    /// replaces the toolbar icon, for example with a labeled list row.
    pub(in crate::app) fn motion_setting(
        &self,
        setting: MotionSetting,
        custom: Option<Button>,
        cx: &Context<Self>,
    ) -> gpui::AnyElement {
        let axis = &self.axes[self.selected];
        match setting {
            MotionSetting::Bypass => bypass::trigger(axis, custom, cx).into_any_element(),
            MotionSetting::Link => link::trigger(axis, custom, cx).into_any_element(),
            MotionSetting::Provider => provider::trigger(axis, custom, cx).into_any_element(),
            MotionSetting::SmartLimit => smart_limit::trigger(axis, custom, cx).into_any_element(),
            MotionSetting::SpeedLimit => self.home_or_speed(false, custom, cx),
            MotionSetting::Interpolation => {
                interpolation::trigger(axis, custom, cx).into_any_element()
            }
            MotionSetting::AutoHome => self.home_or_speed(true, custom, cx),
        }
    }

    fn home_or_speed(
        &self,
        home: bool,
        custom: Option<Button>,
        cx: &Context<Self>,
    ) -> gpui::AnyElement {
        let axis = &self.axes[self.selected];
        let id = axis.id;
        let view = cx.entity().downgrade();
        let (popover, trigger, icon, label, enabled, size) = if home {
            (
                "axis-auto-home",
                "axis-auto-home-trigger",
                "rfp/home.svg",
                MotionSetting::AutoHome.label(),
                axis.settings.auto_home_enabled,
                22.0,
            )
        } else {
            (
                "axis-speed-limit",
                "axis-speed-limit-trigger",
                "rfp/car-speed-limiter.svg",
                MotionSetting::SpeedLimit.label(),
                axis.settings.speed_limit_enabled,
                22.0,
            )
        };
        Popover::new(popover)
            .appearance(false)
            .trigger(custom.unwrap_or_else(|| {
                popup_toolbar_button(
                    trigger,
                    Icon::default().path(icon).text_color(rgb(if enabled {
                        0x008c1a
                    } else {
                        0x718792
                    })),
                    size,
                )
                .tooltip(label.clone())
                .accessibility_label(label)
            }))
            .content(move |_, window, cx| popup(&view, id, home, window, cx))
            .into_any_element()
    }
}

/// Motion settings of an axis in toolbar order. Every interface lists all of
/// them, so a new setting reaches each one through this registry.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::app) enum MotionSetting {
    Bypass,
    Link,
    Provider,
    SmartLimit,
    SpeedLimit,
    Interpolation,
    AutoHome,
}

impl MotionSetting {
    pub(in crate::app) const ALL: [Self; 7] = [
        Self::Bypass,
        Self::Link,
        Self::Provider,
        Self::SmartLimit,
        Self::SpeedLimit,
        Self::Interpolation,
        Self::AutoHome,
    ];

    pub(in crate::app) fn label(self) -> String {
        let text = tr();
        match self {
            Self::Bypass => text.msg_motion_bypass(),
            Self::Link => text.msg_motion_link_to_axis(),
            Self::Provider => text.msg_motion_without_script(),
            Self::SmartLimit => text.msg_motion_smart_limit(),
            Self::SpeedLimit => text.msg_motion_speed_limit(),
            Self::Interpolation => text.msg_motion_interpolation(),
            Self::AutoHome => text.msg_motion_auto_home(),
        }
    }

    pub(in crate::app) const fn icon(self) -> &'static str {
        match self {
            Self::Bypass => "rfp/motion-pause-outline.svg",
            Self::Link => "rfp/link-variant.svg",
            Self::Provider => "rfp/motion.svg",
            Self::SmartLimit => "rfp/chart-sankey-variant.svg",
            Self::SpeedLimit => "rfp/car-speed-limiter.svg",
            Self::Interpolation => "rfp/chart-bell-curve.svg",
            Self::AutoHome => "rfp/house.svg",
        }
    }

    /// The current state in a few words.
    pub(in crate::app) fn summary(self, settings: &AxisSettings) -> String {
        let text = tr();
        match self {
            Self::Bypass => {
                let targets = [
                    (
                        settings.bypass_script,
                        text.msg_motion_summary_bypass_script(),
                    ),
                    (
                        settings.bypass_motion_provider,
                        text.msg_motion_summary_bypass_motion(),
                    ),
                    (
                        settings.bypass_transition,
                        text.msg_motion_summary_bypass_transition(),
                    ),
                ]
                .into_iter()
                .filter_map(|(enabled, name)| enabled.then_some(name))
                .collect::<Vec<_>>();
                if targets.is_empty() {
                    text.msg_common_off()
                } else {
                    text.list(targets)
                }
            }
            Self::Link => match settings.link_axis {
                Some(axis) if settings.link_axis_has_priority => {
                    text.msg_motion_summary_link_priority(axis.to_string())
                }
                Some(axis) => axis.to_string(),
                None => text.msg_common_off(),
            },
            Self::Provider => settings
                .selected_motion_provider
                .as_deref()
                .map_or_else(|| text.msg_common_none(), provider::display_name),
            Self::SmartLimit => settings.smart_limit_input_axis.map_or_else(
                || text.msg_common_off(),
                |axis| text.msg_motion_summary_smart_limit(axis.to_string()),
            ),
            Self::SpeedLimit => {
                if settings.speed_limit_enabled {
                    text.msg_motion_summary_speed_limit(
                        text.percent(settings.speed_limit_units_per_second * 100.0, 0),
                    )
                } else {
                    text.msg_common_off()
                }
            }
            Self::Interpolation => interpolation::display_name(settings.interpolation, true),
            Self::AutoHome => {
                if settings.auto_home_enabled {
                    text.msg_motion_summary_auto_home(
                        text.number(settings.auto_home_delay, 2),
                        text.percent(settings.auto_home_target * 100.0, 0),
                    )
                } else {
                    text.msg_common_off()
                }
            }
        }
    }
}

/// A motion setting's controls, expanded in the mixer's axis sheet, built
/// from the panels the popovers show. It is a view of its own: the panels
/// read the player, which cannot be read while it renders itself. As an
/// uncached child it renders again whenever the player does.
pub(in crate::app) struct MotionPage {
    player: WeakEntity<Player>,
    axis: AxisId,
    setting: MotionSetting,
}

impl MotionPage {
    pub(in crate::app) fn new(
        player: &Entity<Player>,
        axis: AxisId,
        setting: MotionSetting,
    ) -> Self {
        Self {
            player: player.downgrade(),
            axis,
            setting,
        }
    }
}

impl gpui::Render for MotionPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (owner, id) = (&self.player, self.axis);
        let scheme = super::ui::style::Style::get(cx).scheme;
        let page = match self.setting {
            MotionSetting::Bypass => bypass::body(owner, id, cx),
            MotionSetting::Link => link::panel(owner, id, cx),
            MotionSetting::Provider => provider::body(owner, id, window, cx),
            MotionSetting::SmartLimit => smart_limit::panel(owner, id, window, cx),
            MotionSetting::Interpolation => interpolation::panel(owner, id, window, cx),
            MotionSetting::SpeedLimit => popup(owner, id, false, window, cx),
            MotionSetting::AutoHome => popup(owner, id, true, window, cx),
        };
        // The sheet supplies the surface; the popover's own gives way.
        page.w_full()
            .p(px(0.0))
            .gap(px(12.0))
            .bg(gpui::transparent_black())
            .shadow(Vec::new())
            .rounded(px(0.0))
            .text_size(px(14.0))
            .line_height(px(20.0))
            .text_color(scheme.on_surface.hsla())
    }
}
