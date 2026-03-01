//! Motion value popups: numeric inputs with stepping and repeat.

use std::{cell::Cell, rc::Rc};

use gpui::{
    App, Context, Entity, FocusHandle, Focusable, FontWeight, Task, TextAlign, WeakEntity, Window,
    canvas, div, fill, prelude::*, px, rgb,
};
use gpui_base::StepAction;
use gpui_component::{
    button::{Button, ButtonVariants},
    input::InputState,
    popover::PopoverState,
};
use rfp_adapters::playback::PlaybackAction;
use rfp_core::axis::AxisId;

use super::NumericKind;
use crate::app::{
    Player,
    theme::colors,
    widgets::{
        Reveal, field_label, help_badge,
        number::{NumberStyle, field_row, held_step_button, number_field, step_hover},
        repeat, toggle_switch,
    },
};
use crate::i18n::tr;

/// A popup owns its repeat task so a closed popup cannot keep stepping.
pub(super) struct MotionPopup {
    pub(super) owner: WeakEntity<Player>,
    pub(super) popover: Option<WeakEntity<PopoverState>>,
    pub(super) axis: AxisId,
    pub(super) repeat: Option<Task<()>>,
}

impl MotionPopup {
    fn step(
        &self,
        kind: NumericKind,
        action: StepAction,
        factor: f64,
        window: &mut Window,
        cx: &mut App,
    ) {
        let _ = self.owner.update(cx, |owner, cx| {
            owner.step_motion_input(self.axis, kind, action, factor, window, cx);
        });
    }

    fn can_repeat(&self, window: &Window, cx: &App) -> bool {
        window.is_window_active()
            && self.owner.upgrade().is_some_and(|owner| {
                let owner = owner.read(cx);
                owner.axes[owner.selected].id == self.axis
                    && self.popover.as_ref().map_or(
                        owner.axis_expanded || crate::app::ui::Interface::modern(cx),
                        |popover| {
                            popover
                                .upgrade()
                                .is_some_and(|popup| popup.read(cx).is_open())
                        },
                    )
            })
    }

    fn start_repeat(
        &mut self,
        action: StepAction,
        focus: FocusHandle,
        hovered: Rc<Cell<bool>>,
        step: impl Fn(&Self, StepAction, f64, &mut Window, &mut App) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        focus.focus(window, cx);
        hovered.set(true);
        step(self, action, 1.0, window, cx);
        let view = cx.entity().downgrade();
        let mut factor = 1.0;
        let mut steps = 1;
        self.repeat = Some(repeat::while_pressed(window, cx, move |window, cx| {
            view.update(cx, |popup, cx| {
                if !focus.is_focused(window) || !popup.can_repeat(window, cx) {
                    return false;
                }
                if hovered.get() {
                    if steps == 100 {
                        steps = 0;
                        factor *= 10.0;
                    }
                    step(popup, action, factor, window, cx);
                    steps += 1;
                }
                true
            })
            .unwrap_or(false)
        }));
    }
}

pub(super) fn popup<T: 'static>(
    view: &WeakEntity<Player>,
    axis: AxisId,
    home: bool,
    window: &mut Window,
    cx: &mut Context<T>,
) -> gpui::Div {
    let key = gpui::SharedString::from(format!("motion-popup-{axis}-{home}"));
    let state = popup_state(key, view, axis, window, cx);
    popup_body(view, state, axis, home, window, cx)
}

pub(super) fn popup_state<T: 'static>(
    key: impl Into<gpui::ElementId>,
    view: &WeakEntity<Player>,
    axis: AxisId,
    window: &mut Window,
    cx: &mut Context<T>,
) -> WeakEntity<MotionPopup> {
    // Inside a popover, repeating stops when it closes; inline in the
    // mixer's sheet there is no popover.
    let popover = cx
        .entity()
        .into_any()
        .downcast::<PopoverState>()
        .ok()
        .map(|popover| popover.downgrade());
    let state = window.use_keyed_state(key, cx, |_, _| MotionPopup {
        owner: view.clone(),
        popover,
        axis,
        repeat: None,
    });
    state.downgrade()
}

fn popup_body(
    view: &WeakEntity<Player>,
    state: WeakEntity<MotionPopup>,
    axis: AxisId,
    home: bool,
    window: &mut Window,
    cx: &mut App,
) -> gpui::Div {
    let material = crate::app::ui::Interface::modern(cx);
    let panel = div()
        .w(px(220.0))
        .px(px(10.0))
        .pt(px(if home { 10.0 } else { 14.0 }))
        .pb(px(if home { 19.0 } else { 22.0 }))
        .flex()
        .flex_col()
        .bg(crate::app::theme::Palette::get(cx).panel())
        .rounded(px(3.0))
        .shadow_md()
        .text_size(px(13.0))
        .font_weight(FontWeight::NORMAL)
        .text_color(crate::app::theme::Palette::get(cx).tone(0x333333, 0xf1f1f1))
        .line_height(px(14.0));
    let Some(owner) = view.upgrade() else {
        return panel;
    };
    let Some(model) = owner.read(cx).axes.iter().find(|item| item.id == axis) else {
        return panel;
    };
    let settings = model.settings.clone();
    let inputs = model
        .motion
        .fields
        .each_ref()
        .map(|field| field.input.clone());
    let checked = if home {
        settings.auto_home_enabled
    } else {
        settings.speed_limit_enabled
    };
    let toggle_view = view.clone();
    let text = tr();
    let mut panel = panel.child(
        div()
            .flex()
            .items_center()
            .gap(px(10.0))
            .h(px(if material {
                48.0
            } else if home {
                32.0
            } else {
                24.0
            }))
            .mb(px(if home || material { 0.0 } else { 6.0 }))
            .when(material, |row| row.justify_between())
            .child(
                div()
                    .when(!home && !material, |label| label.w(px(50.0)))
                    .child(field_label(text.msg_motion_enabled_label(), cx)),
            )
            // Material keeps the help beside its label and the switch at the
            // row's end.
            .when(!home && material, |row| {
                row.child(help_badge(
                    cx,
                    "speed-limit-help",
                    text.msg_motion_speed_limit_help(),
                ))
                .child(div().flex_1())
            })
            .child(
                toggle_switch(cx, "motion-enabled", text.msg_common_enabled(), checked).on_change(
                    move |_, _, _, cx| {
                        let _ = toggle_view.update(cx, |this, cx| {
                            let action = if home {
                                PlaybackAction::ToggleAxisAutoHome(axis)
                            } else {
                                PlaybackAction::ToggleAxisSpeedLimit(axis)
                            };
                            this.playback_command(action, cx);
                        });
                    },
                ),
            )
            .when(!home && !material, |row| {
                row.child(div().flex_1()).child(help_badge(
                    cx,
                    "speed-limit-help",
                    text.msg_motion_speed_limit_help(),
                ))
            })
            .reveal_focus("reveal-motion-enabled", cx),
    );
    if home {
        let view = view.clone();
        panel = panel.child(
            div()
                .flex()
                .items_center()
                .gap(px(10.0))
                .h(px(if material { 48.0 } else { 24.0 }))
                .mb(px(if material { 0.0 } else { 7.0 }))
                .when(material, |row| row.justify_between())
                .child(field_label(text.msg_motion_home_inside_script_label(), cx))
                .child(
                    toggle_switch(
                        cx,
                        "home-inside-script",
                        text.msg_motion_home_inside_script(),
                        settings.auto_home_inside_script,
                    )
                    .on_change(move |_, _, _, cx| {
                        let _ = view.update(cx, |this, cx| {
                            this.playback_command(
                                PlaybackAction::ToggleAxisHomeInsideScript(axis),
                                cx,
                            )
                        });
                    }),
                )
                .reveal_focus("reveal-home-inside-script", cx),
        );
        for kind in [
            NumericKind::HomeDelay,
            NumericKind::HomeDuration,
            NumericKind::HomeTarget,
        ] {
            panel = panel.child(numeric_row(
                state.clone(),
                kind,
                &inputs[kind as usize],
                window,
                cx,
            ));
        }
    } else {
        panel = panel.child(numeric_row(
            state,
            NumericKind::Speed,
            &inputs[NumericKind::Speed as usize],
            window,
            cx,
        ));
        let inverse =
            text.msg_motion_seconds_per_unit(if settings.speed_limit_units_per_second == 0.0 {
                "∞".to_owned()
            } else {
                text.number(1.0 / settings.speed_limit_units_per_second, 3)
            });
        panel = panel.child(
            div()
                .mt(px(5.0))
                .text_align(TextAlign::Right)
                .child(inverse),
        );
    }
    panel
}

pub(super) fn numeric_row(
    view: WeakEntity<MotionPopup>,
    kind: NumericKind,
    input: &Entity<InputState>,
    window: &mut Window,
    cx: &mut App,
) -> gpui::Div {
    let material = crate::app::ui::Interface::modern(cx);
    field_row(field_label(kind.label(), cx), 10.0)
        .h(px(28.0))
        .when(material, |row| row.justify_between().h(px(48.0)))
        .child(
            numeric_input(view, kind, input, window, cx)
                .when(material, |field| field.flex_none().w(px(168.0))),
        )
}

pub(super) fn numeric_input(
    view: WeakEntity<MotionPopup>,
    kind: NumericKind,
    input: &Entity<InputState>,
    window: &mut Window,
    cx: &mut App,
) -> gpui::Stateful<gpui::Div> {
    let material = crate::app::ui::Interface::modern(cx);
    let focus = input.read(cx).focus_handle(cx);
    let paint_focus = focus.clone();
    let step_view = view.clone();
    let scroll_view = view.clone();
    // The old field keeps its right-to-left steps and tight units.
    let order = if material {
        [StepAction::Decrement, StepAction::Increment]
    } else {
        [StepAction::Increment, StepAction::Decrement]
    };
    let suffix = if material {
        format!(" {}", kind.suffix().trim_start())
    } else {
        kind.suffix().to_owned()
    };
    let step_markers = order.map(|action| {
        step_button(
            view.clone(),
            input,
            action,
            move |popup, action, factor, window, cx| popup.step(kind, action, factor, window, cx),
            window,
            cx,
        )
        .into_any_element()
    });
    let number = number_field(
        input,
        kind.label(),
        NumberStyle {
            height: if material { 38.0 } else { 21.0 },
            text_size: 13.0,
            underline: None,
            tight: true,
            flex: false,
        },
        std::iter::once(div().flex_shrink_0().child(suffix).into_any_element()).chain(step_markers),
    )
    .on_step(move |action, window, cx| {
        let _ = step_view.update(cx, |popup, cx| popup.step(kind, action, 1.0, window, cx));
    });
    let scheme = crate::app::ui::style::Style::get(cx).scheme;
    // A focused outlined field takes a 2 px primary outline; the padding
    // shrinks with it so the number keeps its place.
    let focused = focus.is_focused(window);
    let reveal = crate::app::widgets::reveal_when(&focus, cx);
    div()
        .id(("motion-input", input.entity_id()))
        .children(reveal)
        .when(material, |field| {
            field
                .justify_center()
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
        })
        .flex()
        .flex_col()
        .on_scroll(move |event, window, cx| {
            let vertical = event.delta.pixel_delta(px(1.0)).y;
            if vertical == px(0.0)
                || ((material || !matches!(kind, NumericKind::Offset)) && !focus.is_focused(window))
            {
                return;
            }
            let action = if vertical > px(0.0) {
                StepAction::Increment
            } else {
                StepAction::Decrement
            };
            let _ = scroll_view.update(cx, |popup, cx| popup.step(kind, action, 1.0, window, cx));
            cx.stop_propagation();
        })
        .flex_1()
        .min_w_0()
        .when(matches!(kind, NumericKind::Speed), |view| {
            view.flex_none().ml_auto().w(px(150.0))
        })
        .child(number)
        .when(!material, |field| {
            field.child(
                canvas(
                    |_, _, _| (),
                    move |bounds, (), window, _| {
                        // The popup can reuse its layout on a focus change.
                        // Use current focus when painting the underline.
                        let color = if paint_focus.is_focused(window) {
                            rgb(colors::BLUE_GREY_400)
                        } else {
                            rgb(colors::GREY_600)
                        };
                        window.paint_quad(fill(bounds, color));
                    },
                )
                .h(px(1.0))
                .w_full(),
            )
        })
}

pub(super) fn step_button(
    view: WeakEntity<MotionPopup>,
    input: &Entity<InputState>,
    action: StepAction,
    step: impl Fn(&MotionPopup, StepAction, f64, &mut Window, &mut App) + Clone + 'static,
    window: &mut Window,
    cx: &mut App,
) -> gpui::Stateful<gpui::Div> {
    let plus = action == StepAction::Increment;
    let id = (
        if plus { "motion-plus" } else { "motion-minus" },
        input.entity_id(),
    );
    let focus = window
        .use_keyed_state(id, cx, |_, cx| cx.focus_handle())
        .read(cx)
        .clone();
    let hovered = step_hover(id, window, cx);
    let repeat_hover = hovered.clone();
    let press_view = view.clone();
    let press_step = step.clone();
    let repeat_focus = focus.clone();
    let release_view = view.clone();
    let reveal = crate::app::widgets::reveal_when(&focus, cx);
    held_step_button(
        id,
        Button::new(id)
            .track_focus(&focus)
            .accessibility_label(if plus {
                tr().msg_motion_increase()
            } else {
                tr().msg_motion_decrease()
            })
            .ghost()
            .p_0()
            .w(px(22.0))
            .h(px(22.0))
            .child(step_mark(plus)),
        hovered,
        move |window, cx| {
            let _ = press_view.update(cx, |popup, cx| {
                popup.start_repeat(
                    action,
                    repeat_focus.clone(),
                    repeat_hover.clone(),
                    press_step.clone(),
                    window,
                    cx,
                );
            });
        },
        move |cx| {
            let _ = release_view.update(cx, |popup, _| popup.repeat = None);
        },
        move |window, cx| {
            let _ = view.update(cx, |popup, cx| step(popup, action, 1.0, window, cx));
        },
    )
    .children(reveal)
}

pub(in crate::app) fn step_mark(plus: bool) -> gpui::Div {
    div()
        .relative()
        .size(px(12.0))
        .child(
            div()
                .absolute()
                .top(px(5.0))
                .left_0()
                .w(px(12.0))
                .h(px(2.0))
                .bg(rgb(0x9e9e9e)),
        )
        .when(plus, |view| {
            view.child(
                div()
                    .absolute()
                    .top_0()
                    .left(px(5.0))
                    .w(px(2.0))
                    .h(px(12.0))
                    .bg(rgb(0x9e9e9e)),
            )
        })
}
