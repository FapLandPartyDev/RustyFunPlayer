//! Labeled rows and the underlined, right-aligned number fields of the
//! motion, provider and shortcut editors, and the held step buttons they share
//! with the input preferences.
//!
//! Each editor keeps its established height, text size and underline. They
//! are parameters of one field instead of separate copies of its layout.

use std::{cell::Cell, rc::Rc};

use gpui::{
    AnyElement, App, ClickEvent, Div, ElementId, Entity, Hsla, IntoElement, MouseButton,
    SharedString, Stateful, TextAlign, Window, div, prelude::*, px,
};
use gpui_base::NumberInput;
use gpui_component::{
    Sizable,
    button::Button,
    input::{Input, InputState},
};

/// A row of a label followed by its field.
pub(in crate::app) fn field_row(label: impl IntoElement, gap: f32) -> Div {
    div().flex().items_center().gap(px(gap)).child(label)
}

/// Layout parameters of a [`number_field`].
#[derive(Clone, Copy, Debug)]
pub(in crate::app) struct NumberStyle {
    pub height: f32,
    pub text_size: f32,
    /// Bottom border of the field, if the field draws its own underline.
    pub underline: Option<Hsla>,
    /// Removes the gap the text input leaves around its affixes.
    pub tight: bool,
    /// Grows the row and the text input along the main axis, as the provider
    /// details do, instead of filling the field height with the text input in
    /// a shrinkable box.
    pub flex: bool,
}

/// A number field without the toolkit stepper: the right-aligned text, then
/// `trailing` elements such as a unit and step buttons.
pub(in crate::app) fn number_field(
    input: &Entity<InputState>,
    label: impl Into<SharedString>,
    style: NumberStyle,
    trailing: impl IntoIterator<Item = AnyElement>,
) -> NumberInput {
    NumberInput::new(input)
        .stepper(false)
        .w_full()
        .h(px(style.height))
        .accessibility_label(label)
        .input(
            div()
                .flex()
                .items_center()
                .map(|row| {
                    if style.flex {
                        row.flex_1()
                    } else {
                        row.h_full()
                    }
                })
                .when_some(style.underline, |field, color| {
                    field.border_b_1().border_color(color)
                })
                .map(|row| {
                    let text = Input::new(input)
                        .small()
                        .appearance(false)
                        .px_0()
                        .when(style.tight, |input| input.gap_0())
                        .text_size(px(style.text_size))
                        .text_align(TextAlign::Right);
                    if style.flex {
                        row.child(text.flex_1())
                    } else {
                        row.child(div().flex_1().min_w_0().child(text))
                    }
                })
                .children(trailing),
        )
}

/// Hover state of a held step button, kept across renders.
pub(in crate::app) fn step_hover(
    id: impl Into<ElementId>,
    window: &mut Window,
    cx: &mut App,
) -> Rc<Cell<bool>> {
    window
        .use_keyed_state((id.into(), "hovered"), cx, |_, _| Rc::new(Cell::new(false)))
        .read(cx)
        .clone()
}

/// A step button that steps on press and repeats while held. `press` starts
/// the repeat, `release` ends it wherever the pointer is released, and a
/// keyboard activation steps once with `step`. Repeats pause while the pointer
/// leaves the button, as `hovered` reports.
pub(in crate::app) fn held_step_button(
    id: impl Into<ElementId>,
    button: Button,
    hovered: Rc<Cell<bool>>,
    press: impl Fn(&mut Window, &mut App) + 'static,
    release: impl Fn(&mut App) + Clone + 'static,
    step: impl Fn(&mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let release_outside = release.clone();
    div()
        .id((id.into(), "press"))
        .flex_none()
        .on_mouse_down(MouseButton::Left, move |_, window, cx| press(window, cx))
        .on_mouse_up(MouseButton::Left, move |_, _, cx| release(cx))
        .on_mouse_up_out(MouseButton::Left, move |_, _, cx| release_outside(cx))
        .child(
            button
                .on_hover(move |hover, _, _| hovered.set(*hover))
                .on_click(move |event, window, cx| {
                    if !matches!(event, ClickEvent::Mouse(_)) {
                        step(window, cx);
                    }
                }),
        )
}
