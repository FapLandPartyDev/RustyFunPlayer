use crate::app::theme::colors;
use crate::app::widgets::modal::Modal;
use crate::i18n::tr;
use gpui::{FontWeight, IntoElement, SharedString, div, prelude::*, px, rgb};
use gpui_component::{Icon, Sizable, WindowExt, button::Button};

use super::widgets::toolbar_button;

pub(super) const VERSION: &str = concat!("v", env!("CARGO_PKG_VERSION"));

/// The version followed by the Git commit or Nix flake revision of the build.
pub(super) const BUILD: &str = env!("RFP_BUILD");

pub(super) fn links_caption() -> String {
    tr().msg_about_links_caption()
}

pub(super) fn notes() -> [String; 3] {
    let tr = tr();
    [
        tr.msg_about_note_unofficial(),
        tr.msg_about_note_ai(),
        tr.msg_about_note_windows(),
    ]
}

/// Links of the original application, with their label, icon, address,
/// classic button width and description. None of them belongs to this port.
/// Its documentation and repository stay out so bugs of this port are not
/// reported upstream.
pub(super) fn links() -> [(SharedString, &'static str, &'static str, f32, SharedString); 1] {
    [(
        tr().msg_about_patreon_label().into(),
        "rfp/patreon.svg",
        "https://patreon.com/Yoooi",
        230.0,
        tr().msg_about_patreon_description().into(),
    )]
}

/// This port's own repository, shaped like a [`links`] entry. It stays apart
/// from them under a caption that disclaims any tie to the original.
pub(super) fn port_link() -> (SharedString, &'static str, &'static str, f32, SharedString) {
    (
        tr().msg_about_port_github_button().into(),
        "rfp/github.svg",
        "https://github.com/FapLandPartyDev/RustyFunPlayer",
        220.0,
        tr().msg_about_port_github_description().into(),
    )
}

/// This port's user guide, shaped like a [`links`] entry and shown beside
/// [`port_link`].
pub(super) fn docs_link() -> (SharedString, &'static str, &'static str, f32, SharedString) {
    (
        tr().msg_about_port_docs_button().into(),
        "rfp/file-document.svg",
        "https://faplandpartydev.github.io/RustyFunPlayer/",
        220.0,
        tr().msg_about_port_docs_description().into(),
    )
}

pub(super) fn port_caption() -> String {
    tr().msg_about_port_caption()
}

pub(super) fn button() -> Button {
    toolbar_button(
        "information",
        Icon::default()
            .path("rfp/help-circle-outline.svg")
            .text_color(rgb(colors::BLUE_GREY_100)),
        24.0,
    )
    .w(px(40.0))
    .h(px(32.0))
    .accessibility_label(tr().msg_about_information())
    .tooltip(tr().msg_about_information())
    .on_click(|_, window, cx| open(window, cx))
}

pub(super) fn open(window: &mut gpui::Window, cx: &mut gpui::App) {
    if super::ui::Interface::modern(cx) {
        window.open_modal(cx, |dialog, window, cx| {
            super::ui::plugins::surface(
                dialog
                    .accessibility_label(tr().msg_about_information())
                    .centered()
                    .width(px(520.0))
                    .p(px(0.0))
                    .close_button(false),
                cx,
            )
            .child(super::ui::plugins::about(window, cx))
        });
        return;
    }
    window.open_modal(cx, |dialog, _, _| {
        dialog
            .accessibility_label(tr().msg_about_information())
            .centered()
            .width(px(490.0))
            .p(px(0.0))
            .close_button(false)
            .child(content())
    });
}

fn content() -> impl IntoElement {
    let details = div()
        .p(px(20.0))
        .flex()
        .flex_col()
        .text_center()
        .child(
            div()
                .text_size(px(36.0))
                .font_weight(FontWeight::BOLD)
                .child("RustyFunPlayer"),
        )
        .child(BUILD)
        .child(separator())
        .child(port_caption())
        .child({
            let port_button = |(label, icon, url, width, _): (
                SharedString,
                &'static str,
                &'static str,
                f32,
                SharedString,
            ),
                               accessible: String| {
                Button::new(url)
                    .outline()
                    .w(px(width))
                    .h(px(36.0))
                    .font_weight(FontWeight::BOLD)
                    .text_size(px(12.0))
                    .icon(Icon::default().path(icon).with_size(px(18.0)))
                    .label(label)
                    .accessibility_label(accessible)
                    .on_click(move |_, _, cx| cx.open_url(url))
            };
            div()
                .mt(px(10.0))
                .flex()
                .justify_center()
                .gap(px(10.0))
                .child(port_button(docs_link(), tr().msg_about_port_docs_label()))
                .child(port_button(port_link(), tr().msg_about_port_github_label()))
        })
        .child(separator())
        .child(links_caption())
        .child(
            div()
                .mt(px(10.0))
                .flex()
                .justify_center()
                .gap(px(10.0))
                .children(links().map(|(label, icon, url, width, _)| {
                    Button::new(url)
                        .outline()
                        .w(px(width))
                        .h(px(36.0))
                        .font_weight(FontWeight::BOLD)
                        .text_size(px(12.0))
                        .icon(Icon::default().path(icon).with_size(px(18.0)))
                        .label(label)
                        .on_click(move |_, _, cx| cx.open_url(url))
                })),
        )
        .child(
            div()
                .mt(px(8.0))
                .text_size(px(13.0))
                .child(tr().msg_about_patreon_description()),
        )
        .child(separator())
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .text_size(px(15.0))
                .line_height(px(18.0))
                .font_weight(FontWeight::MEDIUM)
                .children(notes()),
        )
        .child(
            div()
                .mt(px(16.0))
                .flex()
                .justify_center()
                .child(super::licenses::button("information-licenses")),
        );
    div().relative().child(details).child(
        toolbar_button(
            "information-close",
            Icon::default().path("rfp/close.svg"),
            20.0,
        )
        .absolute()
        .top(px(5.0))
        .right(px(5.0))
        .size(px(24.0))
        .accessibility_label(tr().msg_common_close())
        .on_click(|_, window, cx| window.close_dialog(cx)),
    )
}

fn separator() -> gpui::Div {
    div().my(px(20.0)).h(px(1.0)).bg(rgb(colors::RULE))
}
