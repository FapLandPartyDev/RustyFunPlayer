//! Reusable UI components with application theme and accessibility defaults.

use crate::app::theme::colors;
use std::sync::{Arc, OnceLock};

use gpui::{
    App, ElementId, FontFeatures, Hsla, RenderOnce, SharedString, Styled, Window, div, prelude::*,
    px, rgb,
};
use gpui_base::{Checkbox, CheckboxState, Switch, SwitchThumb, SwitchTrack, motion::spring};
use gpui_component::{
    FocusableExt, Icon, IconName, Sizable,
    button::{Button, ButtonVariants},
    scroll::{Scrollbar, ScrollbarMode},
    tooltip::Tooltip,
};

use super::theme::{Palette, foreground};

pub(super) mod choice;
pub(super) mod connect;
pub(super) mod connection_tab;
pub(super) mod modal;
pub(super) mod motion;
pub(super) mod number;
pub(super) mod range;
pub(super) mod repeat;
pub(super) mod timing;

/// The width of [`overflow_scrollbar`]'s thumb.
pub(super) const OVERFLOW_SCROLLBAR_WIDTH: f32 = 8.0;

/// A vertical scrollbar laid over the scroll area tracked by `scroll`. It
/// shows while the content overflows and hides when everything fits. Put it
/// beside the scroll area in a `relative` parent of the same size.
pub(super) fn overflow_scrollbar(scroll: &gpui::ScrollHandle, thumb: Hsla) -> gpui::Div {
    let width = px(OVERFLOW_SCROLLBAR_WIDTH);
    div().absolute().inset_0().child(
        Scrollbar::vertical(scroll)
            .viewport_from_layout()
            .mode(ScrollbarMode::Always)
            .styles(move |styles| {
                styles
                    .track(|track| track.width(width).bg(gpui::transparent_black()))
                    .thumb(|bar| bar.width(width).inset(px(2.0)).radius(width).bg(thumb))
            }),
    )
}

pub(super) fn toolbar_button(id: impl Into<ElementId>, icon: Icon, icon_pixels: f32) -> Button {
    // gpui-component 0.10 derives an icon's size as 3/4 of a custom button
    // size. Explicit pixels avoid its default one-rem icon override; the
    // instance style then fixes the independent 36px toolbar hitbox.
    Button::new(id)
        .ghost()
        .focus_ring(false)
        .with_size(px(icon_pixels / 0.75))
        .w(px(36.0))
        .h(px(36.0))
        .icon(icon)
}

pub(super) fn popup_toolbar_button(
    id: impl Into<ElementId>,
    icon: Icon,
    icon_pixels: f32,
) -> Button {
    toolbar_button(id, icon, icon_pixels)
        .accessibility_click_action(gpui_base::actions::Confirm { secondary: false })
}

pub(super) fn material_checkbox(cx: &App, id: impl Into<ElementId>, checked: bool) -> Checkbox {
    let state = if checked {
        CheckboxState::Checked
    } else {
        CheckboxState::Unchecked
    };
    material_checkbox_state(cx, id, state)
}

pub(super) fn material_checkbox_state(
    cx: &App,
    id: impl Into<ElementId>,
    state: CheckboxState,
) -> Checkbox {
    let mark = match state {
        CheckboxState::Unchecked => None,
        CheckboxState::Checked => Some(IconName::Check),
        CheckboxState::Indeterminate => Some(IconName::Minus),
    };
    let palette = Palette::get(cx);
    let material = crate::app::ui::Interface::modern(cx);
    let scheme = crate::app::ui::style::Style::get(cx).scheme;
    let primary: Hsla = if material {
        scheme.primary.hsla()
    } else if palette.uses_default_accent() {
        rgb(0x607d8b).into()
    } else {
        palette.mid
    };
    let check = if material {
        scheme.on_primary.hsla()
    } else if palette.uses_default_accent() {
        rgb(0xffffff).into()
    } else {
        foreground(primary)
    };
    let (size, border, rest) = if material {
        (14.0, 1.5, scheme.on_surface_variant.hsla())
    } else {
        (14.0, 1.0, primary)
    };
    Checkbox::new(id)
        .state(state)
        .flex()
        .h(px(15.0))
        .items_center()
        .gap(px(6.0))
        .cursor_pointer()
        .focus(move |box_| box_.bg(primary.opacity(34.0 / 255.0)))
        .child(
            div()
                .size(px(size))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(2.0))
                .border(px(border))
                .border_color(if mark.is_some() { primary } else { rest })
                .when_some(mark, |box_, mark| {
                    box_.bg(primary)
                        .child(Icon::new(mark).size(px(size - 2.0)).text_color(check))
                }),
        )
}

/// Material toolbar switch geometry, independent of the component theme's
/// global corner radius. The foundation supplies keyboard and ARIA behavior.
pub(super) fn toggle_switch(
    cx: &App,
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    checked: bool,
) -> Switch {
    let id = id.into();
    let label = label.into();
    if crate::app::ui::Interface::modern(cx) {
        return material_switch(cx, id, label, checked);
    }
    let palette = Palette::get(cx);
    let selected_track = if palette.uses_default_accent() {
        rgb(colors::BLUE_GREY_200).into()
    } else {
        palette.light
    };
    Switch::new(id.clone())
        .accessibility_label(label)
        .checked(checked)
        .relative()
        .w(px(34.0))
        .h(px(20.0))
        .flex_shrink_0()
        .cursor_pointer()
        .focus(move |style| style.bg(palette.mid.opacity(48.0 / 255.0)).rounded_full())
        .child(
            SwitchTrack::new((id.clone(), "track"))
                .checked(checked)
                .absolute()
                .top(px(4.0))
                .left(px(1.0))
                .w(px(32.0))
                .h(px(12.0))
                .rounded_full()
                .bg(if checked {
                    selected_track
                } else {
                    palette.tone(0xbdbdbd, 0x757575).into()
                }),
        )
        .child(AnimatedSwitchThumb {
            id: (id, "thumb-motion").into(),
            checked,
            thumb: SwitchThumb::new(checked)
                .absolute()
                .top(px(1.0))
                .size(px(18.0))
                .rounded_full()
                .border_1()
                .border_color(if checked {
                    palette.mid
                } else {
                    palette.tone(0xe0e0e0, 0x666666).into()
                })
                .bg(if checked {
                    palette.mid
                } else {
                    palette.tone(0xfafafa, 0xbdbdbd).into()
                })
                .shadow_sm(),
        })
}

/// The Material 3 switch: a 52×32 track with a handle that grows when on.
fn material_switch(cx: &App, id: ElementId, label: SharedString, checked: bool) -> Switch {
    let scheme = crate::app::ui::style::Style::get(cx).scheme;
    let size = if checked { 16.0 } else { 12.0 };
    let ring = scheme.primary.hsla();
    Switch::new(id.clone())
        .accessibility_label(label)
        .checked(checked)
        .relative()
        .w(px(36.0))
        .h(px(20.0))
        .flex_shrink_0()
        .rounded_full()
        .cursor_pointer()
        .focus_visible(move |switch| switch.border_2().border_color(ring))
        .child(
            SwitchTrack::new((id, "track"))
                .checked(checked)
                .absolute()
                .inset_0()
                .rounded_full()
                .bg(if checked {
                    scheme.primary.hsla()
                } else {
                    scheme.surface_container_highest.hsla()
                })
                .when(!checked, |track| {
                    track.border_1().border_color(scheme.outline.hsla())
                }),
        )
        .child(
            SwitchThumb::new(checked)
                .absolute()
                .top(px(10.0 - size / 2.0))
                .left(px(if checked { 36.0 - 2.0 - size } else { 4.0 }))
                .size(px(size))
                .rounded_full()
                .bg(if checked {
                    scheme.on_primary.hsla()
                } else {
                    scheme.outline.hsla()
                }),
        )
}

#[derive(IntoElement)]
struct AnimatedSwitchThumb {
    id: ElementId,
    checked: bool,
    thumb: SwitchThumb,
}

impl RenderOnce for AnimatedSwitchThumb {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let target = px(if self.checked { 16.0 } else { 0.0 });
        let left = spring(
            self.id,
            target,
            motion::FAST_SPATIAL.with_epsilon(0.1),
            window,
            cx,
        );
        self.thumb.left(left)
    }
}

/// WPF's AllSmallCaps selects both lowercase- and uppercase-to-small-cap
/// substitutions. The embedded original Roboto faces contain both features.
pub(super) fn all_small_caps() -> FontFeatures {
    static FEATURES: OnceLock<FontFeatures> = OnceLock::new();
    FEATURES
        .get_or_init(|| FontFeatures(Arc::new(vec![("smcp".into(), 1), ("c2sc".into(), 1)])))
        .clone()
}

/// A form label. Classic labels end in a colon (or an ellipsis for
/// headings); Material labels do not. Chinese labels end in a full-width
/// colon or ellipsis instead.
pub(super) fn field_label(text: impl Into<SharedString>, cx: &App) -> SharedString {
    let text = text.into();
    if !crate::app::ui::Interface::modern(cx) {
        return text;
    }
    let trimmed = text
        .trim_end_matches([':', '：'])
        .trim_end_matches("...")
        .trim_end_matches('…');
    if trimmed.len() == text.len() {
        text
    } else {
        SharedString::from(trimmed.to_owned())
    }
}

/// Classic panel headings use small caps; Material headings use plain text.
pub(super) fn heading_features(cx: &App) -> FontFeatures {
    if crate::app::ui::Interface::modern(cx) {
        FontFeatures::default()
    } else {
        all_small_caps()
    }
}

pub(super) fn help_badge(
    cx: &App,
    id: &'static str,
    explanation: impl Into<SharedString>,
) -> gpui::AnyElement {
    let explanation: SharedString = explanation.into();
    if crate::app::ui::Interface::modern(cx) {
        let scheme = crate::app::ui::style::Style::get(cx).scheme;
        return div()
            .id(id)
            .flex_shrink_0()
            .child(
                Icon::new(IconName::Info)
                    .size(px(18.0))
                    .text_color(scheme.on_surface_variant.hsla()),
            )
            .tooltip(move |window, cx| Tooltip::new(explanation.clone()).build(window, cx))
            .into_any_element();
    }
    let light = Palette::get(cx).light;
    div()
        .id(id)
        .size(px(14.0))
        .flex_shrink_0()
        .rounded_full()
        .bg(light)
        .flex()
        .items_center()
        .justify_center()
        .child(
            gpui::svg()
                .path("rfp/help.svg")
                .size(px(10.0))
                .text_color(foreground(light)),
        )
        .tooltip(move |window, cx| Tooltip::new(explanation.clone()).build(window, cx))
        .into_any_element()
}

pub(super) fn labeled_row(
    label: impl Into<SharedString>,
    label_width: gpui::Pixels,
    input: impl IntoElement,
) -> gpui::Div {
    number::field_row(
        div().w(label_width).flex_shrink_0().child(label.into()),
        8.0,
    )
    .child(div().flex_1().min_w_0().child(input))
}

/// The scroll container that keeps keyboard focus in view: the Mixer
/// sheet sets it while an Advanced setting is expanded in it.
pub(super) struct RevealScroll(pub(super) gpui::ScrollHandle);

impl gpui::Global for RevealScroll {}

thread_local! {
    /// The focus handles of rows that reveal themselves, by row.
    static REVEAL_ROWS: std::cell::RefCell<std::collections::HashMap<ElementId, gpui::FocusHandle>> =
        Default::default();
}

/// A layer over a control that scrolls `scroll` until the control is fully
/// in view while `focus` holds keyboard focus, so Tab never lands on a
/// control out of sight.
pub(super) fn reveal_layer(
    scroll: &gpui::ScrollHandle,
    focus: &gpui::FocusHandle,
) -> impl IntoElement + use<> {
    let (scroll, focus) = (scroll.clone(), focus.clone());
    gpui::canvas(
        move |bounds, window, cx| {
            if window.last_input_was_keyboard()
                && focus.contains_focused(window, cx)
                && reveal_in(&scroll, bounds)
            {
                // The scroll moved after layout, and a refresh during drawing
                // is dropped: the next frame paints the new position.
                window.on_next_frame(|window, _| window.refresh());
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .inset_0()
}

/// [`reveal_layer`] inside the Mixer sheet while a setting is expanded.
pub(super) fn reveal_when(focus: &gpui::FocusHandle, cx: &App) -> Option<impl IntoElement + use<>> {
    let scroll = &cx.try_global::<RevealScroll>()?.0;
    Some(reveal_layer(scroll, focus))
}

/// Keeps a row in view while keyboard focus is anywhere inside it.
pub(super) trait Reveal: InteractiveElement + ParentElement + Sized {
    /// Inside the Mixer sheet's expanded setting; elsewhere the row is
    /// unchanged.
    fn reveal_focus(self, id: impl Into<ElementId>, cx: &App) -> Self {
        match cx.try_global::<RevealScroll>() {
            Some(reveal) => {
                let scroll = reveal.0.clone();
                self.reveal_focus_in(&scroll, id, cx)
            }
            None => self,
        }
    }

    /// Inside the container that `scroll` tracks.
    fn reveal_focus_in(
        self,
        scroll: &gpui::ScrollHandle,
        id: impl Into<ElementId>,
        cx: &App,
    ) -> Self {
        let focus = REVEAL_ROWS.with_borrow_mut(|rows| {
            rows.entry(id.into())
                .or_insert_with(|| cx.focus_handle())
                .clone()
        });
        self.track_focus(&focus).child(reveal_layer(scroll, &focus))
    }
}

impl<E: InteractiveElement + ParentElement + Sized> Reveal for E {}

/// Scrolls `scroll` the least distance that shows `bounds`, painted at its
/// current offset, with a margin, and reports whether it moved; a control
/// taller than the view shows its top.
fn reveal_in(scroll: &gpui::ScrollHandle, bounds: gpui::Bounds<gpui::Pixels>) -> bool {
    let view = scroll.bounds();
    let margin = px(16.0);
    let (top, bottom) = (bounds.top() - margin, bounds.bottom() + margin);
    let shift = if top < view.top() {
        view.top() - top
    } else if bottom > view.bottom() {
        (view.bottom() - bottom).max(view.top() - top)
    } else {
        return false;
    };
    let mut offset = scroll.offset();
    let next = (offset.y + shift).clamp(-scroll.max_offset().y, px(0.0));
    if next == offset.y {
        return false;
    }
    offset.y = next;
    scroll.set_offset(offset);
    true
}
