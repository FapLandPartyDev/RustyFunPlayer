use gpui::{
    App, Context, Entity, Focusable, IntoElement, ParentElement, Render, Styled, Task, TextAlign,
    Window, div, prelude::*, px,
};
use gpui_base::CheckboxState;
use gpui_component::{
    Icon, IconName, Sizable,
    input::{Input, InputState, NumberInputEvent, StepAction},
};

use super::{Shortcuts, editor, gamepad::editor::GamepadEditor, mouse::editor::MouseEditor};
use crate::app::{
    theme::Palette,
    widgets::{
        material_checkbox,
        number::{held_step_button, step_hover},
        repeat, toolbar_button,
    },
};
use crate::i18n::tr;

#[derive(Clone, Copy, Default, Eq, PartialEq)]
pub(super) enum Page {
    #[default]
    Mouse,
    Gamepad,
}

pub(super) struct InputEditor {
    shortcuts: Entity<Shortcuts>,
    mouse: Entity<MouseEditor>,
    gamepad: Entity<GamepadEditor>,
}

impl InputEditor {
    pub fn new(shortcuts: Entity<Shortcuts>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mouse = cx.new(|cx| MouseEditor::new(shortcuts.clone(), window, cx));
        let gamepad = cx.new(|cx| GamepadEditor::new(shortcuts.clone(), window, cx));
        Self {
            shortcuts,
            mouse,
            gamepad,
        }
    }
}

impl Render for InputEditor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = Palette::get(cx);
        let modern = crate::app::ui::Interface::modern(cx);
        let scheme = crate::app::ui::style::Style::get(cx).scheme;
        let shortcuts = self.shortcuts.read(cx);
        let selected = shortcuts.input_page;
        let logging = match selected {
            Page::Mouse => shortcuts.settings.mouse.logging,
            Page::Gamepad => shortcuts.settings.gamepad.logging,
        };
        let editor = cx.entity().downgrade();
        let diagnostics = material_checkbox(cx, "input-logging", logging)
            .child(tr().msg_shortcut_input_logging())
            .accessibility_label(tr().msg_shortcut_input_enable_logging())
            .on_change(move |state, _, _, cx| {
                let _ = editor.update(cx, |this, cx| {
                    this.shortcuts.update(cx, |shortcuts, _| {
                        let enabled = match selected {
                            Page::Mouse => &mut shortcuts.settings.mouse.logging,
                            Page::Gamepad => &mut shortcuts.settings.gamepad.logging,
                        };
                        *enabled = state == CheckboxState::Checked;
                        shortcuts.refresh_desktop_input();
                    });
                    cx.notify();
                });
            });
        div()
            .flex()
            .items_start()
            .rounded(px(4.0))
            .overflow_hidden()
            .bg(palette.tone(0xfdfdfd, 0x303030))
            .shadow_sm()
            .when(modern, |panel| {
                panel
                    .w_full()
                    .rounded(px(16.0))
                    .bg(scheme.surface_container.hsla())
                    .shadow_none()
            })
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .self_stretch()
                    .children(
                        [
                            (
                                "Mouse",
                                "RawInput",
                                tr().msg_shortcut_input_mouse(),
                                Page::Mouse,
                            ),
                            (
                                "Gamepad",
                                "XInput",
                                tr().msg_shortcut_input_gamepad(),
                                Page::Gamepad,
                            ),
                        ]
                        .into_iter()
                        .map(|(modern_id, classic, label, page)| {
                            // The classic tabs keep the original input API names.
                            let (id, label) = if modern {
                                (modern_id, label)
                            } else {
                                (classic, classic.to_owned())
                            };
                            editor::tab(id, label, selected == page, palette)
                                .when(modern, |tab| {
                                    tab.h(px(48.0))
                                        .px(px(16.0))
                                        .m(px(4.0))
                                        .rounded_full()
                                        .bg(if selected == page {
                                            scheme.secondary_container.hsla()
                                        } else {
                                            scheme.surface_container.hsla()
                                        })
                                        .text_color(if selected == page {
                                            scheme.on_secondary_container.hsla()
                                        } else {
                                            scheme.on_surface_variant.hsla()
                                        })
                                })
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.shortcuts.update(cx, |shortcuts, cx| {
                                        if shortcuts.input_page != page {
                                            shortcuts.input_page = page;
                                            cx.notify();
                                        }
                                    });
                                    cx.notify();
                                }))
                        }),
                    )
                    .child(
                        div()
                            .when(!modern, |row| row.absolute())
                            .left(px(0.0))
                            .right(px(0.0))
                            .bottom(px(8.0))
                            .h(if modern { px(48.0) } else { px(24.0) })
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(diagnostics),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .border_l_1()
                    .border_color(palette.mid)
                    .p(px(20.0))
                    .min_w_0()
                    .when(modern, |panel| {
                        panel.border_color(scheme.outline_variant.hsla())
                    })
                    .when(selected == Page::Mouse, |panel| {
                        panel.child(self.mouse.clone())
                    })
                    .when(selected == Page::Gamepad, |panel| {
                        panel.child(self.gamepad.clone())
                    }),
            )
    }
}

/// An input-preference number. Unlike [`number_field`](crate::app::widgets::number::number_field),
/// its step buttons sit outside the number frame and its unit uses the input
/// suffix slot, so it keeps its own layout.
pub(in crate::app::shortcuts) fn field(
    label: String,
    unit: String,
    state: &Entity<InputState>,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement + use<> {
    let palette = Palette::get(cx);
    let focused = state.read(cx).focus_handle(cx).is_focused(window);
    let material = crate::app::ui::Interface::modern(cx);
    let order = if material {
        [StepAction::Decrement, StepAction::Increment]
    } else {
        [StepAction::Increment, StepAction::Decrement]
    };
    div()
        .flex()
        .items_center()
        .h(px(if material { 40.0 } else { 26.0 }))
        .gap(px(if material { 12.0 } else { 5.0 }))
        .child(div().child(if material {
            label.clone()
        } else {
            tr().msg_settings_row_label(&label)
        }))
        .child(
            div()
                .id(("input-preference", state.entity_id()))
                .flex()
                .items_center()
                .flex_1()
                .h_full()
                .border_b_1()
                .border_color(if focused {
                    palette.mid
                } else {
                    palette.tone(0x757575, 0xa6a6a6).into()
                })
                .child(
                    gpui_base::NumberInput::new(state)
                        .on_step({
                            let state = state.clone();
                            move |direction, _, cx| {
                                state
                                    .update(cx, |_, cx| cx.emit(NumberInputEvent::Step(direction)));
                            }
                        })
                        .stepper(false)
                        .accessibility_label(label.clone())
                        .flex_1()
                        .input(
                            Input::new(state)
                                .small()
                                .appearance(false)
                                .text_size(px(12.0))
                                .text_align(TextAlign::Right)
                                .gap_0()
                                .px_0()
                                .suffix(div().text_size(px(12.0)).child(if material {
                                    format!(" {unit}")
                                } else {
                                    unit
                                })),
                        ),
                )
                .children(
                    order.into_iter().map(|direction| {
                        step_button(&label, state, direction, palette, window, cx)
                    }),
                ),
        )
}

fn step_button(
    label: &str,
    state: &Entity<InputState>,
    direction: StepAction,
    palette: Palette,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement + use<> {
    let (icon, verb, name) = match direction {
        StepAction::Increment => (
            IconName::Plus,
            "Increase",
            tr().msg_shortcut_increase_field(label),
        ),
        StepAction::Decrement => (
            IconName::Minus,
            "Decrease",
            tr().msg_shortcut_decrease_field(label),
        ),
    };
    let id = (verb, state.entity_id());
    let repeat = window.use_keyed_state(id, cx, |_, _| None::<Task<()>>);
    let hovered = step_hover(id, window, cx);
    let focus = state.read(cx).focus_handle(cx);
    let start = repeat.clone();
    let press = state.clone();
    let click = state.clone();
    let press_hovered = hovered.clone();
    held_step_button(
        id,
        toolbar_button(
            id,
            Icon::new(icon).text_color(palette.tone(0x999999, 0xb0b0b0)),
            18.0,
        )
        .w(px(22.0))
        .h(px(24.0))
        .tab_stop(false)
        .accessibility_label(name),
        hovered,
        move |window, cx| {
            focus.focus(window, cx);
            press_hovered.set(true);
            press.update(cx, |_, cx| cx.emit(NumberInputEvent::Step(direction)));
            let field = press.downgrade();
            let focus = focus.clone();
            let hovered = press_hovered.clone();
            let task = repeat::while_pressed(window, cx, move |window, cx| {
                if !window.is_window_active() || !focus.is_focused(window) {
                    return false;
                }
                !hovered.get()
                    || field
                        .update(cx, |_, cx| cx.emit(NumberInputEvent::Step(direction)))
                        .is_ok()
            });
            start.update(cx, |repeat, _| *repeat = Some(task));
        },
        move |cx| repeat.update(cx, |repeat, _| *repeat = None),
        move |_, cx| click.update(cx, |_, cx| cx.emit(NumberInputEvent::Step(direction))),
    )
}
