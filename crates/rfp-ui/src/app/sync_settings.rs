//! The synchronization editor keeps reason names in settings and compiles
//! the recognized reasons before sending them to the motion owner.

use crate::app::theme::colors;
use crate::app::widgets::modal::Modal;
use std::io;

use gpui::{
    App, ClipboardItem, Context, Entity, EventEmitter, FontWeight, IntoElement, Render, Window,
    div, prelude::*, px, rgb,
};
use gpui_component::{
    ActiveTheme, Disableable, Icon, Sizable,
    button::{Button, ButtonVariants},
    input::{Input, InputEvent, InputState},
    menu::{DropdownMenu, PopupMenuItem},
    progress::ProgressCircle,
    slider::{Slider, SliderEvent, SliderState, SliderValue},
    tooltip::Tooltip,
};
use rfp_adapters::playback::PlaybackAction;
use rfp_core::playback::{SyncFilter, SyncReason, SyncSettings, sync_progress};
use serde::{Deserialize, Serialize};

use super::{Player, widgets::toolbar_button};
use crate::i18n::tr;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct SyncPreferences {
    pub(super) duration: f64,
    ignored_reasons: Vec<String>,
}

impl Default for SyncPreferences {
    fn default() -> Self {
        Self {
            duration: SyncSettings::default().duration,
            ignored_reasons: Vec::new(),
        }
    }
}

impl SyncPreferences {
    pub(super) fn ignore_reasons(&mut self, reasons: impl IntoIterator<Item = SyncReason>) {
        self.ignored_reasons
            .extend(reasons.into_iter().map(|reason| reason.name().to_owned()));
    }

    pub(super) fn filter(&self) -> SyncFilter {
        SyncFilter::from_ignored(self.ignored_reasons.iter().map(String::as_str))
    }

    pub(super) fn validate(&self) -> io::Result<()> {
        if !(0.5..=8.0).contains(&self.duration) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Sync duration must be between 0.5 and 8 seconds",
            ));
        }
        Ok(())
    }
}

pub(super) struct SyncEdited;

#[derive(Debug)]
pub(super) struct SyncEditor {
    pub(super) preferences: SyncPreferences,
    duration: Entity<SliderState>,
    input: Entity<InputState>,
    selected: Option<usize>,
    _duration_subscription: gpui::Subscription,
    _input_subscription: gpui::Subscription,
}

impl EventEmitter<SyncEdited> for SyncEditor {}

impl SyncEditor {
    pub(super) fn new(
        preferences: SyncPreferences,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(tr().msg_motion_sync_reason_placeholder())
        });
        let input_subscription = cx.subscribe_in(&input, window, |editor, _, event, window, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                editor.add_custom(window, cx);
            }
        });
        let duration = cx.new(|_| {
            SliderState::new()
                .min(0.5)
                .max(8.0)
                .step(0.5)
                .default_value(preferences.duration as f32)
        });
        let duration_subscription = cx.subscribe(&duration, |editor, _, event, cx| {
            if let SliderEvent::Change(SliderValue::Single(duration)) = event {
                editor.preferences.duration = f64::from(*duration);
                editor.changed(cx);
            }
        });
        Self {
            preferences,
            duration,
            input,
            selected: None,
            _duration_subscription: duration_subscription,
            _input_subscription: input_subscription,
        }
    }

    pub(super) fn action(&self) -> PlaybackAction {
        PlaybackAction::ConfigureSync {
            duration: self.preferences.duration,
            filter: self.preferences.filter(),
        }
    }

    pub(super) fn set_duration(
        &mut self,
        duration: f64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.preferences.duration = duration.clamp(0.5, 8.0);
        self.duration.update(cx, |slider, cx| {
            slider.set_value(self.preferences.duration as f32, window, cx);
        });
        cx.notify();
    }

    pub(super) fn set_reasons_enabled(
        &mut self,
        reasons: &[SyncReason],
        enabled: bool,
        cx: &mut Context<Self>,
    ) {
        let ignored = &mut self.preferences.ignored_reasons;
        if enabled {
            let selected = self.selected.and_then(|index| ignored.get(index)).cloned();
            ignored.retain(|name| !reasons.iter().any(|reason| name == reason.name()));
            self.selected = selected.and_then(|name| ignored.iter().position(|item| *item == name));
        } else {
            for reason in reasons {
                let name = reason.name();
                if !ignored.iter().any(|item| item == name) {
                    ignored.push(name.to_owned());
                }
            }
        }
        cx.notify();
    }

    fn changed(&self, cx: &mut Context<Self>) {
        cx.emit(SyncEdited);
        cx.notify();
    }

    fn add(&mut self, reason: &str) -> bool {
        let reason = reason.trim();
        let reasons = &mut self.preferences.ignored_reasons;
        if reason.is_empty()
            || reason.contains(['\n', '\r'])
            || reasons.iter().any(|name| name == reason)
        {
            return false;
        }
        self.selected = Some(reasons.len());
        reasons.push(reason.to_owned());
        true
    }

    fn add_custom(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let reason = self.input.read(cx).value();
        if self.add(&reason) {
            self.input
                .update(cx, |input, cx| input.set_value("", window, cx));
            self.changed(cx);
        }
    }

    fn paste(&mut self, cx: &mut Context<Self>) {
        let Some(contents) = cx.read_from_clipboard().and_then(|item| item.text()) else {
            return;
        };
        let mut added = false;
        for reason in contents.lines() {
            added |= self.add(reason);
        }
        if added {
            self.changed(cx);
        }
    }

    fn remove(&mut self, index: usize, cx: &mut Context<Self>) {
        let reasons = &mut self.preferences.ignored_reasons;
        if index < reasons.len() {
            reasons.remove(index);
            self.selected = reasons.len().checked_sub(1).map(|last| index.min(last));
            self.changed(cx);
        }
    }

    fn move_reason(&mut self, delta: isize, cx: &mut Context<Self>) {
        let reasons = &mut self.preferences.ignored_reasons;
        if let Some(selected) = self.selected
            && let Some(target) = selected.checked_add_signed(delta)
            && target < reasons.len()
        {
            reasons.swap(selected, target);
            self.selected = Some(target);
            self.changed(cx);
        }
    }
}

impl SyncEditor {
    fn entry_row(&self, cx: &Context<Self>) -> impl IntoElement {
        let suggestions = cx.entity().downgrade();
        let clipboard = suggestions.clone();
        let ignored = self.preferences.ignored_reasons.clone();
        let text = tr();

        let suggested = toolbar_button(
            "choose-sync-reason",
            Icon::default().path("rfp/sync-reason-list.svg"),
            19.0,
        )
        .h(px(29.0))
        .tooltip(text.msg_motion_sync_choose_reason())
        .dropdown_menu(move |mut menu, _, _| {
            for reason in SyncReason::ALL {
                let name = reason.name();
                let suggestions = suggestions.clone();
                menu = menu.item(
                    PopupMenuItem::new(name)
                        .disabled(ignored.iter().any(|item| item == name))
                        .on_click(move |_, _, cx| {
                            let _ = suggestions.update(cx, |editor, cx| {
                                if editor.add(name) {
                                    editor.changed(cx);
                                }
                            });
                        }),
                );
            }
            menu.scrollable(true)
        });

        let clipboard_menu = toolbar_button(
            "sync-reason-clipboard",
            Icon::default().path("rfp/sync-reason-clipboard.svg"),
            19.0,
        )
        .h(px(29.0))
        .tooltip(text.msg_motion_sync_clipboard())
        .dropdown_menu(move |menu, _, _| {
            let copy = clipboard.clone();
            let paste = clipboard.clone();
            let text = tr();
            menu.item(
                PopupMenuItem::new(text.msg_motion_sync_copy_reasons()).on_click(
                    move |_, _, cx| {
                        if let Some(editor) = copy.upgrade() {
                            let contents = editor.read(cx).preferences.ignored_reasons.join("\n");
                            cx.write_to_clipboard(ClipboardItem::new_string(contents));
                        }
                    },
                ),
            )
            .item(
                PopupMenuItem::new(text.msg_motion_sync_paste_reasons()).on_click(
                    move |_, _, cx| {
                        let _ = paste.update(cx, |editor, cx| editor.paste(cx));
                    },
                ),
            )
        });

        div()
            .flex()
            .items_center()
            .child(
                div().flex_1().min_w_0().child(
                    Input::new(&self.input)
                        .small()
                        .aria_label(text.msg_motion_sync_custom_reason()),
                ),
            )
            .child(
                toolbar_button(
                    "add-sync-reason",
                    Icon::default()
                        .path("rfp/plus.svg")
                        .text_color(rgb(colors::ACTIVE)),
                    19.0,
                )
                .h(px(29.0))
                .tooltip(text.msg_motion_sync_add_reason())
                .on_click(cx.listener(|editor, _, window, cx| editor.add_custom(window, cx))),
            )
            .child(suggested)
            .child(clipboard_menu)
    }

    fn reason_row(&self, index: usize, reason: &str, cx: &Context<Self>) -> impl IntoElement {
        div()
            .id(("ignored-sync-reason", index))
            .flex()
            .items_center()
            .h(px(24.0))
            .when(self.selected == Some(index), |row| row.bg(rgb(0xe6ecef)))
            .on_click(cx.listener(move |editor, _, _, cx| {
                editor.selected = Some(index);
                cx.notify();
            }))
            .child(div().flex_1().min_w_0().truncate().child(reason.to_owned()))
            .child(
                toolbar_button(
                    ("remove-sync-reason", index),
                    Icon::default()
                        .path("rfp/delete.svg")
                        .text_color(rgb(0xc70016)),
                    15.0,
                )
                .size(px(24.0))
                .tooltip(tr().msg_motion_sync_remove_reason())
                .on_click(cx.listener(move |editor, _, _, cx| {
                    cx.stop_propagation();
                    editor.remove(index, cx);
                })),
            )
    }

    fn reasons_list(&self, cx: &Context<Self>) -> impl IntoElement {
        let reasons = &self.preferences.ignored_reasons;
        let text = tr();
        let order_buttons = [
            (
                -1,
                "rfp/arrow-up.svg",
                "Move reason up",
                text.msg_motion_sync_move_reason_up(),
            ),
            (
                1,
                "rfp/arrow-down.svg",
                "Move reason down",
                text.msg_motion_sync_move_reason_down(),
            ),
        ];
        div()
            .flex()
            .max_h(px(130.0))
            .items_stretch()
            .child(
                div()
                    .id("ignored-sync-reasons")
                    .flex_1()
                    .overflow_y_scroll()
                    .children(
                        reasons
                            .iter()
                            .enumerate()
                            .map(|(index, reason)| self.reason_row(index, reason, cx)),
                    ),
            )
            .child(div().flex().flex_col().justify_between().children(
                order_buttons.into_iter().map(|(delta, icon, id, label)| {
                    let index = self.selected.and_then(|i| i.checked_add_signed(delta));
                    toolbar_button(id, Icon::default().path(icon), 13.0)
                        .size(px(16.0))
                        .tooltip(label)
                        .disabled(index.is_none_or(|index| index >= reasons.len()))
                        .on_click(
                            cx.listener(move |editor, _, _, cx| editor.move_reason(delta, cx)),
                        )
                }),
            ))
    }
}

impl Render for SyncEditor {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let warning = div()
            .id("sync-warning")
            .size(px(14.0))
            .rounded_full()
            .bg(rgb(0xffdc00))
            .flex()
            .items_center()
            .justify_center()
            .child(
                Icon::default()
                    .path("rfp/exclamation-thick.svg")
                    .size(px(10.0)),
            )
            .tooltip(|window, cx| Tooltip::new(tr().msg_motion_sync_warning()).build(window, cx));

        let text = tr();
        div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .text_size(px(12.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .h(px(24.0))
                    .child(text.msg_motion_sync_duration())
                    .child(
                        Slider::new(&self.duration)
                            .flex_1()
                            .bg(rgb(colors::BLUE_GREY_400))
                            .text_color(rgb(colors::BLUE_GREY_400))
                            .accessibility_label(text.msg_motion_sync_duration_accessible()),
                    )
                    .child(
                        text.msg_motion_sync_duration_value(
                            text.number(self.preferences.duration, 2),
                        ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(4.0))
                            .font_weight(FontWeight::BOLD)
                            .text_size(px(11.0))
                            .child(text.msg_motion_sync_ignored_reasons())
                            .child(warning),
                    )
                    .child(
                        div()
                            .bg(cx.theme().background)
                            .border_1()
                            .border_color(rgb(0xe5e5e5))
                            .rounded(px(4.0))
                            .shadow_sm()
                            .p(px(3.0))
                            .flex()
                            .flex_col()
                            .child(self.entry_row(cx))
                            .when(!self.preferences.ignored_reasons.is_empty(), |panel| {
                                panel.child(self.reasons_list(cx))
                            }),
                    ),
            )
    }
}

impl Player {
    pub(super) fn sync_settings_button(&self, cx: &Context<Self>) -> impl IntoElement {
        let remaining = self
            .axes
            .iter()
            .map(|axis| axis.state.sync_time)
            .fold(0.0, f64::max);
        self.sync_button(remaining, cx)
    }

    /// The sync settings button, showing the longest `remaining` sync.
    pub(super) fn sync_button(&self, remaining: f64, cx: &App) -> impl IntoElement + use<> {
        let editor = self.sync_editor.clone();
        let duration = editor.read(cx).preferences.duration;
        let progress = sync_progress(remaining, duration);
        let color = rgb(if remaining > 0.0 {
            0xe11b2d
        } else {
            colors::BLUE_GREY_400
        });
        Button::new("sync-settings")
            .ghost()
            .w(px(36.0))
            .h(px(36.0))
            .p(px(0.0))
            .tooltip(tr().msg_motion_sync_settings())
            .accessibility_label(tr().msg_motion_sync_settings())
            .child(
                ProgressCircle::new("media-sync-progress")
                    .with_size(px(32.0))
                    .value((100.0 * progress) as f32)
                    .color(color)
                    .child(
                        Icon::default()
                            .path("rfp/fast-forward.svg")
                            .size(px(16.0))
                            .text_color(color),
                    ),
            )
            .on_click(move |_, window, cx| {
                let editor = editor.clone();
                window.open_modal(cx, move |dialog, _, _| {
                    dialog
                        .width(px(440.0))
                        .centered()
                        .on_ok(|_, _, _| false)
                        .title(
                            div()
                                .text_size(px(12.0))
                                .font_weight(FontWeight::BOLD)
                                .child(tr().msg_motion_sync_settings_title()),
                        )
                        .child(editor.clone())
                });
            })
    }
}
