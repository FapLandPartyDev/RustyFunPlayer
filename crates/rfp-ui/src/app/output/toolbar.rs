//! The toolbar and "Update settings" scaffolding shared by every output panel.
//!
//! Each output keeps the exact look it has always had. The few differences
//! between them, such as how an enabled auto-connect is marked, are explicit
//! parameters instead of separate copies of the row.

use std::rc::Rc;

use gpui::{AnyElement, App, Div, ElementId, IntoElement, Rgba, div, prelude::*, px};
use gpui_component::{
    Icon,
    button::Button,
    menu::{DropdownMenu, PopupMenuItem},
};
use rfp_adapters::outputs::tcode_worker::OutputWorkerStatus;

use crate::{app::widgets::toolbar_button, i18n::tr};

pub(super) use crate::app::widgets::connect::{
    AutoConnectMark, auto_connect_button, connect_button,
};

/// The trigger of an output's update-timing settings.
pub(super) fn update_settings_button(
    id: impl Into<ElementId>,
    icon: &'static str,
    icon_pixels: f32,
) -> Button {
    toolbar_button(id, Icon::default().path(icon), icon_pixels)
        .tooltip(tr().msg_output_update_settings())
}

/// The column every update-settings popup lays its content out in.
pub(super) fn update_settings_panel(gap: f32) -> Div {
    div()
        .w(px(250.0))
        .p(px(10.0))
        .flex()
        .flex_col()
        .gap(px(gap))
}

/// Opens update settings as a one-item menu. `content` renders from the live
/// output each time and returns `None` once the output is gone.
pub(super) fn update_settings_menu(
    trigger: Button,
    content: impl Fn(&mut App) -> Option<AnyElement> + 'static,
) -> impl IntoElement {
    let content = Rc::new(content);
    trigger.dropdown_menu(move |menu, _, _| {
        let content = content.clone();
        menu.item(PopupMenuItem::element(move |_, cx| {
            content(cx).unwrap_or_else(|| div().into_any_element())
        }))
    })
}

/// A one-pixel rule between sections of an update-settings popup.
pub(super) fn update_settings_rule(color: Rgba) -> Div {
    div().h(px(1.0)).bg(color)
}

/// The toolbar row. The first control connects the output. The mixer moves
/// that control into the card header.
pub(super) fn output_toolbar(
    leading: impl IntoIterator<Item = AnyElement>,
    settings: impl IntoElement,
    expand: Button,
    cx: &App,
) -> Div {
    let mixer = crate::app::ui::Interface::modern(cx);
    div()
        .flex()
        .h(px(36.0))
        .items_center()
        .when(mixer, |row| row.gap(px(4.0)))
        .children(leading.into_iter().skip(usize::from(mixer)))
        .child(div().flex_1())
        .child(settings)
        .child(expand)
}

/// Average rate and jitter of a connected fixed-rate worker, else zero.
pub(super) fn worker_rate(status: &OutputWorkerStatus) -> (i32, i32) {
    match *status {
        OutputWorkerStatus::Connected { rate, jitter, .. } => (rate, jitter),
        _ => (0, 0),
    }
}

/// Polling error of a connected polled worker in milliseconds, else zero.
pub(super) fn worker_polled_error(status: &OutputWorkerStatus) -> f64 {
    match *status {
        OutputWorkerStatus::Connected {
            polled_error_centi_ms: Some(value),
            ..
        } => f64::from(value) / 100.0,
        _ => 0.0,
    }
}
