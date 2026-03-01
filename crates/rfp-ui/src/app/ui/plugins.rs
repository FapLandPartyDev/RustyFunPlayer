//! Material 3 dialogs: plugin status, and the information dialog.

use crate::app::widgets::Reveal;
use crate::i18n::tr;
use gpui::{
    App, Div, InteractiveElement, ParentElement, SharedString, StatefulInteractiveElement, Styled,
    div, prelude::FluentBuilder, px,
};
use gpui_component::{Disableable, Icon, IconName, WindowExt};

use super::{
    material::{self, ButtonKind, ClickHandler, Type, shape},
    style::Style,
};

pub(in crate::app) const WIDTH: f32 = 440.0;

/// The tallest a dialog may be in `window`; past that its body scrolls and
/// its actions stay in view.
pub(in crate::app) fn max_height(window: &gpui::Window) -> gpui::Pixels {
    window.viewport_size().height - px(48.0)
}

#[derive(Clone, Copy)]
pub(in crate::app) enum Status {
    Compiling,
    Running,
    Faulted,
}

/// One plugin as the dialog shows it.
pub(in crate::app) struct Entry {
    pub(in crate::app) name: String,
    pub(in crate::app) status: Status,
    /// The state, or the error of a faulted plugin.
    pub(in crate::app) summary: SharedString,
    pub(in crate::app) compile: ClickHandler,
}

/// Rounded and colored like a Material 3 basic dialog.
pub(in crate::app) fn surface<S: Styled>(dialog: S, cx: &App) -> S {
    dialog
        .rounded(shape::EXTRA_LARGE)
        .bg(Style::get(cx).scheme.surface_container_high.hsla())
}

/// Whether a dialog body still hides content below its actions; M3 draws a
/// divider above them only then.
fn content_below(scroll: &gpui::ScrollHandle) -> bool {
    scroll.offset().y > -scroll.max_offset().y + px(0.5)
}

/// The information dialog's content; the text is the classic dialog's.
pub(in crate::app) fn about(window: &mut gpui::Window, cx: &mut App) -> Div {
    use crate::app::information::{
        BUILD, docs_link, links, links_caption, notes, port_caption, port_link, safety,
    };
    let scheme = Style::get(cx).scheme;
    let scroll = window
        .use_keyed_state("about-scroll", cx, |_, _| gpui::ScrollHandle::new())
        .read(cx)
        .clone();
    let clipped = content_below(&scroll);
    let body = div()
        .id("about-body")
        .min_h_0()
        .overflow_y_scroll()
        .track_scroll(&scroll)
        .flex()
        .flex_col()
        .gap(px(16.0))
        .p(px(24.0))
        .pb(px(0.0))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(
                    Type::HeadlineSmall
                        .apply(div())
                        .text_color(scheme.on_surface.hsla())
                        .child(crate::APP_NAME),
                )
                .child(
                    Type::BodyMedium
                        .apply(div())
                        .text_color(scheme.on_surface_variant.hsla())
                        .child(BUILD),
                ),
        )
        .child({
            let (docs_label, docs_icon, docs_url, _, docs_description) = docs_link();
            let (label, icon, url, _, description) = port_link();
            material::card(3, cx)
                .flex()
                .flex_col()
                .gap(px(12.0))
                .p(px(16.0))
                .border_1()
                .border_color(scheme.outline_variant.hsla())
                .child(
                    Type::LabelLarge
                        .apply(div())
                        .text_color(scheme.on_surface.hsla())
                        .child(port_caption()),
                )
                .child(
                    div()
                        .relative()
                        .flex()
                        .gap(px(8.0))
                        .child(
                            material::button(
                                "about-port-docs",
                                ButtonKind::Tonal,
                                docs_label,
                                Some(Icon::default().path(docs_icon)),
                                cx,
                            )
                            .tooltip(docs_description)
                            .accessibility_label(tr().msg_about_port_docs_label())
                            .on_click(move |_, _, cx| cx.open_url(docs_url)),
                        )
                        .child(
                            material::button(
                                "about-port-github",
                                ButtonKind::Tonal,
                                label,
                                Some(Icon::default().path(icon)),
                                cx,
                            )
                            .tooltip(description)
                            .accessibility_label(tr().msg_about_port_github_label())
                            .on_click(move |_, _, cx| cx.open_url(url)),
                        )
                        .reveal_focus_in(&scroll, "about-port", cx),
                )
        })
        .child(
            material::card(3, cx)
                .flex()
                .flex_col()
                .gap(px(12.0))
                .p(px(16.0))
                .border_1()
                .border_color(scheme.outline_variant.hsla())
                .child(
                    Type::LabelLarge
                        .apply(div())
                        .text_color(scheme.on_surface.hsla())
                        .child(links_caption()),
                )
                .child(
                    div()
                        .relative()
                        .flex()
                        .flex_wrap()
                        .gap(px(8.0))
                        .children(links().map(|(label, icon, url, _, description)| {
                            material::button(
                                gpui::ElementId::Name(format!("about-{url}").into()),
                                ButtonKind::Tonal,
                                label.clone(),
                                Some(Icon::default().path(icon)),
                                cx,
                            )
                            .tooltip(description)
                            .accessibility_label(tr().msg_ui_about_link_label(&label))
                            .on_click(move |_, _, cx| cx.open_url(url))
                        }))
                        .reveal_focus_in(&scroll, "about-links", cx),
                )
                .child(
                    Type::BodySmall
                        .apply(div())
                        .text_color(scheme.on_surface_variant.hsla())
                        .child(tr().msg_about_patreon_description()),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .children(notes().map(|note| {
                    Type::BodyMedium
                        .apply(div())
                        .text_color(scheme.on_surface_variant.hsla())
                        .child(note)
                })),
        )
        .child({
            let (title, intro, points) = safety();
            material::card(3, cx)
                .flex()
                .flex_col()
                .gap(px(10.0))
                .p(px(16.0))
                .mb(px(4.0))
                .border_1()
                .border_color(scheme.outline_variant.hsla())
                .child(
                    Type::LabelLarge
                        .apply(div())
                        .text_color(scheme.on_surface.hsla())
                        .child(title),
                )
                .child(
                    Type::BodyMedium
                        .apply(div())
                        .text_color(scheme.on_surface_variant.hsla())
                        .child(intro),
                )
                .children(points.map(|(lead, body)| {
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            Type::LabelMedium
                                .apply(div())
                                .text_color(scheme.on_surface.hsla())
                                .child(lead),
                        )
                        .child(
                            Type::BodyMedium
                                .apply(div())
                                .text_color(scheme.on_surface_variant.hsla())
                                .child(body),
                        )
                }))
        });
    div()
        .flex()
        .flex_col()
        .max_h(max_height(window))
        .child(body)
        .child(
            div()
                .flex()
                .flex_none()
                .when(clipped, |footer| {
                    footer
                        .border_t_1()
                        .border_color(scheme.outline_variant.hsla())
                })
                .justify_end()
                .gap(px(8.0))
                .px(px(24.0))
                .pt(px(16.0))
                .pb(px(24.0))
                .child(
                    material::button(
                        "about-licenses",
                        ButtonKind::Text,
                        tr().msg_ui_about_licenses(),
                        None,
                        cx,
                    )
                    .on_click(|_, window, cx| crate::app::licenses::open(window, cx)),
                )
                .child(
                    material::button(
                        "about-close",
                        ButtonKind::Text,
                        tr().msg_common_close(),
                        None,
                        cx,
                    )
                    .on_click(|_, window, cx| window.close_dialog(cx)),
                ),
        )
}

pub(in crate::app) fn dialog(
    entries: Vec<Entry>,
    error: Option<SharedString>,
    window: &mut gpui::Window,
    cx: &mut App,
) -> Div {
    let scheme = Style::get(cx).scheme;
    let scroll = window
        .use_keyed_state("plugins-scroll", cx, |_, _| gpui::ScrollHandle::new())
        .read(cx)
        .clone();
    let clipped = content_below(&scroll);
    let empty = entries.is_empty();
    let rows = entries.into_iter().enumerate().map(|(index, entry)| {
        let (icon, container, content) = match entry.status {
            Status::Compiling => (
                Icon::default().path("rfp/wrench.svg"),
                scheme.surface_container_highest.hsla(),
                scheme.on_surface_variant.hsla(),
            ),
            Status::Running => (
                Icon::new(IconName::Play),
                scheme.success.hsla().opacity(0.16),
                scheme.success.hsla(),
            ),
            Status::Faulted => (
                Icon::new(IconName::TriangleAlert),
                scheme.error_container.hsla(),
                scheme.on_error_container.hsla(),
            ),
        };
        let faulted = matches!(entry.status, Status::Faulted);
        let compiling = matches!(entry.status, Status::Compiling);
        material::list_row(("plugin-row", index), cx)
            .px(px(16.0))
            .child(
                div()
                    .size(px(28.0))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .bg(container)
                    .child(icon.size(px(16.0)).text_color(content)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .child(
                        Type::BodyLarge
                            .apply(div())
                            .truncate()
                            .text_color(scheme.on_surface.hsla())
                            .child(entry.name),
                    )
                    .child(
                        Type::BodyMedium
                            .apply(div())
                            .id(("plugin-summary", index))
                            .truncate()
                            .text_color(if faulted {
                                scheme.error.hsla()
                            } else {
                                scheme.on_surface_variant.hsla()
                            })
                            .tooltip({
                                let summary = entry.summary.clone();
                                move |window, cx| {
                                    gpui_component::tooltip::Tooltip::new(summary.clone())
                                        .build(window, cx)
                                }
                            })
                            .child(entry.summary),
                    ),
            )
            .child(
                material::icon_button(
                    ("plugin-compile", index),
                    Icon::default().path("rfp/replay.svg"),
                    tr().msg_ui_plugins_compile(),
                    false,
                    cx,
                )
                .disabled(compiling)
                .on_click(entry.compile),
            )
            .reveal_focus_in(&scroll, ("plugin-reveal", index), cx)
    });
    let body = div()
        .id("plugin-body")
        .min_h_0()
        .overflow_y_scroll()
        .track_scroll(&scroll)
        .flex()
        .flex_col()
        .pt(px(24.0))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(16.0))
                .px(px(24.0))
                .pb(px(16.0))
                .child(
                    Icon::default()
                        .path("rfp/puzzle.svg")
                        .size(px(24.0))
                        .text_color(scheme.secondary.hsla()),
                )
                .child(
                    Type::HeadlineSmall
                        .apply(div())
                        .text_color(scheme.on_surface.hsla())
                        .child(tr().msg_ui_page_plugins()),
                )
                .child(
                    Type::BodyMedium
                        .apply(div())
                        .text_color(scheme.on_surface_variant.hsla())
                        .child(if empty {
                            tr().msg_ui_plugins_none()
                        } else {
                            tr().msg_ui_plugins_hint()
                        }),
                )
                .when_some(error, |header, error| {
                    header.child(
                        Type::BodyMedium
                            .apply(div())
                            .text_color(scheme.error.hsla())
                            .child(error),
                    )
                }),
        )
        .when(!empty, |body| {
            body.child(
                div()
                    .flex()
                    .flex_col()
                    .border_t_1()
                    .border_b_1()
                    .border_color(scheme.outline_variant.hsla())
                    .children(rows),
            )
        });
    div()
        .flex()
        .flex_col()
        .max_h(max_height(window))
        .pb(px(24.0))
        .child(body)
        .child(
            div()
                .flex()
                .flex_none()
                .when(clipped, |footer| {
                    footer
                        .border_t_1()
                        .border_color(scheme.outline_variant.hsla())
                })
                .justify_end()
                .px(px(24.0))
                .pt(px(24.0))
                .child(
                    material::button(
                        "plugin-dialog-close",
                        ButtonKind::Text,
                        tr().msg_common_close(),
                        None,
                        cx,
                    )
                    .on_click(|_, window, cx| window.close_dialog(cx)),
                ),
        )
}
