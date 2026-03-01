//! Shared appearance for source and output connection tabs.

use gpui::{App, Div, FontWeight, RenderOnce, Window, div, prelude::*, px};
use gpui_base::motion::spring;

use crate::app::{Connection, theme::Palette};

use super::motion::FAST_EFFECTS;

pub(in crate::app) fn face(
    label: impl Into<gpui::SharedString>,
    status: Connection,
    selected: bool,
    palette: Palette,
) -> Div {
    let status_color = match status {
        Connection::Connected => palette.tone(0x008c1a, 0x6ecc52),
        Connection::Disconnected => palette.tone(0xf00018, 0xff4f52),
        Connection::Connecting | Connection::Disconnecting => palette.tone(0xd6810b, 0xffaf59),
    };
    div()
        .relative()
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .child(
            div()
                .text_size(px(14.0))
                .font_weight(FontWeight::BOLD)
                .max_w_full()
                .px_1()
                .truncate()
                .child(label.into()),
        )
        .child(
            div()
                .text_size(px(10.0))
                .font_weight(FontWeight::LIGHT)
                .text_color(status_color)
                .child(status.label()),
        )
        .child(SelectionHighlight { selected, palette })
}

#[derive(IntoElement)]
struct SelectionHighlight {
    selected: bool,
    palette: Palette,
}

impl RenderOnce for SelectionHighlight {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let target: f32 = if self.selected { 1.0 } else { 0.0 };
        let opacity = spring("selection-highlight", target, FAST_EFFECTS, window, cx);
        div()
            .absolute()
            .inset_0()
            .opacity(opacity)
            .border_b_2()
            .border_color(self.palette.mid)
            .child(div().size_full().bg(self.palette.mid).opacity(0.12))
    }
}
