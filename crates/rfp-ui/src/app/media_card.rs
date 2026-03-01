//! The compact media controls and the expanded media file and offset fields.

use crate::app::theme::Palette;
use crate::app::theme::colors;
use gpui::{Context, ElementId, IntoElement, SharedString, Window, div, prelude::*, px, rgb};
use gpui_component::{
    ActiveTheme, Disableable, Icon, Sizable,
    input::{Input, InputState, NumberInput},
    tooltip::Tooltip,
};
use rfp_adapters::{playback::PlaybackAction, sources::media_server::ServerControl};

use super::{
    NARROW_PANE_WIDTH, Player, display_text,
    widgets::{motion::Disclosure, toolbar_button},
};
use crate::i18n::tr;

impl Player {
    pub(super) fn set_media_offset(&mut self, offset: f64, cx: &mut Context<Self>) {
        if offset.is_finite() && offset != self.global_offset {
            self.global_offset = offset;
            self.playback_command(PlaybackAction::GlobalOffset(offset), cx);
        }
    }

    pub(super) fn update_media_offset(
        &mut self,
        offset: f64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.set_media_offset(offset, cx);
        let value = format!("{:.2}", self.global_offset);
        self.global_offset_input
            .update(cx, |input, cx| input.set_value(value, window, cx));
    }

    pub(super) fn media_controls(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let disclosure = Disclosure::new("media-disclosure", self.media_expanded, window, cx);
        let paused = self.media.paused;
        let playback_allowed = self.server_controls_available(ServerControl::Play(paused));
        let media_name = self
            .media_resource
            .as_ref()
            .and_then(|resource| resource.name.as_ref())
            .map(display_text);
        let script_name = self.axes[self.selected]
            .resource
            .as_ref()
            .and_then(|resource| resource.origin.name.as_ref())
            .map(display_text);
        let show_both = media_name.is_some() && script_name.is_some();
        let narrow = self.pane_width(window) < NARROW_PANE_WIDTH;
        let has_file = media_name.is_some() || script_name.is_some();
        let text = tr();
        let files = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .justify_center()
            .when_some(media_name, |row, name| {
                row.child(
                    current_file(
                        "current-media-name",
                        text.msg_media_current_media(&name),
                        name,
                    )
                    .when(show_both, |label| {
                        label
                            .text_size(px(10.0))
                            .line_height(px(12.0))
                            .text_color(Palette::get(cx).tone(0x595959, 0xbfbfbf))
                    }),
                )
            })
            .when_some(script_name, |row, name| {
                row.child(
                    current_file(
                        "current-script-name",
                        text.msg_media_current_script(&name),
                        name,
                    )
                    .line_height(px(16.0)),
                )
            });
        let (inline_files, stacked_files) = if narrow {
            (None, has_file.then(|| files.px(px(12.0)).py(px(4.0))))
        } else {
            (Some(files), None)
        };
        div()
            .rounded(px(2.0))
            .shadow_sm()
            .bg(cx.theme().background)
            .child(
                div()
                    .flex()
                    .min_h(px(36.0))
                    .flex_wrap()
                    .items_center()
                    .bg(Palette::get(cx).toolbar())
                    .child(
                        toolbar_button(
                            "media-location",
                            Icon::default().path("rfp/folder-open.svg"),
                            19.0,
                        )
                        .tooltip(text.msg_media_open_location())
                        .accessibility_label(text.msg_media_open_location())
                        .disabled(self.media_resource.is_none())
                        .on_click(cx.listener(|this, _, _, cx| this.open_media_location(cx))),
                    )
                    .child(self.repository_settings_button(cx))
                    .child(self.media_path_buttons(cx))
                    .child(self.auto_skip_button(cx))
                    .child(self.media_loop_button(cx))
                    .children(inline_files)
                    .when(narrow, |toolbar| toolbar.child(div().flex_1()))
                    .child(
                        toolbar_button(
                            "play-pause",
                            Icon::default()
                                .path(if paused {
                                    "rfp/play.svg"
                                } else {
                                    "rfp/pause.svg"
                                })
                                .text_color(if !playback_allowed {
                                    rgb(0x999999)
                                } else if paused {
                                    rgb(colors::ACTIVE)
                                } else {
                                    rgb(0xf00018)
                                }),
                            28.0,
                        )
                        .disabled(!playback_allowed)
                        .tooltip(if paused {
                            text.msg_common_play()
                        } else {
                            text.msg_common_pause()
                        })
                        .accessibility_label(if paused {
                            text.msg_common_play()
                        } else {
                            text.msg_common_pause()
                        })
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.playback_command(PlaybackAction::PlayPause(this.media.paused), cx);
                        })),
                    )
                    .child(self.sync_settings_button(cx))
                    .child(
                        toolbar_button("media-expand", disclosure.icon(), 19.0)
                            .tooltip(if self.media_expanded {
                                text.msg_common_close()
                            } else {
                                text.msg_common_open()
                            })
                            .accessibility_label(text.msg_media_details())
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.media_expanded = !this.media_expanded;
                                cx.notify();
                            })),
                    ),
            )
            .children(stacked_files)
            .children(disclosure.body(|| self.media_details(window, cx)))
    }

    pub(super) fn media_details(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        div()
            .px(px(20.0))
            .py(px(15.0))
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(self.media_file_field(window, cx))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .child(crate::app::widgets::field_label(
                        tr().msg_media_offset_label(),
                        cx,
                    ))
                    .child(self.media_offset_field(cx)),
            )
    }

    /// The media file's directory and name, read-only.
    pub(super) fn media_file_field(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let directory = self
            .media_resource
            .as_ref()
            .and_then(|resource| resource.source.as_ref())
            .map(display_text);
        let name = self
            .media_resource
            .as_ref()
            .and_then(|resource| resource.name.as_ref())
            .map(display_text)
            .unwrap_or_default();
        let id = (ElementId::Name("media-details-file".into()), name.clone());
        let file = window.use_keyed_state(id, cx, |window, cx| {
            InputState::new(window, cx).default_value(name)
        });
        div()
            .flex()
            .items_center()
            .gap(px(10.0))
            .min_h(px(25.0))
            .child(crate::app::widgets::field_label(
                tr().msg_media_file_label(),
                cx,
            ))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .when_some(directory, |field, directory| {
                        field.child(div().text_size(px(10.0)).truncate().child(directory))
                    })
                    .child(
                        Input::new(&file)
                            .small()
                            .readonly(true)
                            .appearance(false)
                            .aria_label(tr().msg_media_file()),
                    )
                    .border_b_1()
                    .border_color(rgb(0xbfc4c6)),
            )
    }

    /// The script offset in seconds; the wheel steps it by a tenth.
    pub(super) fn media_offset_field(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .w(px(100.0))
            .on_scroll(
                cx.listener(|player, event: &gpui::ScrollEvent, window, cx| {
                    let vertical = event.delta.pixel_delta(px(1.0)).y.as_f32();
                    if vertical != 0.0 {
                        let next = player.global_offset + f64::from(vertical.signum()) * 0.1;
                        player.update_media_offset(next, window, cx);
                        cx.stop_propagation();
                    }
                }),
            )
            .child(
                NumberInput::new(&self.global_offset_input)
                    .small()
                    .suffix("s")
                    .accessibility_label(tr().msg_media_offset()),
            )
    }
}

/// The current file's `name`, with `description` (its kind and name) for
/// screen readers and the tooltip.
fn current_file(
    id: &'static str,
    description: String,
    name: SharedString,
) -> gpui::Stateful<gpui::Div> {
    let description: SharedString = description.into();
    div()
        .id(id)
        .truncate()
        .role(gpui::Role::Label)
        .aria_label(description.clone())
        .tooltip(move |window, cx| {
            let width = (window.viewport_size().width - px(38.0)).min(px(420.0));
            Tooltip::new(description.clone())
                .max_w(width)
                .whitespace_normal()
                .build(window, cx)
        })
        .child(name)
}
