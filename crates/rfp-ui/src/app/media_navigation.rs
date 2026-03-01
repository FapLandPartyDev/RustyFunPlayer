//! Media loop commands use the motion owner's current timestamp.

use crate::app::theme::colors;
use std::time::Duration;

use gpui::{
    Context, Entity, Focusable, FontWeight, IntoElement, Subscription, Task, Window, div,
    prelude::*, px, rgb,
};
use gpui_component::{
    Icon, Sizable,
    button::{Button, ButtonVariants},
    input::{InputEvent, InputState, NumberInput},
    menu::{DropdownMenu, PopupMenuItem},
    popover::Popover,
};
use rfp_adapters::playback::{LoopEndpoint, PlaybackAction};
use rfp_core::playback::MediaLoop;
use serde::{Deserialize, Serialize};

use super::{
    Connection, Player,
    widgets::{popup_toolbar_button, toggle_switch},
};
use crate::i18n::tr;

const AUTO_SKIP_STEP: f64 = 0.1;

fn snap_offset(value: f64) -> f64 {
    let snapped = (value / AUTO_SKIP_STEP).round_ties_even() * AUTO_SKIP_STEP;
    let accepted = if snapped.is_finite() { snapped } else { value };
    if accepted > 0.0 { 0.0 } else { accepted }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(default)]
pub(super) struct AutoSkipSettings {
    pub(super) enabled: bool,
    pub(super) offset: f64,
}

impl Default for AutoSkipSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            offset: -5.0,
        }
    }
}

#[derive(Debug)]
pub(super) struct MediaNavigation {
    settings: AutoSkipSettings,
    offset: Entity<InputState>,
    pub(super) media_loop: MediaLoop,
    pending_skip: Option<Task<()>>,
}

impl MediaNavigation {
    pub(super) fn new(
        settings: AutoSkipSettings,
        window: &mut Window,
        cx: &mut Context<Player>,
    ) -> (Self, Subscription) {
        let offset = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(format!("{:.1}", settings.offset))
                .max(0.0)
                .step(AUTO_SKIP_STEP)
        });
        let changes = cx.subscribe_in(&offset, window, |player, field, event, window, cx| {
            let value = field
                .read(cx)
                .value()
                .trim()
                .parse::<f64>()
                .ok()
                .filter(|value| value.is_finite());
            match (event, value) {
                (InputEvent::Change, Some(value)) => {
                    player.media_navigation.settings.offset = snap_offset(value);
                }
                (InputEvent::Blur | InputEvent::PressEnter { .. }, value) => {
                    if value.is_none() {
                        player
                            .errors
                            .report(tr().msg_media_auto_skip_invalid_offset().into());
                        cx.notify();
                    }
                    let display = format!("{:.1}", player.media_navigation.settings.offset);
                    field.update(cx, |field, cx| field.set_value(display, window, cx));
                }
                _ => {}
            }
        });
        (
            Self {
                settings,
                offset,
                media_loop: MediaLoop::default(),
                pending_skip: None,
            },
            changes,
        )
    }

    pub(super) fn settings(&self) -> AutoSkipSettings {
        self.settings
    }

    pub(super) fn set_offset(&mut self, offset: f64, window: &mut Window, cx: &mut gpui::App) {
        self.settings.offset = offset;
        self.offset.update(cx, |field, cx| {
            field.set_value(format!("{offset:.1}"), window, cx)
        });
    }

    pub(super) fn cancel_skip(&mut self) {
        self.pending_skip.take();
    }
}

impl Player {
    pub(super) fn set_auto_skip_enabled(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.media_navigation.settings.enabled = enabled;
        cx.notify();
    }

    pub(super) fn schedule_auto_skip(&mut self, generation: u64, cx: &mut Context<Self>) {
        if !self.media_navigation.settings.enabled || self.media_navigation.pending_skip.is_some() {
            return;
        }
        let executor = cx.background_executor().clone();
        self.media_navigation.pending_skip = Some(cx.spawn(async move |this, cx| {
            executor.timer(Duration::from_secs(1)).await;
            let _ = this.update(cx, |player, cx| {
                if let Some(task) = player.media_navigation.pending_skip.take() {
                    task.detach();
                }
                let settings = player.media_navigation.settings();
                if player.generation == generation && player.connection == Connection::Connected {
                    player.playback_command(
                        PlaybackAction::SeekScriptStart {
                            offset: settings.offset,
                            only_before: true,
                        },
                        cx,
                    );
                }
            });
        }));
    }

    pub(super) fn auto_skip_button(&self, cx: &Context<Self>) -> impl IntoElement {
        let player = cx.entity().downgrade();
        Popover::new("auto-skip")
            .trigger(
                popup_toolbar_button(
                    "auto-skip-button",
                    Icon::default().path("rfp/skip-forward.svg"),
                    22.0,
                )
                .tooltip(tr().msg_media_auto_skip())
                .accessibility_label(tr().msg_media_auto_skip()),
            )
            .content(move |_, _, cx| {
                let panel = div()
                    .w(px(195.0))
                    .p(px(10.0))
                    .flex()
                    .flex_col()
                    .gap(px(10.0));
                let Some(entity) = player.upgrade() else {
                    return panel;
                };
                let navigation = &entity.read(cx).media_navigation;
                let edit = player.clone();
                let scroll = player.clone();
                let focus = navigation.offset.focus_handle(cx);
                let text = tr();
                panel
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(5.0))
                            .child(
                                div()
                                    .w(px(50.0))
                                    .child(text.msg_media_auto_skip_enabled_label()),
                            )
                            .child(
                                toggle_switch(
                                    cx,
                                    "auto-skip-enabled",
                                    text.msg_media_auto_skip_enabled(),
                                    navigation.settings.enabled,
                                )
                                .on_change(
                                    move |enabled, _, _, cx| {
                                        let _ = edit.update(cx, |player, cx| {
                                            player.set_auto_skip_enabled(enabled, cx);
                                        });
                                    },
                                ),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(5.0))
                            .child(div().w(px(50.0)).child(text.msg_media_offset_label()))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .on_scroll(move |event, window, cx| {
                                        let vertical = event.delta.pixel_delta(px(1.0)).y.as_f32();
                                        if vertical != 0.0 && focus.is_focused(window) {
                                            let _ = scroll.update(cx, |player, cx| {
                                                let navigation = &mut player.media_navigation;
                                                let offset = snap_offset(
                                                    navigation.settings.offset
                                                        + f64::from(vertical.signum())
                                                            * AUTO_SKIP_STEP,
                                                );
                                                navigation.set_offset(offset, window, cx);
                                            });
                                            cx.stop_propagation();
                                        }
                                    })
                                    .child(
                                        NumberInput::new(&navigation.offset)
                                            .small()
                                            .suffix("s")
                                            .accessibility_label(text.msg_media_auto_skip_offset()),
                                    ),
                            ),
                    )
            })
    }

    pub(super) fn media_loop_button(&self, cx: &Context<Self>) -> impl IntoElement {
        let current = self.media_navigation.media_loop;
        let player = cx.entity().downgrade();
        // Labels are read when the menu opens, in the language shown then.
        type Entry = (fn() -> String, &'static str, bool, fn() -> PlaybackAction);
        let entries: [Entry; 4] = [
            (
                || tr().msg_media_loop_clear(),
                "rfp/close.svg",
                current.start().is_some() || current.end().is_some(),
                || PlaybackAction::ClearLoop,
            ),
            (
                || tr().msg_media_loop_set_start(),
                "rfp/contain-start.svg",
                true,
                || PlaybackAction::LoopAtCurrentPosition(LoopEndpoint::Start),
            ),
            (
                || tr().msg_media_loop_set_end(),
                "rfp/contain-end.svg",
                true,
                || PlaybackAction::LoopAtCurrentPosition(LoopEndpoint::End),
            ),
            (
                || tr().msg_media_loop_repeat_chapter(),
                "rfp/contain.svg",
                true,
                || PlaybackAction::LoopChapter,
            ),
        ];
        Button::new("media-loop")
            .ghost()
            .w(px(36.0))
            .h(px(36.0))
            .font_weight(FontWeight::BOLD)
            .text_size(px(14.0))
            .label("AB")
            .when(current.positions().is_some(), |button| {
                button.text_color(rgb(colors::ACTIVE))
            })
            .tooltip(tr().msg_media_loop())
            .accessibility_label(tr().msg_media_loop())
            .accessibility_click_action(gpui_base::actions::Confirm { secondary: false })
            .dropdown_menu(move |mut menu, _, _| {
                for (label, icon, enabled, action) in entries {
                    let player = player.clone();
                    menu = menu.item(
                        PopupMenuItem::new(label())
                            .icon(Icon::default().path(icon))
                            .disabled(!enabled)
                            .on_click(move |_, _, cx| {
                                let _ = player
                                    .update(cx, |player, cx| player.playback_command(action(), cx));
                            }),
                    );
                }
                menu
            })
    }
}
