use gpui::{
    App, Entity, Focusable, IntoElement, Pixels, SharedString, Window, div, prelude::*, px,
};
use gpui_component::{
    Sizable,
    button::{Button, ButtonVariants},
    input::{Input, InputState, NumberInputEvent, StepAction},
};

use crate::app::{
    motion::step_mark,
    theme::Palette,
    widgets::number::{NumberStyle, number_field},
};

pub(super) fn form(compact: bool) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .when(compact, |body| {
            body.px(px(4.0)).pt(px(12.0)).text_size(px(13.0))
        })
        .when(!compact, |body| body.gap(px(5.0)))
}

fn underline(input: &Entity<InputState>, window: &Window, cx: &App) -> gpui::Hsla {
    if input.focus_handle(cx).is_focused(window) {
        Palette::get(cx).mid
    } else {
        Palette::get(cx).tone(0x757575, 0xadadad).into()
    }
}

pub(super) fn path_width(input: &Entity<InputState>, window: &Window, cx: &App) -> Pixels {
    let value = input.read(cx).value();
    let run = window.text_style().to_run(value.len());
    let width = window
        .text_system()
        .shape_line(value, px(13.0), &[run], None)
        .width;
    // Reserve the same label, clear affordance and insets as the original.
    (width + px(118.0)).clamp(px(192.0), px(342.0))
}

pub(super) fn text(
    input: &Entity<InputState>,
    label: impl Into<SharedString>,
    window: &Window,
    cx: &App,
) -> impl IntoElement {
    div()
        .h(px(25.0))
        .border_b_1()
        .border_color(underline(input, window, cx))
        .child(
            Input::new(input)
                .small()
                .appearance(false)
                .px_0()
                .cleanable(true)
                .text_size(px(13.0))
                .aria_label(label),
        )
}

pub(super) fn number(
    input: &Entity<InputState>,
    label: SharedString,
    window: &Window,
    cx: &App,
) -> impl IntoElement {
    number_field(
        input,
        label,
        NumberStyle {
            height: 25.0,
            text_size: 13.0,
            underline: Some(underline(input, window, cx)),
            tight: false,
            flex: false,
        },
        [
            spin(input, StepAction::Increment).into_any_element(),
            spin(input, StepAction::Decrement).into_any_element(),
        ],
    )
}

fn spin(input: &Entity<InputState>, action: StepAction) -> Button {
    let plus = action == StepAction::Increment;
    let (id, label) = if plus {
        ("Increase", crate::i18n::tr().msg_shortcut_increase())
    } else {
        ("Decrease", crate::i18n::tr().msg_shortcut_decrease())
    };
    let input = input.clone();
    Button::new((id, input.entity_id()))
        .ghost()
        .p_0()
        .w(px(22.0))
        .h(px(22.0))
        .accessibility_label(label)
        .child(step_mark(plus))
        .on_click(move |_, window, cx| {
            input.update(cx, |field, cx| {
                field.focus(window, cx);
                cx.emit(NumberInputEvent::Step(action));
            });
        })
}
