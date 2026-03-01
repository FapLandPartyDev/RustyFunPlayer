//! Connect and auto-connect buttons shared by source and output toolbars.
//!
//! Each toolbar keeps the exact look it has always had. The few differences
//! between them, such as how an enabled auto-connect is marked, are explicit
//! parameters instead of separate copies of the buttons.

use gpui::{ElementId, prelude::*, rgb};
use gpui_component::{Icon, Selectable, button::Button};

use crate::{
    app::{theme::colors, widgets::toolbar_button},
    i18n::tr,
};

/// How a toolbar marks an enabled auto-connect button.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::app) enum AutoConnectMark {
    /// A toggled button whose icon is dimmed while off (sources, Serial,
    /// network, File).
    Toggled,
    /// A selected button (Handy).
    Selected,
    /// A tinted background while on (Buttplug.io).
    Tinted,
}

/// The button that starts every connection toolbar: a stop icon while
/// `active`, otherwise a play icon. Callers add their tooltip.
pub(in crate::app) fn connection_button(id: impl Into<ElementId>, active: bool) -> Button {
    toolbar_button(
        id,
        Icon::default().path(if active {
            "rfp/stop.svg"
        } else {
            "rfp/play.svg"
        }),
        19.0,
    )
}

/// The connect or disconnect button of an output toolbar.
pub(in crate::app) fn connect_button(id: impl Into<ElementId>, connected: bool) -> Button {
    let text = tr();
    connection_button(id, connected).tooltip(if connected {
        text.msg_common_disconnect()
    } else {
        text.msg_common_connect()
    })
}

pub(in crate::app) fn auto_connect_button(
    id: impl Into<ElementId>,
    enabled: bool,
    icon_pixels: f32,
    mark: AutoConnectMark,
) -> Button {
    let icon = Icon::default().path("rfp/motion-play-outline.svg");
    match mark {
        AutoConnectMark::Toggled => toolbar_button(
            id,
            icon.opacity(if enabled { 1.0 } else { 0.56 }),
            icon_pixels,
        )
        .toggled(enabled),
        AutoConnectMark::Selected => toolbar_button(id, icon, icon_pixels).selected(enabled),
        AutoConnectMark::Tinted => toolbar_button(id, icon, icon_pixels)
            .when(enabled, |button| button.bg(rgb(colors::TOGGLED))),
    }
    .tooltip(tr().msg_widget_auto_connect())
}
