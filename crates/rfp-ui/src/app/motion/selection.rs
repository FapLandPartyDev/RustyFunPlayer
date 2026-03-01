//! Compact per-axis settings dropdowns shared by the motion popups.

use crate::app::theme::colors;
use crate::app::widgets::Reveal;
use crate::app::widgets::field_label;
use gpui::{
    App, IntoElement, PathBuilder, SharedString, WeakEntity, canvas, div, point, prelude::*, px,
    rgb, svg,
};
use gpui_component::{
    button::{Button, ButtonVariants},
    menu::{DropdownMenu, PopupMenuItem},
};
use rfp_adapters::playback::PlaybackAction;
use rfp_core::{axis::AxisId, playback::AxisControl};

use super::Player;
use crate::i18n::tr;

pub(super) struct Selection<A = AxisControl> {
    pub(super) id: &'static str,
    pub(super) label: SharedString,
    pub(super) value: SharedString,
    pub(super) choices: Vec<Choice<A>>,
    pub(super) clear: Option<A>,
}

pub(super) struct Choice<A = AxisControl> {
    pub(super) name: SharedString,
    pub(super) action: A,
    pub(super) checked: bool,
    pub(super) disabled: bool,
}

pub(super) fn selection_row(
    axis: AxisId,
    owner: &WeakEntity<Player>,
    selection: Selection,
    cx: &App,
) -> gpui::Div {
    selection_row_with(axis, owner, selection, set, cx)
}

pub(super) fn selection_row_with<A: Clone + 'static>(
    axis: AxisId,
    owner: &WeakEntity<Player>,
    selection: Selection<A>,
    dispatch: fn(&WeakEntity<Player>, AxisId, A, &mut App),
    cx: &App,
) -> gpui::Div {
    let material = crate::app::ui::Interface::modern(cx);
    div()
        .flex()
        .gap(px(if material { 16.0 } else { 10.0 }))
        .items_center()
        .h(px(if material { 48.0 } else { 28.0 }))
        .when(material, |row| row.justify_between())
        .child(field_label(selection.label.clone(), cx))
        // One control column on every sheet page.
        .child(
            selection_field_with(axis, owner, selection, dispatch, cx)
                .when(material, |field| field.flex_none().w(px(168.0))),
        )
}

pub(super) fn selection_field(
    axis: AxisId,
    owner: &WeakEntity<Player>,
    selection: Selection,
    cx: &App,
) -> gpui::Div {
    selection_field_with(axis, owner, selection, set, cx)
}

pub(super) fn selection_field_with<A: Clone + 'static>(
    axis: AxisId,
    owner: &WeakEntity<Player>,
    selection: Selection<A>,
    dispatch: fn(&WeakEntity<Player>, AxisId, A, &mut App),
    cx: &App,
) -> gpui::Div {
    let dropdown_owner = owner.clone();
    let clear_owner = owner.clone();
    let label = SharedString::from(selection.label.trim_end_matches([':', '：']).to_owned());
    let text = tr();
    // The mixer style draws an outlined menu field instead of an underline.
    let outline = crate::app::ui::Interface::modern(cx)
        .then(|| crate::app::ui::style::Style::get(cx).scheme.outline.hsla());
    let shown = if outline.is_some() && selection.value.is_empty() {
        SharedString::from(text.msg_common_none())
    } else {
        selection.value.clone()
    };
    let clear_offset = if outline.is_some() { 30.0 } else { 9.0 };
    div()
        .reveal_focus(gpui::ElementId::from(selection.id), cx)
        .relative()
        .flex()
        .flex_1()
        .min_w_0()
        .map(|field| match outline {
            Some(outline) => field
                .h(px(40.0))
                .px(px(12.0))
                .items_center()
                .rounded(px(4.0))
                .border_1()
                .border_color(outline),
            None => field.border_b_1().border_color(rgb(colors::GREY_600)),
        })
        .child(
            div().flex_1().min_w_0().child(
                Button::new(selection.id)
                    .accessibility_label(if selection.value.is_empty() {
                        label.clone()
                    } else {
                        SharedString::from(
                            text.msg_motion_selection_accessible(&label, &selection.value),
                        )
                    })
                    .ghost()
                    .h(px(22.0))
                    .w_full()
                    .rounded_none()
                    .px_0()
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .items_center()
                            .justify_between()
                            .when(outline.is_some(), |value| value.text_size(px(14.0)))
                            .child(shown)
                            .map(|value| match outline {
                                Some(_) => value.child(
                                    gpui_component::Icon::new(
                                        gpui_component::IconName::ChevronDown,
                                    )
                                    .size(px(16.0)),
                                ),
                                None => value.child(dropdown_arrow()),
                            }),
                    )
                    .accessibility_click_action(gpui_base::actions::Confirm { secondary: false })
                    .dropdown_menu(move |mut menu, _, _| {
                        for choice in &selection.choices {
                            let owner = dropdown_owner.clone();
                            let action = choice.action.clone();
                            menu = menu.item(
                                PopupMenuItem::new(choice.name.clone())
                                    .checked(choice.checked)
                                    .disabled(choice.disabled)
                                    .on_click(move |_, _, cx| {
                                        dispatch(&owner, axis, action.clone(), cx);
                                    }),
                            );
                        }
                        menu
                    }),
            ),
        )
        .when_some(selection.clear, |row, action| {
            row.child(
                div()
                    .absolute()
                    .right(px(clear_offset))
                    .top_0()
                    .bottom_0()
                    .flex()
                    .items_center()
                    // The menu trigger opens on mouse down. Stop hit
                    // testing behind the separate clear button.
                    .occlude()
                    .child(
                        Button::new((gpui::ElementId::from(selection.id), "clear"))
                            .ghost()
                            .size(px(22.0))
                            .px_0()
                            .rounded_none()
                            .child(
                                div()
                                    .size(px(13.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded_full()
                                    .bg(rgb(0x666666))
                                    .child(
                                        svg()
                                            .path("rfp/close.svg")
                                            .size(px(10.0))
                                            .text_color(rgb(colors::WHITE)),
                                    ),
                            )
                            .tooltip(text.msg_motion_selection_clear(&label))
                            .accessibility_label(text.msg_motion_selection_clear(&label))
                            .on_click(move |_, _, cx| {
                                dispatch(&clear_owner, axis, action.clone(), cx)
                            }),
                    ),
            )
        })
}

fn dropdown_arrow() -> impl IntoElement {
    canvas(
        |_, _, _| {},
        |bounds, (), window, _| {
            let center = bounds.center();
            let mut path = PathBuilder::fill();
            path.move_to(center + point(px(-4.0), px(-1.5)));
            path.line_to(center + point(px(4.0), px(-1.5)));
            path.line_to(center + point(px(0.0), px(2.5)));
            path.close();
            if let Ok(triangle) = path.build() {
                window.paint_path(triangle, rgb(colors::GREY_600));
            }
        },
    )
    .w(px(10.0))
    .h(px(12.0))
}

pub(super) fn set(owner: &WeakEntity<Player>, axis: AxisId, control: AxisControl, cx: &mut App) {
    let _ = owner.update(cx, |player, cx| {
        player.playback_command(PlaybackAction::AxisControl { axis, control }, cx);
    });
}
