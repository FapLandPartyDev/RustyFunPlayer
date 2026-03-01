use crate::app::widgets::Reveal;
use gpui::{Context, FontWeight, IntoElement, WeakEntity, div, prelude::*, px};
use gpui_component::{Disableable, Icon, Sizable, button::Button, popover::Popover};
use rfp_core::{
    axis::AxisId,
    playback::{AxisControl, BypassTarget},
};

use super::{Player, popup_toolbar_button, selection, toggle_switch};
use crate::app::{
    AxisScript,
    theme::Palette,
    widgets::{field_label, heading_features},
};
use crate::i18n::tr;

pub(super) fn trigger(
    axis: &AxisScript,
    custom: Option<Button>,
    cx: &Context<Player>,
) -> impl IntoElement {
    let id = axis.id;
    let owner = cx.entity().downgrade();
    let palette = Palette::get(cx);
    let color: gpui::Hsla = if BypassTarget::All.enabled(&axis.settings) {
        palette.tone(0xd43b47, 0xff4f52).into()
    } else {
        palette.mid
    };
    Popover::new("axis-bypass")
        .appearance(false)
        .trigger(custom.unwrap_or_else(|| {
            popup_toolbar_button(
                "axis-bypass-trigger",
                Icon::default()
                    .path("rfp/motion-pause-outline.svg")
                    .text_color(color),
                21.0,
            )
            .accessibility_label(tr().msg_motion_bypass())
            .tooltip(tr().msg_motion_bypass())
        }))
        .content(move |_, _, cx| body(&owner, id, cx))
}

pub(super) fn body<T: 'static>(
    owner: &WeakEntity<Player>,
    id: AxisId,
    cx: &mut Context<T>,
) -> gpui::Div {
    let material = crate::app::ui::Interface::modern(cx);
    let palette = Palette::get(cx);
    let panel = div()
        .w(px(186.0))
        .p(px(10.0))
        .flex()
        .flex_col()
        .bg(palette.panel())
        .rounded(px(3.0))
        .shadow_md()
        .text_size(px(13.0))
        .font_weight(FontWeight::NORMAL)
        .text_color(palette.tone(0x333333, 0xf1f1f1));
    let Some(player) = owner.upgrade() else {
        return panel;
    };
    let Some(axis) = player.read(cx).axes.iter().find(|axis| axis.id == id) else {
        return panel;
    };
    let settings = axis.settings.clone();
    let text = tr();
    let all = |enabled| {
        let owner = owner.clone();
        move |_: &gpui::ClickEvent, _: &mut gpui::Window, cx: &mut gpui::App| {
            selection::set(
                &owner,
                id,
                AxisControl::SetBypass(BypassTarget::All, enabled),
                cx,
            );
        }
    };
    panel
        .child(
            div()
                .flex()
                .gap(px(10.0))
                .mb(px(15.0))
                .child(
                    Button::new("bypass-all")
                        .small()
                        .flex_1()
                        .label(text.msg_motion_bypass_all())
                        .when(material, |button| {
                            button
                                .h(px(40.0))
                                .min_w_0()
                                .flex_basis(px(0.0))
                                .rounded_full()
                                .icon(Icon::default().path("rfp/motion-pause-outline.svg"))
                        })
                        .on_click(all(true)),
                )
                .child(
                    Button::new("bypass-none")
                        .small()
                        .when(!material, |button| button.w(px(32.0)).px_0())
                        .icon(
                            Icon::default()
                                .path("rfp/toggle-switch-off-outline.svg")
                                .size(px(20.0)),
                        )
                        .tooltip(text.msg_motion_bypass_disable_all())
                        .accessibility_label(text.msg_motion_bypass_disable_all_accessible())
                        .when(material, |button| {
                            button
                                .h(px(40.0))
                                .flex_1()
                                .min_w_0()
                                .flex_basis(px(0.0))
                                .rounded_full()
                                .label(text.msg_motion_bypass_clear_all())
                        })
                        .disabled(!BypassTarget::All.enabled(&settings))
                        .on_click(all(false)),
                )
                .reveal_focus("reveal-bypass-all", cx),
        )
        // The mixer's page title already says Bypass.
        .when(!material, |panel| {
            panel.child(
                div()
                    .font_weight(FontWeight::BOLD)
                    .font_features(heading_features(cx))
                    .child(field_label(text.msg_motion_bypass_label(), cx)),
            )
        })
        .children(
            [
                (
                    "Script",
                    text.msg_motion_bypass_script(),
                    text.msg_motion_bypass_script_label(),
                    BypassTarget::Script,
                ),
                (
                    "Motion provider",
                    text.msg_motion_bypass_motion_provider(),
                    text.msg_motion_bypass_motion_provider_label(),
                    BypassTarget::MotionProvider,
                ),
                (
                    "Custom transition",
                    text.msg_motion_bypass_transition(),
                    text.msg_motion_bypass_transition_label(),
                    BypassTarget::Transition,
                ),
            ]
            .map(|(key, name, label, target)| {
                let owner = owner.clone();
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .h(px(if material { 48.0 } else { 25.0 }))
                    .child(if crate::app::ui::Interface::modern(cx) {
                        name.clone()
                    } else {
                        label
                    })
                    .child(
                        toggle_switch(cx, key, name, target.enabled(&settings)).on_change(
                            move |checked, _, _, cx| {
                                selection::set(
                                    &owner,
                                    id,
                                    AxisControl::SetBypass(target, checked),
                                    cx,
                                );
                            },
                        ),
                    )
                    .reveal_focus(
                        gpui::ElementId::Name(format!("reveal-bypass-{key}").into()),
                        cx,
                    )
            }),
        )
}
