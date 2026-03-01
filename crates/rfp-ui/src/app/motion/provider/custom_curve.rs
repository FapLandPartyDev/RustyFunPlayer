use crate::app::widgets::Reveal;
use crate::app::widgets::field_label;
use gpui::{App, WeakEntity, div, prelude::*, px};
use gpui_base::CheckboxState;
use gpui_component::{
    Icon,
    button::{Button, ButtonVariants},
};
use rfp_adapters::playback::PlaybackAction;
use rfp_core::{
    axis::AxisId,
    math::Interpolation,
    playback::providers::{CurveParameters, ProviderEdit},
};

use crate::app::{
    Player,
    motion::{
        interpolation::{MODES, display_name},
        selection::{Choice, Selection, selection_row_with},
    },
    theme::Palette,
    widgets::material_checkbox,
};

use super::details::dispatch;
use crate::i18n::tr;

pub(super) fn interpolation(
    owner: &WeakEntity<Player>,
    axis: AxisId,
    mode: Interpolation,
    cx: &App,
) -> gpui::Div {
    let material = crate::app::ui::Interface::modern(cx);
    selection_row_with(
        axis,
        owner,
        Selection {
            id: "curve-interpolation",
            label: tr().msg_motion_interpolation_label().into(),
            value: display_name(mode, material).into(),
            choices: MODES
                .into_iter()
                .map(|interpolation| Choice {
                    name: display_name(interpolation, material).into(),
                    action: ProviderEdit::CurveInterpolation(interpolation),
                    checked: interpolation == mode,
                    disabled: false,
                })
                .collect(),
            clear: None,
        },
        dispatch,
        cx,
    )
}

pub(super) fn toggles(
    owner: &WeakEntity<Player>,
    axis: AxisId,
    parameters: CurveParameters,
    cx: &App,
) -> gpui::Div {
    let loop_owner = owner.clone();
    let sync_owner = owner.clone();
    let reset_owner = owner.clone();
    let palette = Palette::get(cx);
    let text = tr();
    if crate::app::ui::Interface::modern(cx) {
        let row = |label: String| {
            div()
                .flex()
                .items_center()
                .gap(px(16.0))
                .h(px(48.0))
                .child(div().flex_1().child(label))
        };
        let restart = Button::new("curve-reset")
            .ghost()
            .size(px(40.0))
            .rounded_full()
            .icon(Icon::default().path("rfp/replay.svg").size(px(20.0)))
            .tooltip(text.msg_motion_curve_restart())
            .accessibility_label(text.msg_motion_curve_restart())
            .on_click(move |_, _, cx| {
                let _ = reset_owner.update(cx, |player, cx| {
                    player.playback_command(
                        PlaybackAction::ResetMotionCurve { axis, sync: false },
                        cx,
                    );
                });
            });
        return div()
            .flex()
            .flex_col()
            .child(
                row(text.msg_motion_curve_loop())
                    .child(restart)
                    .child(
                        crate::app::widgets::toggle_switch(
                            cx,
                            "curve-loop",
                            text.msg_motion_curve_loop(),
                            parameters.looping,
                        )
                        .on_change(move |checked, _, _, cx| {
                            dispatch(
                                &loop_owner,
                                axis,
                                ProviderEdit::CurveLooping(Some(checked)),
                                cx,
                            );
                        }),
                    )
                    .reveal_focus("reveal-curve-loop", cx),
            )
            .when(!parameters.looping, |rows| {
                rows.child(
                    row(text.msg_motion_curve_sync_on_end())
                        .child(
                            crate::app::widgets::toggle_switch(
                                cx,
                                "curve-sync-on-end",
                                text.msg_motion_curve_sync_on_end(),
                                parameters.sync_on_end,
                            )
                            .on_change(move |checked, _, _, cx| {
                                dispatch(
                                    &sync_owner,
                                    axis,
                                    ProviderEdit::CurveSyncOnEnd(checked),
                                    cx,
                                );
                            }),
                        )
                        .reveal_focus("reveal-curve-sync", cx),
                )
            });
    }
    div()
        .flex()
        .items_center()
        .gap(px(10.0))
        .mb(px(7.0))
        .h(px(24.0))
        .child(field_label(text.msg_motion_curve_loop_label(), cx))
        .child(
            material_checkbox(cx, "curve-loop", parameters.looping)
                .accessibility_label(text.msg_motion_curve_loop())
                .on_change(move |checked, _, _, cx| {
                    dispatch(
                        &loop_owner,
                        axis,
                        ProviderEdit::CurveLooping(Some(checked == CheckboxState::Checked)),
                        cx,
                    );
                }),
        )
        .child(
            Button::new("curve-reset")
                .ghost()
                .p_0()
                .size(px(20.0))
                .rounded_full()
                .bg(palette.mid.opacity(0.20))
                .icon(Icon::default().path("rfp/refresh.svg").size(px(16.0)))
                .tooltip(text.msg_common_reset())
                .accessibility_label(text.msg_motion_curve_reset())
                .on_click(move |_, _, cx| {
                    let _ = reset_owner.update(cx, |player, cx| {
                        player.playback_command(
                            PlaybackAction::ResetMotionCurve { axis, sync: false },
                            cx,
                        );
                    });
                }),
        )
        .when(!parameters.looping, |row| {
            row.child(div().flex_1())
                .child(field_label(text.msg_motion_curve_sync_on_end_label(), cx))
                .child(
                    material_checkbox(cx, "curve-sync-on-end", parameters.sync_on_end)
                        .accessibility_label(text.msg_motion_curve_sync_on_end())
                        .on_change(move |checked, _, _, cx| {
                            dispatch(
                                &sync_owner,
                                axis,
                                ProviderEdit::CurveSyncOnEnd(checked == CheckboxState::Checked),
                                cx,
                            );
                        }),
                )
        })
}
