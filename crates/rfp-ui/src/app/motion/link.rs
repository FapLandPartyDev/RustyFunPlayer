//! Link an axis to another axis's script and control its repository precedence.

use crate::app::theme::Palette;
use crate::app::widgets::Reveal;
use gpui::{App, Context, FontWeight, IntoElement, WeakEntity, div, prelude::*, px, rgb};
use gpui_base::CheckboxState;
use gpui_component::{
    Icon, Sizable,
    button::{Button, ButtonVariants},
    menu::{DropdownMenu, PopupMenuItem},
    popover::Popover,
};
use rfp_adapters::playback::PlaybackAction;
use rfp_core::{axis::AxisId, playback::ScriptLinkChange};

use crate::{
    app::{
        AxisScript, Player,
        widgets::{
            field_label, help_badge, material_checkbox, popup_toolbar_button, toolbar_button,
        },
    },
    i18n::tr,
};

pub(super) fn trigger(
    axis: &AxisScript,
    custom: Option<Button>,
    cx: &Context<Player>,
) -> impl IntoElement {
    let id = axis.id;
    let active = axis.settings.link_axis.is_some() || axis.settings.link_axis_has_priority;
    let player = cx.entity().downgrade();
    Popover::new("axis-script-link")
        .appearance(false)
        .trigger(custom.unwrap_or_else(|| {
            popup_toolbar_button(
                "axis-script-link-trigger",
                Icon::default()
                    .path("rfp/link-variant.svg")
                    .text_color(rgb(if active { 0x008c1a } else { 0x718792 })),
                20.0,
            )
            .tooltip(tr().msg_motion_link_script())
            .accessibility_label(tr().msg_motion_link_script())
        }))
        .content(move |_, _, cx| panel(&player, id, cx))
}

fn update_link(player: &WeakEntity<Player>, axis: AxisId, change: ScriptLinkChange, cx: &mut App) {
    let _ = player.update(cx, |player, cx| {
        let preferred = player.preferred_link_script(axis);
        player.playback_command(
            PlaybackAction::ConfigureScriptLink {
                axis,
                change,
                preferred,
            },
            cx,
        );
    });
}

pub(super) fn panel(player: &WeakEntity<Player>, axis: AxisId, cx: &App) -> gpui::Div {
    let surface = div()
        .w(px(128.0))
        .p(px(10.0))
        .flex()
        .flex_col()
        .gap(px(10.0))
        .bg(Palette::get(cx).panel())
        .rounded(px(3.0))
        .shadow_md()
        .text_size(px(13.0))
        .font_weight(FontWeight::NORMAL)
        .text_color(Palette::get(cx).tone(0x333333, 0xf1f1f1))
        .line_height(px(15.0));
    let Some(view) = player.upgrade() else {
        return surface;
    };
    let model = view.read(cx);
    let Some(settings) = model
        .axes
        .iter()
        .find(|item| item.id == axis)
        .map(|item| &item.settings)
    else {
        return surface;
    };
    let candidates: Vec<_> = model.axes.iter().map(|axis| axis.id).collect();
    let target = settings.link_axis;
    let selection_owner = player.clone();
    let clear_owner = player.clone();
    let priority_owner = player.clone();
    let material = crate::app::ui::Interface::modern(cx);
    let text = tr();
    surface
        .when(material, |surface| {
            let owner = player.clone();
            let mut choices = vec![super::selection::Choice {
                name: text.msg_common_none().into(),
                action: ScriptLinkChange::Target(None),
                checked: target.is_none(),
                disabled: false,
            }];
            choices.extend(
                candidates
                    .iter()
                    .map(|&candidate| super::selection::Choice {
                        name: candidate.to_string().into(),
                        action: ScriptLinkChange::Target(Some(candidate)),
                        checked: target == Some(candidate),
                        disabled: candidate == axis,
                    }),
            );
            surface.child(super::selection::selection_row_with(
                axis,
                &owner,
                super::selection::Selection {
                    id: "axis-link-target",
                    label: text.msg_motion_link_target().into(),
                    value: target
                        .map(|axis| axis.to_string())
                        .unwrap_or_default()
                        .into(),
                    choices,
                    clear: None,
                },
                update_link,
                cx,
            ))
        })
        .when(!material, |surface| {
            surface.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(field_label(text.msg_motion_link_target(), cx))
                    .child(
                        Button::new("axis-link-target")
                            .small()
                            .ghost()
                            .border_b_1()
                            .border_color(rgb(0xa0a0a0))
                            .rounded_none()
                            .h(px(22.0))
                            .w(px(50.0))
                            .label(target.map(|axis| axis.to_string()).unwrap_or_default())
                            .accessibility_label(text.msg_motion_link_target_accessible())
                            .dropdown_menu(move |menu, _, _| {
                                candidates.iter().copied().fold(menu, |menu, target| {
                                    let player = selection_owner.clone();
                                    menu.item(PopupMenuItem::new(target.to_string()).on_click(
                                        move |_, _, cx| {
                                            update_link(
                                                &player,
                                                axis,
                                                ScriptLinkChange::Target(Some(target)),
                                                cx,
                                            );
                                        },
                                    ))
                                })
                            }),
                    )
                    .when(target.is_some(), |row| {
                        row.child(
                            toolbar_button(
                                "clear-axis-link-target",
                                Icon::default().path("rfp/close.svg"),
                                13.0,
                            )
                            .size(px(16.0))
                            .tooltip(tr().msg_motion_link_clear_target())
                            .on_click(move |_, _, cx| {
                                update_link(&clear_owner, axis, ScriptLinkChange::Target(None), cx);
                            }),
                        )
                    }),
            )
        })
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(5.0))
                .child(
                    material_checkbox(cx, "axis-link-priority", settings.link_axis_has_priority)
                        .accessibility_label(text.msg_motion_link_priority())
                        .child(text.msg_motion_link_priority())
                        .on_change(move |value, _, _, cx| {
                            update_link(
                                &priority_owner,
                                axis,
                                ScriptLinkChange::Priority(value == CheckboxState::Checked),
                                cx,
                            );
                        }),
                )
                .child(help_badge(
                    cx,
                    "axis-link-priority-help",
                    text.msg_motion_link_priority_help(),
                ))
                .reveal_focus("reveal-link-priority", cx),
        )
}
