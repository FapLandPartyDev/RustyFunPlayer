//! The licenses dialog of the Information dialog. The build script collects
//! the texts: the application's own license, those of the components in
//! `licenses/`, and those of every Rust crate the binary is built from.

use crate::app::widgets::modal::Modal;
use crate::i18n::tr;
use gpui::{ElementId, FontWeight, IntoElement, ListAlignment, ListState, div, prelude::*, px};
use gpui_component::{
    ActiveTheme, WindowExt,
    button::{Button, ButtonVariants},
};
use std::{rc::Rc, sync::LazyLock};

pub(super) struct Notice {
    pub(super) file: &'static str,
    pub(super) text: &'static str,
}

pub(super) struct Entry {
    pub(super) name: &'static str,
    /// The license expression, empty for a component's license file.
    pub(super) detail: &'static str,
    pub(super) notices: &'static [Notice],
}

// `APP` and `BUNDLED`.
include!(concat!(env!("OUT_DIR"), "/licenses-local.rs"));
// `CRATES`, and `CRATES_ERROR` when the build could not collect them.
include!(concat!(env!("OUT_DIR"), "/licenses-cargo.rs"));

pub(super) fn button(id: &'static str) -> Button {
    Button::new(id)
        .outline()
        .label(tr().msg_about_licenses())
        .accessibility_label(tr().msg_about_licenses())
        .on_click(|_, window, cx| open(window, cx))
}

pub(super) fn open(window: &mut gpui::Window, cx: &mut gpui::App) {
    window.open_modal(cx, |dialog, window, cx| {
        let dialog = dialog
            .accessibility_label(tr().msg_about_licenses())
            .centered()
            .width(px(720.0))
            .p(px(0.0))
            .close_button(false);
        let dialog = if super::ui::Interface::modern(cx) {
            super::ui::plugins::surface(dialog, cx)
        } else {
            dialog
        };
        dialog.child(content(window, cx))
    });
}

fn content(window: &mut gpui::Window, cx: &mut gpui::App) -> impl IntoElement {
    let selected = window.use_keyed_state("licenses-selected", cx, |_, _| None::<Selected>);
    // Hundreds of crates and long license texts: both views are virtual lists
    // that lay out only the rows in view. The crate list keeps its scroll
    // position while a text is open.
    let list = window
        .use_keyed_state("licenses-list", cx, |_, _| {
            ListState::new(ROWS.len(), ListAlignment::Top, px(240.0))
        })
        .read(cx)
        .clone();
    let current = selected.read(cx).clone();
    let muted = cx.theme().muted_foreground;
    let border = cx.theme().border;

    let header = div()
        .flex()
        .items_center()
        .gap(px(8.0))
        .px(px(20.0))
        .py(px(12.0))
        .border_b_1()
        .border_color(border)
        .when_some(current.as_ref(), |header, _| {
            let selected = selected.clone();
            header.child(
                Button::new("licenses-back")
                    .ghost()
                    .label(tr().msg_common_back())
                    .on_click(move |_, _, cx| {
                        selected.update(cx, |selected, cx| {
                            *selected = None;
                            cx.notify();
                        })
                    }),
            )
        })
        .child(
            div()
                .flex_1()
                .text_size(px(18.0))
                .font_weight(FontWeight::BOLD)
                .child(current.as_ref().map_or_else(
                    || tr().msg_about_licenses(),
                    |current| current.entry.name.to_owned(),
                )),
        )
        .child(
            Button::new("licenses-close")
                .ghost()
                .label(tr().msg_common_close())
                .on_click(|_, window, cx| window.close_dialog(cx)),
        );

    let body = match current {
        Some(current) => {
            let lines = current.lines;
            gpui::list(current.list, move |index, _, _| {
                match lines[index] {
                    Line::Missing => div()
                        .child(tr().msg_about_no_license_file())
                        .into_any_element(),
                    Line::File(file) => div()
                        .when(index > 0, |line| line.pt(px(16.0)))
                        .pb(px(6.0))
                        .font_weight(FontWeight::BOLD)
                        .child(file)
                        .into_any_element(),
                    // An empty line would collapse to no height.
                    Line::Text(text) => div()
                        .font_family("monospace")
                        .child(if text.is_empty() { " " } else { text })
                        .into_any_element(),
                }
            })
        }
        None => {
            let selected = selected.clone();
            gpui::list(list, move |index, _, _| {
                let section = |title: String| {
                    div()
                        .pt(px(12.0))
                        .pb(px(4.0))
                        .font_weight(FontWeight::BOLD)
                        .child(title)
                };
                match ROWS[index] {
                    Row::Application => {
                        section(tr().msg_about_licenses_application()).into_any_element()
                    }
                    Row::Bundled => section(tr().msg_about_licenses_bundled()).into_any_element(),
                    Row::Crates => section(tr().msg_about_licenses_crates()).into_any_element(),
                    Row::Error(error) => div()
                        .text_color(muted)
                        .child(tr().msg_about_licenses_not_collected(error))
                        .into_any_element(),
                    Row::Entry(row, entry) => {
                        let selected = selected.clone();
                        div()
                            .id(ElementId::NamedInteger("licenses-entry".into(), row as u64))
                            .flex()
                            .gap(px(12.0))
                            .px(px(6.0))
                            .py(px(3.0))
                            .rounded(px(4.0))
                            .cursor_pointer()
                            .hover(|row| row.bg(border))
                            .child(div().flex_1().child(entry.name))
                            .child(div().text_color(muted).child(entry.detail))
                            .on_click(move |_, _, cx| {
                                selected.update(cx, |selected, cx| {
                                    *selected = Some(Selected::new(entry));
                                    cx.notify();
                                });
                            })
                            .into_any_element()
                    }
                }
            })
        }
    };

    div()
        .flex()
        .flex_col()
        // The dialog opens above the Information dialog, one 16px layer lower.
        .h(super::ui::plugins::max_height(window) - px(16.0))
        .child(header)
        .child(
            div()
                .flex_1()
                .min_h_0()
                .text_size(px(13.0))
                .child(body.size_full().px(px(20.0)).py(px(12.0))),
        )
}

/// A row of the license list.
enum Row {
    Application,
    Bundled,
    Crates,
    Error(&'static str),
    /// The entry and its position among the entries.
    Entry(usize, &'static Entry),
}

static ROWS: LazyLock<Vec<Row>> = LazyLock::new(|| {
    let mut entries = APP.iter().chain(BUNDLED).chain(CRATES).enumerate();
    let mut rows = vec![Row::Application];
    rows.extend(
        entries
            .by_ref()
            .take(APP.len())
            .map(|(index, entry)| Row::Entry(index, entry)),
    );
    rows.push(Row::Bundled);
    rows.extend(
        entries
            .by_ref()
            .take(BUNDLED.len())
            .map(|(index, entry)| Row::Entry(index, entry)),
    );
    rows.push(Row::Crates);
    rows.extend(CRATES_ERROR.map(Row::Error));
    rows.extend(entries.map(|(index, entry)| Row::Entry(index, entry)));
    rows
});

/// A line of an entry's license text.
#[derive(Clone, Copy)]
enum Line {
    Missing,
    File(&'static str),
    Text(&'static str),
}

/// The open license text, split into lines for its list.
#[derive(Clone)]
struct Selected {
    entry: &'static Entry,
    lines: Rc<[Line]>,
    list: ListState,
}

impl Selected {
    fn new(entry: &'static Entry) -> Self {
        let mut lines = Vec::new();
        if entry.notices.is_empty() {
            lines.push(Line::Missing);
        }
        for notice in entry.notices {
            lines.push(Line::File(notice.file));
            lines.extend(notice.text.trim_end().lines().map(Line::Text));
        }
        let list = ListState::new(lines.len(), ListAlignment::Top, px(240.0));
        Self {
            entry,
            lines: lines.into(),
            list,
        }
    }
}
