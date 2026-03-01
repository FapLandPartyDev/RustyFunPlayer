use crate::app::theme::colors;
use crate::app::widgets::modal::Modal;
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

use gpui::{
    App, Context, Entity, IntoElement, SharedString, Task, Window, div, prelude::*, px, rgb,
};
use gpui_component::{
    ActiveTheme, Sizable, WindowExt,
    button::{Button, ButtonVariants},
    input::{Textarea, TextareaState},
};
use serde::{Deserialize, Serialize};

use super::Player;

const DISPLAY_TIME: Duration = Duration::from_secs(5);
const HOVER_GRACE: Duration = Duration::from_secs(2);
/// Reported errors kept for MCP clients, whatever the display mode.
const HISTORY: usize = 20;

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(in crate::app) enum ErrorDisplay {
    None,
    Dialog,
    #[default]
    Snackbar,
}

impl ErrorDisplay {
    pub fn label(self) -> String {
        let tr = crate::i18n::tr();
        match self {
            Self::None => tr.msg_common_none(),
            Self::Dialog => tr.msg_error_display_dialog(),
            Self::Snackbar => tr.msg_error_display_snackbar(),
        }
    }
}

#[derive(Debug)]
struct Snackbar {
    id: u64,
    message: SharedString,
    expires: Instant,
    hovered: bool,
    expiry: Option<Task<()>>,
}

#[derive(Debug, Default)]
pub(super) struct Errors {
    pub mode: ErrorDisplay,
    pending_dialog: Option<SharedString>,
    pending_snackbars: VecDeque<SharedString>,
    snackbar: Option<Snackbar>,
    details: Option<Entity<TextareaState>>,
    sequence: u64,
    history: VecDeque<(u64, SharedString)>,
    reported: u64,
}

impl Errors {
    pub fn has_queued_snackbars(&self) -> bool {
        !self.pending_snackbars.is_empty()
    }

    pub fn showing_snackbar(&self) -> bool {
        self.snackbar.is_some()
    }

    /// The latest reported errors, oldest first, with increasing IDs.
    pub fn history(&self) -> impl Iterator<Item = &(u64, SharedString)> {
        self.history.iter()
    }

    pub fn new(mode: ErrorDisplay) -> Self {
        Self {
            mode,
            ..Self::default()
        }
    }

    pub fn report(&mut self, message: SharedString) {
        self.reported += 1;
        if self.history.len() == HISTORY {
            self.history.pop_front();
        }
        self.history.push_back((self.reported, message.clone()));
        match self.mode {
            ErrorDisplay::None => {}
            ErrorDisplay::Dialog => self.pending_dialog = Some(message),
            ErrorDisplay::Snackbar => self.pending_snackbars.push_back(message),
        }
    }
}

impl Player {
    pub(super) fn present_errors(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(message) = self.errors.pending_dialog.take() {
            let player = cx.entity().downgrade();
            window.defer(cx, move |window, cx| {
                let _ = player.update(cx, |player, cx| player.show_details(message, window, cx));
            });
        }
        if window.is_visible()
            && self.errors.snackbar.is_none()
            && let Some(message) = self.errors.pending_snackbars.pop_front()
        {
            self.show_snackbar(message, cx);
        }
    }

    fn show_snackbar(&mut self, message: SharedString, cx: &mut Context<Self>) {
        let errors = &mut self.errors;
        errors.sequence = errors.sequence.wrapping_add(1);
        errors.snackbar = Some(Snackbar {
            id: errors.sequence,
            message,
            expires: Instant::now() + DISPLAY_TIME,
            hovered: false,
            expiry: None,
        });
        self.arm_snackbar(cx);
    }

    fn arm_snackbar(&mut self, cx: &mut Context<Self>) {
        let Some(snackbar) = &mut self.errors.snackbar else {
            return;
        };
        if snackbar.hovered {
            snackbar.expiry = None;
            return;
        }
        let id = snackbar.id;
        let delay = snackbar.expires.saturating_duration_since(Instant::now());
        let timer = cx.background_executor().timer(delay);
        snackbar.expiry = Some(cx.spawn(async move |player, cx| {
            timer.await;
            let _ = player.update(cx, |player, cx| {
                if player.errors.snackbar.as_ref().is_some_and(|snackbar| {
                    snackbar.id == id && !snackbar.hovered && Instant::now() >= snackbar.expires
                }) {
                    player.errors.snackbar = None;
                    cx.notify();
                }
            });
        }));
    }

    fn hover_snackbar(&mut self, id: u64, hovered: bool, cx: &mut Context<Self>) {
        let Some(snackbar) = &mut self.errors.snackbar else {
            return;
        };
        if snackbar.id != id || snackbar.hovered == hovered {
            return;
        }
        snackbar.hovered = hovered;
        if !hovered {
            snackbar.expires = snackbar.expires.max(Instant::now() + HOVER_GRACE);
        }
        self.arm_snackbar(cx);
    }

    pub(super) fn error_snackbar(&self, cx: &Context<Self>) -> Option<impl IntoElement> {
        let snackbar = self.errors.snackbar.as_ref()?;
        let id = snackbar.id;
        let message = snackbar.message.clone();
        let label = message.lines().next().unwrap_or_default().to_owned();
        Some(
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom_0()
                .flex()
                .justify_center()
                .child(
                    div()
                        .id(("error-snackbar", id))
                        .role(gpui::Role::Alert)
                        .occlude()
                        // The modern mixer's moving parts stay below the message.
                        .relative()
                        .child(self.live_cover())
                        .on_hover(cx.listener(move |player, hovered, _, cx| {
                            player.hover_snackbar(id, *hovered, cx);
                        }))
                        .flex()
                        .items_center()
                        .min_h(px(44.0))
                        .max_w(px(580.0))
                        .pl(px(16.0))
                        .pr(px(8.0))
                        .gap(px(12.0))
                        .rounded_tl(px(2.0))
                        .rounded_tr(px(2.0))
                        .shadow_sm()
                        .bg(rgb(0x323232))
                        .text_color(rgb(colors::GREY_50))
                        .child(div().min_w_0().overflow_hidden().truncate().child(label))
                        .child(
                            Button::new("show-error-details")
                                .ghost()
                                .small()
                                .flex_shrink_0()
                                .text_color(rgb(colors::BLUE_GREY_100))
                                .label(crate::i18n::tr().msg_error_show())
                                .accessibility_label(crate::i18n::tr().msg_error_show_details())
                                .on_click(cx.listener(move |player, _, window, cx| {
                                    cx.stop_propagation();
                                    if player
                                        .errors
                                        .snackbar
                                        .as_ref()
                                        .is_some_and(|active| active.id == id)
                                    {
                                        player.errors.snackbar = None;
                                        player.show_details(message.clone(), window, cx);
                                        cx.notify();
                                    }
                                })),
                        ),
                ),
        )
    }

    fn show_details(&mut self, message: SharedString, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(details) = &self.errors.details {
            details.update(cx, |details, cx| {
                if details.value() != message {
                    details.set_value(message, window, cx);
                }
            });
            return;
        }
        let details = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(2, 10)
                .default_value(message)
        });
        let id = details.entity_id();
        self.errors.details = Some(details.clone());
        let player = cx.entity().downgrade();
        let clear = move |cx: &mut App| {
            let _ = player.update(cx, |player, _| {
                if player
                    .errors
                    .details
                    .as_ref()
                    .is_some_and(|details| details.entity_id() == id)
                {
                    player.errors.details = None;
                }
            });
        };
        let width = (window.viewport_size().width - px(54.0)).min(px(840.0));
        window.open_modal(cx, move |dialog, _, cx| {
            let clear_on_close = clear.clone();
            let clear_on_dismiss = clear.clone();
            dialog
                .centered()
                .width(width)
                .p(px(20.0))
                .close_button(false)
                .on_close(move |_, _, cx| clear_on_close(cx))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(20.0))
                        .font_family(cx.theme().mono_font_family.clone())
                        .child(
                            Textarea::new(&details)
                                .readonly(true)
                                .aria_label(crate::i18n::tr().msg_error_details()),
                        )
                        .child(
                            div().flex().justify_center().child(
                                Button::new("dismiss-error")
                                    .ghost()
                                    .label(crate::i18n::tr().msg_error_dismiss())
                                    .on_click(move |_, window, cx| {
                                        clear_on_dismiss(cx);
                                        window.close_dialog(cx);
                                    }),
                            ),
                        ),
                )
        });
    }
}
