use crate::app::widgets::Reveal;
use crate::app::widgets::heading_features;
use gpui::{
    App, Context, Entity, FontWeight, IntoElement, SharedString, WeakEntity, Window, div,
    prelude::*, px,
};
use gpui_component::{
    Icon,
    button::{Button, ButtonVariants},
    input::InputState,
    popover::Popover,
    slider::SliderState,
};
use rfp_core::{
    axis::AxisId,
    playback::{
        AxisControl, AxisSettings,
        providers::{ProviderBank, ProviderKind},
    },
};

use super::{
    NumericKind, Player, motion_slider, numeric_input, popup_state, popup_toolbar_button,
    selection::{Choice, Selection, selection_field, selection_row, set},
    toggle_switch,
};
use crate::{
    app::{
        AxisScript,
        theme::Palette,
        widgets::{help_badge, motion::Disclosure},
    },
    i18n::tr,
};

mod curve_plot;
pub(in crate::app) use curve_plot::{CurvePlot, render as render_curve};
mod custom_curve;
mod details;
mod looping_script;
mod preview;

/// The shown name of a motion provider saved by its English `name`.
pub(in crate::app) fn display_name(name: &str) -> String {
    let text = tr();
    match ProviderKind::from_name(name) {
        Some(ProviderKind::CustomCurve) => text.msg_motion_provider_custom_curve(),
        Some(ProviderKind::LoopingScript) => text.msg_motion_provider_looping_script(),
        Some(ProviderKind::Pattern) => text.msg_motion_provider_pattern(),
        Some(ProviderKind::Random) => text.msg_motion_provider_random(),
        None => name.to_owned(),
    }
}

pub(super) fn trigger(
    axis: &AxisScript,
    custom: Option<Button>,
    cx: &Context<Player>,
) -> impl IntoElement {
    let id = axis.id;
    let owner = cx.entity().downgrade();
    let palette = Palette::get(cx);
    let color: gpui::Hsla = if axis.settings.selected_motion_provider.is_some() {
        palette.tone(0x008c1a, 0x6ecc52).into()
    } else {
        palette.mid
    };
    Popover::new("axis-provider")
        .appearance(false)
        .trigger(custom.unwrap_or_else(|| {
            popup_toolbar_button(
                "axis-provider-trigger",
                Icon::default().path("rfp/motion.svg").text_color(color),
                20.0,
            )
            .accessibility_label(tr().msg_motion_provider())
            .tooltip(tr().msg_motion_provider_tooltip())
        }))
        .content(move |_, window, cx| {
            div()
                .id("motion-provider-scroll")
                .max_h((window.viewport_size().height - px(12.0)).max(px(80.0)))
                .overflow_y_scroll()
                .child(body(&owner, id, window, cx))
        })
}

pub(super) fn body<T: 'static>(
    owner: &WeakEntity<Player>,
    id: AxisId,
    window: &mut Window,
    cx: &mut Context<T>,
) -> gpui::Div {
    let palette = Palette::get(cx);
    let panel = div()
        .w(px(256.0))
        .p(px(10.0))
        .flex()
        .flex_col()
        .gap(px(8.0))
        .bg(palette.panel())
        .rounded(px(3.0))
        .shadow_md()
        .text_size(px(13.0))
        .font_weight(FontWeight::NORMAL)
        .text_color(palette.tone(0x333333, 0xf1f1f1));
    let Some(player) = owner.upgrade() else {
        return panel;
    };
    let text = tr();
    let (card, disclosure) = expander(
        "provider-common",
        text.msg_motion_provider_common_settings(),
        window,
        cx,
    );
    let axes = &player.read(cx).axes;
    let Some(index) = axes.iter().position(|axis| axis.id == id) else {
        return panel;
    };
    let axis = &axes[index];
    let selected = axis.settings.selected_motion_provider.as_deref();
    let choices = ProviderBank::NAMES
        .into_iter()
        .map(|name| Choice {
            name: display_name(name).into(),
            action: AxisControl::SelectMotionProvider(Some(name.into())),
            checked: selected == Some(name),
            disabled: false,
        })
        .collect();
    let selector = selection_row(
        id,
        owner,
        Selection {
            id: "motion-provider",
            label: text.msg_motion_provider_label().into(),
            value: SharedString::from(selected.map(display_name).unwrap_or_default()),
            choices,
            clear: selected.map(|_| AxisControl::SelectMotionProvider(None)),
        },
        cx,
    );
    let kind = selected.and_then(ProviderKind::from_name);
    let configuration = axis.provider_configuration;
    let controls = disclosure.body(|| {
        let axes = &player.read(cx).axes;
        let axis = &axes[index];
        let input = axis.settings.update_motion_provider_with_axis;
        let moving_axis = selection_field(
            id,
            owner,
            Selection {
                id: "moving-axis",
                label: tr().msg_motion_provider_input_axis().into(),
                value: input
                    .map(|axis| axis.to_string())
                    .unwrap_or_default()
                    .into(),
                choices: axes
                    .iter()
                    .map(|axis| Choice {
                        name: axis.id.to_string().into(),
                        action: AxisControl::MotionProviderInput(Some(axis.id)),
                        checked: input == Some(axis.id),
                        disabled: id == axis.id,
                    })
                    .collect(),
                clear: input.map(|_| AxisControl::MotionProviderInput(None)),
            },
            cx,
        );
        let settings = axis.settings.clone();
        let motion = CommonInputs {
            blend: axis.motion.blend.clone(),
            gap: axis.motion.fields[NumericKind::ProviderMinimumGap as usize]
                .input
                .clone(),
        };
        common_settings(owner, id, &settings, motion, moving_axis, window, cx)
    });
    panel
        .child(selector)
        .child(card.children(controls))
        .children(kind.map(|kind| details::panel(owner, id, kind, configuration, window, cx)))
}

fn expander<T: 'static>(
    id: &'static str,
    label: String,
    window: &mut Window,
    cx: &mut Context<T>,
) -> (gpui::Div, Disclosure) {
    let expanded = window.use_keyed_state(id, cx, |_, _| false);
    let open = *expanded.read(cx);
    let disclosure = Disclosure::new((gpui::ElementId::from(id), "motion"), open, window, cx);
    let palette = Palette::get(cx);
    // Material shows a section header with a chevron instead of a raised box.
    let material = crate::app::ui::Interface::modern(cx);
    let header = crate::app::ui::style::Style::get(cx).scheme.primary.hsla();
    let card = div()
        .flex()
        .flex_col()
        .when(!material, |card| {
            card.rounded(px(3.0))
                .border_1()
                .border_color(palette.mid.opacity(0.15))
                .bg(palette.panel())
                .shadow_sm()
        })
        .child(
            Button::new((gpui::ElementId::from(id), "trigger"))
                .ghost()
                .w_full()
                .h(px(if material { 40.0 } else { 24.0 }))
                .px(px(8.0))
                .child(
                    div()
                        .w_full()
                        .flex()
                        .items_center()
                        .justify_between()
                        .text_size(px(if material { 14.0 } else { 12.0 }))
                        .when(material, |title| title.text_color(header))
                        .font_weight(if material {
                            FontWeight::MEDIUM
                        } else {
                            FontWeight::BOLD
                        })
                        .font_features(heading_features(cx))
                        .child(label.clone())
                        .child(disclosure.icon().size(px(14.0))),
                )
                .accessibility_label(label)
                .on_click(move |_, window, cx| {
                    expanded.update(cx, |open, cx| {
                        *open = !*open;
                        cx.notify();
                    });
                    window.refresh();
                }),
        )
        .reveal_focus(
            gpui::ElementId::Name(format!("reveal-expander-{id}").into()),
            cx,
        );
    (card, disclosure)
}

struct CommonInputs {
    blend: Entity<SliderState>,
    gap: Entity<InputState>,
}

fn common_settings<T: 'static>(
    owner: &WeakEntity<Player>,
    id: AxisId,
    settings: &AxisSettings,
    inputs: CommonInputs,
    moving_axis: gpui::Div,
    window: &mut Window,
    cx: &mut Context<T>,
) -> gpui::Div {
    let palette = Palette::get(cx);
    let blend = settings.motion_provider_blend;
    let features = heading_features(cx);
    let material = crate::app::ui::Interface::modern(cx);
    let section = |label: String| {
        div()
            .text_size(px(12.0))
            .font_weight(FontWeight::BOLD)
            .font_features(features.clone())
            .child(if material {
                label
                    .trim_end_matches("...")
                    .trim_end_matches('…')
                    .to_owned()
            } else {
                label
            })
    };
    let text = tr();
    let separator = || div().my(px(5.0)).h(px(1.0)).bg(palette.mid.opacity(0.2));
    let actions = popup_state("motion-provider-actions", owner, id, window, cx);
    let gap = numeric_input(
        actions,
        NumericKind::ProviderMinimumGap,
        &inputs.gap,
        window,
        cx,
    )
    .flex_none()
    .w(px(if material { 168.0 } else { 72.0 }));
    let track = motion_slider(
        &inputs.blend,
        text.msg_motion_provider_blend().into(),
        window,
        cx,
    );
    let blend_help = text.msg_motion_provider_blend_help();
    let script_share = text.percent((1.0 - blend) * 100.0, 0);
    let provider_share = text.percent(blend * 100.0, 0);
    if material {
        // One 48 px row per control, as on the other sheet pages.
        let scheme = crate::app::ui::style::Style::get(cx).scheme;
        let row = |label: SharedString| {
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(16.0))
                .h(px(48.0))
                .child(div().flex_1().min_w_0().child(label))
        };
        let subheader = |text: String| {
            div()
                .pt(px(12.0))
                .pb(px(4.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(scheme.primary.hsla())
                .child(text)
        };
        return div()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .h(px(40.0))
                    .child(text.msg_motion_provider_blend())
                    .child(help_badge(cx, "provider-blend-help", blend_help)),
            )
            .child(track)
            .child(
                div()
                    .flex()
                    .justify_between()
                    .text_color(scheme.on_surface_variant.hsla())
                    .child(text.msg_motion_provider_blend_script(script_share))
                    .child(text.msg_motion_provider_blend_provider(provider_share)),
            )
            .child(subheader(text.msg_motion_provider_gaps()))
            .child(
                row(text.msg_motion_provider_fill_script_gaps().into()).child(switch(
                    cx,
                    owner,
                    id,
                    "Fill script gaps",
                    text.msg_motion_provider_fill_script_gaps(),
                    settings.motion_provider_fill_gaps,
                    AxisControl::MotionProviderFillGaps,
                )),
            )
            .child(row(text.msg_motion_provider_minimum_gap().into()).child(gap))
            .when_some(settings.update_motion_provider_with_axis, |panel, input| {
                panel.child(
                    row(text
                        .msg_motion_provider_match_axis_speed(input.to_string())
                        .into())
                    .child(switch(
                        cx,
                        owner,
                        id,
                        "Match speed",
                        text.msg_motion_provider_match_speed(),
                        settings.motion_provider_speed_limit_with_axis,
                        AxisControl::MotionProviderMatchSpeed,
                    )),
                )
            })
            .child(subheader(text.msg_motion_provider_update_when()))
            .child(
                row(text.msg_motion_provider_media_paused().into()).child(switch(
                    cx,
                    owner,
                    id,
                    "Media is paused",
                    text.msg_motion_provider_media_paused(),
                    settings.update_motion_provider_when_paused,
                    AxisControl::MotionProviderWhenPaused,
                )),
            )
            .child(
                row(text
                    .msg_motion_provider_axis_without_script(id.to_string())
                    .into())
                .child(switch(
                    cx,
                    owner,
                    id,
                    "Axis has no script",
                    text.msg_motion_provider_without_script(),
                    settings.update_motion_provider_without_script,
                    AxisControl::MotionProviderWithoutScript,
                )),
            )
            .child(
                row(text.msg_motion_provider_axis_moves().into())
                    .child(div().w(px(168.0)).flex_none().child(moving_axis)),
            );
    }
    div()
        .p(px(10.0))
        .flex()
        .flex_col()
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(5.0))
                .child(section(text.msg_motion_provider_blend()))
                .child(help_badge(cx, "provider-blend-help", blend_help)),
        )
        .child(track)
        .child(
            div()
                .flex()
                .justify_between()
                .child(text.msg_motion_provider_blend_script_classic(script_share))
                .child(
                    div()
                        .w(px(90.0))
                        .child(text.msg_motion_provider_blend_provider_classic(provider_share)),
                ),
        )
        .child(separator())
        .child(
            div()
                .h(px(20.0))
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(section(text.msg_motion_provider_gap_fill()))
                .child(switch(
                    cx,
                    owner,
                    id,
                    "Gap fill",
                    text.msg_motion_provider_gap_fill(),
                    settings.motion_provider_fill_gaps,
                    AxisControl::MotionProviderFillGaps,
                )),
        )
        .child(
            div()
                .h(px(28.0))
                .flex()
                .items_center()
                .gap(px(5.0))
                // The gap field sits inside the sentence.
                .child(text.msg_motion_provider_fill_at_least())
                .child(gap)
                .child(text.msg_motion_provider_script_gaps(id.to_string())),
        )
        .child(separator())
        .when_some(settings.update_motion_provider_with_axis, |panel, input| {
            panel.child(
                div()
                    .h(px(21.0))
                    .mb(px(8.0))
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(text.msg_motion_provider_match_axis_speed(input.to_string()))
                    .child(switch(
                        cx,
                        owner,
                        id,
                        "Match speed",
                        text.msg_motion_provider_match_speed(),
                        settings.motion_provider_speed_limit_with_axis,
                        AxisControl::MotionProviderMatchSpeed,
                    )),
            )
        })
        .child(section(text.msg_motion_provider_update_when_classic()))
        .child(
            div()
                .mt(px(5.0))
                .h(px(22.0))
                .flex()
                .items_center()
                .justify_between()
                .child(text.msg_motion_provider_media_paused())
                .child(switch(
                    cx,
                    owner,
                    id,
                    "Media is paused",
                    text.msg_motion_provider_media_paused(),
                    settings.update_motion_provider_when_paused,
                    AxisControl::MotionProviderWhenPaused,
                )),
        )
        .child(
            div()
                .h(px(22.0))
                .flex()
                .items_center()
                .justify_between()
                .child(text.msg_motion_provider_axis_has_no_script(id.to_string()))
                .child(switch(
                    cx,
                    owner,
                    id,
                    "Axis has no script",
                    text.msg_motion_provider_without_script(),
                    settings.update_motion_provider_without_script,
                    AxisControl::MotionProviderWithoutScript,
                )),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(5.0))
                .h(px(28.0))
                .child(div().w(px(58.0)).child(moving_axis))
                // The axis field sits inside the sentence.
                .child(text.msg_motion_provider_is_moving()),
        )
}

fn switch(
    cx: &App,
    owner: &WeakEntity<Player>,
    axis: AxisId,
    key: &'static str,
    label: String,
    enabled: bool,
    control: fn(bool) -> AxisControl,
) -> impl IntoElement + use<> {
    let owner = owner.clone();
    div()
        .child(
            toggle_switch(cx, key, label, enabled)
                .on_change(move |checked, _, _, cx| set(&owner, axis, control(checked), cx)),
        )
        .reveal_focus(
            gpui::ElementId::Name(format!("reveal-switch-{key}").into()),
            cx,
        )
}
