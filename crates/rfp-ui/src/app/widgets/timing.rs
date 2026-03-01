//! Shared controls for output timing panels.

use gpui::{App, Div, Entity, Hsla, SharedString, div, prelude::*, px};
use gpui_component::{
    Disableable, Sizable,
    button::{Button, ButtonVariants},
    input::{Input, InputState},
    menu::DropdownMenu,
    slider::{Slider, SliderState},
};

use super::{help_badge, toggle_switch};
use crate::{
    app::settings::{FixedTargetSettings, TCodeUpdateMode},
    i18n::tr,
};

pub(in crate::app) fn update_rate(
    slider: &Entity<SliderState>,
    label: impl Into<SharedString>,
    color: Hsla,
    interval_ms: u32,
    (average, jitter): (i32, i32),
) -> [Div; 2] {
    let text = tr();
    [
        div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(text.msg_widget_update_rate())
            .child(
                Slider::new(slider)
                    .flex_1()
                    .accessibility_label(label)
                    .bg(color)
                    .text_color(color),
            )
            .child(text.msg_unit_hertz(text.integer(1000 / interval_ms))),
        div()
            .flex()
            .justify_between()
            .child(text.msg_widget_update_rate_average(text.integer(average)))
            .child(text.msg_widget_update_rate_jitter(text.integer(jitter))),
    ]
}

pub(in crate::app) fn polled_duration(input: &Entity<InputState>) -> Div {
    let text = tr();
    div()
        .flex()
        .items_center()
        .gap(px(6.0))
        .child(text.msg_widget_polled_duration())
        .child(
            div().w(px(78.0)).child(
                Input::new(input)
                    .small()
                    .suffix("ms")
                    .aria_label(text.msg_widget_polled_duration_accessible()),
            ),
        )
}

pub(in crate::app) fn update_mode(
    button: Button,
    mode: TCodeUpdateMode,
    disabled: bool,
    change: impl Fn(TCodeUpdateMode, &mut App) + Clone + 'static,
) -> impl gpui::IntoElement {
    button
        .small()
        .ghost()
        .label(mode.label())
        .disabled(disabled)
        .dropdown_menu(move |menu, _, _| {
            super::choice::choice_items(
                menu,
                [TCodeUpdateMode::Fixed, TCodeUpdateMode::Polled].map(|mode| (mode, mode.label())),
                |_| false,
                {
                    let change = change.clone();
                    move |mode, _, cx| change(mode, cx)
                },
            )
        })
}

#[derive(Clone, Copy)]
pub(in crate::app) enum FixedOptions {
    Serial,
    Network { show_precise_sleep: bool },
    File,
}

type SetTimingFlag = fn(&mut FixedTargetSettings, bool);

pub(in crate::app) fn fixed_options(
    cx: &App,
    options: FixedOptions,
    fixed: &FixedTargetSettings,
    change: impl Fn(SetTimingFlag, bool, &mut App) + Clone + 'static,
) -> Vec<Div> {
    let row = |label: String,
               id: &'static str,
               accessible_label: String,
               help_id: &'static str,
               help: String,
               checked,
               set: SetTimingFlag| {
        let change = change.clone();
        div()
            .flex()
            .items_center()
            .gap(px(5.0))
            .child(label)
            .child(
                toggle_switch(cx, id, accessible_label, checked)
                    .on_change(move |enabled, _, _, cx| change(set, enabled, cx)),
            )
            .child(help_badge(cx, help_id, help))
    };

    // Element IDs stay English; only the shown text is translated.
    const PRECISE_SLEEP: &str = "Precise sleep:";
    let text = tr();
    let (id, accessible_label, help_id) = match options {
        FixedOptions::Serial => (
            PRECISE_SLEEP,
            text.msg_widget_precise_sleep(),
            "serial-precise-sleep-help",
        ),
        FixedOptions::Network { .. } => (
            PRECISE_SLEEP,
            text.msg_widget_precise_sleep(),
            "udp-precise-sleep-help",
        ),
        FixedOptions::File => (
            "file-precise-sleep",
            text.msg_widget_precise_sleep_accessible(),
            "file-precise-sleep-help",
        ),
    };
    let mut rows = Vec::new();
    if !matches!(
        options,
        FixedOptions::Network {
            show_precise_sleep: false
        }
    ) {
        rows.push(row(
            text.msg_widget_precise_sleep(),
            id,
            accessible_label,
            help_id,
            text.msg_widget_precise_sleep_help(),
            fixed.precise,
            |fixed, enabled| fixed.precise = enabled,
        ));
    }

    let (offload_help, offload_description, dirty_help) = match options {
        FixedOptions::Serial => (
            "serial-offload-time-help",
            text.msg_widget_offload_time_serial_help(),
            "serial-dirty-axes-help",
        ),
        FixedOptions::Network { .. } => (
            "udp-offload-time-help",
            text.msg_widget_offload_time_network_help(),
            "udp-dirty-axes-help",
        ),
        FixedOptions::File => return rows,
    };
    const OFFLOAD: &str = "Offload elapsed time:";
    const DIRTY: &str = "Send dirty axes only:";
    rows.push(row(
        text.msg_widget_offload_time(),
        OFFLOAD,
        text.msg_widget_offload_time(),
        offload_help,
        offload_description,
        fixed.offload_elapsed_time,
        |fixed, enabled| fixed.offload_elapsed_time = enabled,
    ));
    rows.push(row(
        text.msg_widget_dirty_axes(),
        DIRTY,
        text.msg_widget_dirty_axes(),
        dirty_help,
        text.msg_widget_dirty_axes_help(),
        fixed.dirty_only,
        |fixed, enabled| fixed.dirty_only = enabled,
    ));
    rows
}
