//! The Doctor page of the settings: which permissions RustyFunPlayer has,
//! what does not work without the others, and how to grant them.

use std::path::PathBuf;

use gpui::{
    ClipboardItem, Context, FontWeight, Hsla, IntoElement, ParentElement, Render, SharedString,
    Styled, Task, WeakEntity, Window, div, px,
};
use gpui_component::{
    Disableable, Icon, IconName, Sizable,
    button::{Button, ButtonVariants},
};

use super::{
    material::{self, ButtonKind, Disable, Type},
    style::Style,
};
use crate::app::{
    Player,
    compatibility::{self, Action, Check, Session, State, Step},
    theme::Palette,
};
use crate::i18n::tr;

pub(in crate::app) struct CompatibilityPanel {
    player: WeakEntity<Player>,
    wayland: bool,
    /// The checks under their section names.
    checks: Option<Vec<(SharedString, Vec<Check>)>>,
    refreshing: Option<Task<()>>,
    /// The port whose access dialog is open.
    granting: Option<PathBuf>,
    /// The outcome of the last access request, and whether it failed.
    notice: Option<(String, bool)>,
}

impl CompatibilityPanel {
    pub(in crate::app) fn new(player: WeakEntity<Player>, window: &Window) -> Self {
        Self {
            player,
            wayland: crate::app::window_resize::is_wayland(window),
            checks: None,
            refreshing: None,
            granting: None,
            notice: None,
        }
    }

    pub(in crate::app) fn refresh(&mut self, cx: &mut Context<Self>) {
        let Some(player) = self.player.upgrade() else {
            return;
        };
        let mut session = Session {
            wayland: self.wayland,
            profile: cx
                .try_global::<crate::ProfilePath>()
                .map(|profile| profile.0.clone()),
            managed: cx.has_global::<crate::ManagedSettings>(),
            tray: super::Interface::get(cx).settings.tray,
            ..Session::default()
        };
        let probe = player.update(cx, |player, cx| {
            session.runtime_checks = player.doctor_checks(cx);
            player.funlink_compatibility(&mut session);
            session.edi_port = player.edi.port(cx);
            session.edi_listening = player
                .edi
                .status
                .as_ref()
                .is_some_and(|status| status.port == session.edi_port);
            let channel = player.updates.channel;
            player.runtime.spawn(async move {
                session
                    .runtime_checks
                    .insert(0, crate::app::updates::doctor_check(channel).await);
                compatibility::probe(session).await
            })
        });
        self.refreshing = Some(cx.spawn(async move |this, cx| {
            let checks = probe.await.unwrap_or_default();
            let _ = this.update(cx, |this, cx| {
                this.checks = Some(
                    checks
                        .into_iter()
                        .map(|(section, items)| (SharedString::from(section), items))
                        .collect(),
                );
                this.refreshing = None;
                cx.notify();
            });
        }));
        cx.notify();
    }

    #[cfg(target_os = "linux")]
    fn grant(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let Some(player) = self.player.upgrade() else {
            return;
        };
        let device = path.clone();
        let request = player
            .read(cx)
            .runtime
            .spawn_blocking(move || rfp_adapters::outputs::serial::request_access(&device));
        self.granting = Some(path.clone());
        self.notice = None;
        cx.spawn(async move |this, cx| {
            let notice = match request.await {
                Ok(Ok(true)) => (
                    tr().msg_ui_doctor_access_granted(path.display().to_string()),
                    false,
                ),
                Ok(Ok(false)) => (
                    tr().msg_ui_doctor_not_a_serial_port(path.display().to_string()),
                    true,
                ),
                Ok(Err(error)) => (capitalized(&error.to_string()), true),
                Err(error) => (error.to_string(), true),
            };
            let _ = this.update(cx, |this, cx| {
                this.granting = None;
                this.notice = Some(notice);
                this.refresh(cx);
            });
        })
        .detach();
        cx.notify();
    }

    #[cfg(not(target_os = "linux"))]
    fn grant(&mut self, _: PathBuf, _: &mut Context<Self>) {}

    /// Writes a few small files, so it runs right away.
    #[cfg(target_os = "linux")]
    fn add_menu_entry(&mut self, appimage: &std::path::Path, cx: &mut Context<Self>) {
        let tr = tr();
        self.notice = Some(match compatibility::add_menu_entry(appimage) {
            Ok(entry) => (
                tr.msg_ui_doctor_menu_entry_added(entry.display().to_string()),
                false,
            ),
            Err(error) => (tr.msg_ui_doctor_menu_entry_failed(error.to_string()), true),
        });
        self.refresh(cx);
    }

    #[cfg(not(target_os = "linux"))]
    fn add_menu_entry(&mut self, _: &std::path::Path, _: &mut Context<Self>) {}
}

#[cfg(target_os = "linux")]
fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect::<String>() + "."
    })
}

/// The colors of the active interface.
#[derive(Clone, Copy)]
struct Tones {
    modern: bool,
    text: Hsla,
    muted: Hsla,
    ready: Hsla,
    limited: Hsla,
    blocked: Hsla,
    inset: Hsla,
    rule: Hsla,
    section: Hsla,
}

impl Tones {
    fn get(cx: &gpui::App) -> Self {
        if super::Interface::modern(cx) {
            let style = Style::get(cx);
            let scheme = style.scheme;
            Self {
                modern: true,
                text: scheme.on_surface.hsla(),
                muted: scheme.on_surface_variant.hsla(),
                ready: scheme.success.hsla(),
                limited: scheme.warning.hsla(),
                blocked: scheme.error.hsla(),
                inset: style.container(4),
                rule: scheme.outline_variant.hsla(),
                section: scheme.primary.hsla(),
            }
        } else {
            let palette = Palette::get(cx);
            Self {
                modern: false,
                text: palette.ink().into(),
                muted: palette.tone(0x6b6b6b, 0xb4b4b4).into(),
                ready: palette.tone(0x2e7d32, 0x81c784).into(),
                limited: palette.tone(0xa15c00, 0xffb74d).into(),
                blocked: palette.tone(0xc62828, 0xef9a9a).into(),
                inset: palette.tone(0xf0f0f0, 0x383838).into(),
                rule: palette.tone(0xe4e4e4, 0x555555).into(),
                section: palette.mid,
            }
        }
    }

    fn state(self, state: State) -> Hsla {
        match state {
            State::Ready => self.ready,
            State::Limited => self.limited,
            State::Blocked => self.blocked,
            State::Idle => self.muted,
        }
    }

    fn title(self, element: gpui::Div) -> gpui::Div {
        if self.modern {
            Type::TitleMedium.apply(element)
        } else {
            element.text_size(px(14.0)).font_weight(FontWeight::BOLD)
        }
    }

    fn label(self, element: gpui::Div) -> gpui::Div {
        if self.modern {
            Type::LabelLarge.apply(element)
        } else {
            element.text_size(px(12.0)).font_weight(FontWeight::BOLD)
        }
    }

    fn body(self, element: gpui::Div) -> gpui::Div {
        if self.modern {
            Type::BodyMedium.apply(element)
        } else {
            element.text_size(px(13.0))
        }
    }
}

fn state_icon(state: State) -> Icon {
    match state {
        State::Ready => Icon::default().path("rfp/circle-check.svg"),
        State::Limited => IconName::Info.into(),
        State::Blocked => IconName::TriangleAlert.into(),
        State::Idle => Icon::default().path("rfp/circle-dashed.svg"),
    }
}

impl CompatibilityPanel {
    fn header(&self, tones: Tones, cx: &mut Context<Self>) -> impl IntoElement {
        let refreshing = self.refreshing.is_some();
        let tr = tr();
        let refresh = if tones.modern {
            material::button(
                "compatibility-refresh",
                ButtonKind::Tonal,
                tr.msg_ui_doctor_refresh(),
                Some(Icon::default().path("rfp/refresh.svg")),
                cx,
            )
            .m3_disabled(refreshing, cx)
        } else {
            Button::new("compatibility-refresh")
                .outline()
                .small()
                .icon(Icon::default().path("rfp/refresh.svg"))
                .label(tr.msg_ui_doctor_refresh())
                .disabled(refreshing)
        };
        let open_log = if tones.modern {
            material::button(
                "doctor-open-debug-log",
                ButtonKind::Tonal,
                tr.msg_ui_doctor_open_log(),
                None,
                cx,
            )
            .m3_disabled(crate::logging::directory().is_none(), cx)
        } else {
            Button::new("doctor-open-debug-log")
                .outline()
                .small()
                .label(tr.msg_ui_doctor_open_log())
                .disabled(crate::logging::directory().is_none())
        };
        div()
            .flex()
            .items_start()
            .gap(px(12.0))
            .child(
                Icon::default()
                    .path("rfp/stethoscope.svg")
                    .size(px(24.0))
                    .text_color(tones.text)
                    .mt(px(2.0)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(if tones.modern {
                        Type::HeadlineSmall
                            .apply(div())
                            .child(tr.msg_ui_doctor_title())
                    } else {
                        div()
                            .text_size(px(18.0))
                            .font_weight(FontWeight::BOLD)
                            .child(tr.msg_ui_doctor_title())
                    })
                    .child(
                        tones
                            .body(div())
                            .text_color(tones.muted)
                            .child(tr.msg_ui_doctor_intro()),
                    ),
            )
            .child(open_log.on_click(cx.listener(|this, _, _, cx| {
                if let Some(directory) = crate::logging::directory() {
                    match std::fs::create_dir_all(&directory) {
                        Ok(()) => cx.reveal_path(&directory),
                        Err(error) => {
                            let notice =
                                crate::i18n::tr().msg_ui_doctor_open_log_failed(error.to_string());
                            this.notice = Some((notice, true));
                            cx.notify();
                        }
                    }
                }
            })))
            .child(
                refresh
                    .accessibility_label(tr.msg_ui_doctor_check_again())
                    .on_click(cx.listener(|this, _, _, cx| this.refresh(cx))),
            )
    }

    fn row(&self, index: usize, check: &Check, tones: Tones, cx: &mut Context<Self>) -> gpui::Div {
        let color = tones.state(check.state);
        let mut row = div().flex().flex_col().gap(px(8.0)).py(px(10.0)).child(
            div()
                .flex()
                .items_center()
                .gap(px(12.0))
                .child(
                    state_icon(check.state)
                        .size(px(20.0))
                        .text_color(color)
                        .flex_shrink_0(),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(
                            tones
                                .title(div())
                                .text_color(tones.text)
                                .child(check.title.to_string()),
                        )
                        .child(
                            tones
                                .body(div())
                                .text_color(tones.muted)
                                .child(check.detail.clone()),
                        ),
                )
                .child(
                    tones
                        .body(div())
                        .flex_shrink_0()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(color)
                        .child(check.status.to_string()),
                ),
        );
        if check.impact.is_none() && check.steps.is_empty() && check.action.is_none() {
            return row;
        }
        let mut guide = div()
            .ml(px(32.0))
            .flex()
            .flex_col()
            .gap(px(6.0))
            .p(px(12.0))
            .rounded(px(if tones.modern { 12.0 } else { 4.0 }))
            .bg(tones.inset)
            .text_color(tones.text);
        if let Some(impact) = &check.impact {
            guide = guide.child(
                tones
                    .body(div())
                    .font_weight(FontWeight::MEDIUM)
                    .child(impact.clone()),
            );
        }
        for (step_index, step) in check.steps.iter().enumerate() {
            guide = guide.child(match step {
                Step::Text(text) => tones.body(div()).child(text.clone()).into_any_element(),
                Step::Command(command) => command_line(
                    ("compatibility-copy", index * 16 + step_index),
                    command,
                    tones,
                )
                .into_any_element(),
            });
        }
        if let Some(Action::GrantSerial(path)) = &check.action {
            let busy = self.granting.is_some();
            let label = if self.granting.as_ref() == Some(path) {
                tr().msg_ui_doctor_waiting_for_approval()
            } else {
                tr().msg_ui_doctor_allow_access()
            };
            let id = ("compatibility-grant", index);
            let button = if tones.modern {
                material::button(id, ButtonKind::Filled, label, None, cx).m3_disabled(busy, cx)
            } else {
                Button::new(id)
                    .primary()
                    .small()
                    .label(label)
                    .disabled(busy)
            };
            let path = path.clone();
            guide = guide.child(
                div().flex().child(
                    button
                        .accessibility_label(
                            tr().msg_ui_doctor_allow_access_to(path.display().to_string()),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| this.grant(path.clone(), cx))),
                ),
            );
        }
        if let Some(Action::AddMenuEntry(appimage)) = &check.action {
            let id = ("compatibility-menu-entry", index);
            let label = tr().msg_ui_doctor_add_menu_entry();
            let button = if tones.modern {
                material::button(id, ButtonKind::Filled, label, None, cx)
            } else {
                Button::new(id).primary().small().label(label)
            };
            let appimage = appimage.clone();
            guide =
                guide.child(div().flex().child(button.on_click(
                    cx.listener(move |this, _, _, cx| this.add_menu_entry(&appimage, cx)),
                )));
        }
        row = row.child(guide);
        row
    }
}

/// A monospaced command or configuration line with a copy button.
fn command_line(id: (&'static str, usize), command: &str, tones: Tones) -> impl IntoElement {
    let copied = command.to_owned();
    div()
        .flex()
        .items_center()
        .gap(px(8.0))
        .pl(px(10.0))
        .pr(px(2.0))
        .py(px(2.0))
        .rounded(px(if tones.modern { 8.0 } else { 3.0 }))
        .border_1()
        .border_color(tones.rule)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .font_family("monospace")
                .text_size(px(12.0))
                .child(command.to_owned()),
        )
        .child(
            Button::new(id)
                .ghost()
                .xsmall()
                .icon(Icon::new(IconName::Copy).text_color(tones.muted))
                .tooltip(tr().msg_common_copy())
                .accessibility_label(tr().msg_common_copy())
                .on_click(move |_, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(copied.clone()))
                }),
        )
}

impl Render for CompatibilityPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // The first look at the page runs the checks.
        if self.checks.is_none() && self.refreshing.is_none() {
            self.refresh(cx);
        }
        let tones = Tones::get(cx);
        let mut panel = div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .text_color(tones.text)
            .child(self.header(tones, cx))
            .child(div().h(px(1.0)).bg(tones.rule));
        let Some(checks) = self.checks.clone() else {
            return panel.child(
                tones
                    .body(div())
                    .text_color(tones.muted)
                    .child(tr().msg_ui_doctor_checking()),
            );
        };
        if checks.is_empty() {
            return panel.child(
                tones
                    .body(div())
                    .text_color(tones.muted)
                    .child(tr().msg_ui_doctor_nothing_to_check()),
            );
        }
        let mut list = div().flex().flex_col();
        let mut index = 0;
        for (section, items) in &checks {
            list = list.child(
                tones
                    .label(div())
                    .pt(px(if index == 0 { 0.0 } else { 12.0 }))
                    .pb(px(2.0))
                    .text_color(tones.section)
                    .child(section.clone()),
            );
            for check in items {
                list = list.child(self.row(index, check, tones, cx));
                index += 1;
            }
        }
        panel = panel.child(list);
        if let Some((notice, failed)) = &self.notice {
            panel = panel.child(
                tones
                    .body(div())
                    .text_color(if *failed { tones.blocked } else { tones.ready })
                    .child(notice.clone()),
            );
        }
        let count = |state| {
            checks
                .iter()
                .flat_map(|(_, items)| items)
                .filter(|check| check.state == state)
                .count()
        };
        let summary = match (count(State::Blocked), count(State::Limited)) {
            (0, 0) => tr().msg_ui_doctor_summary_fine(),
            (0, _) => tr().msg_ui_doctor_summary_limited(),
            (blocked, _) => tr().msg_ui_doctor_summary_blocked(blocked),
        };
        panel.child(
            tones
                .body(div())
                .px(px(16.0))
                .py(px(12.0))
                .rounded(px(if tones.modern { 12.0 } else { 4.0 }))
                .bg(tones.inset)
                .child(summary),
        )
    }
}
