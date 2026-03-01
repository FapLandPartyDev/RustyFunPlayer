//! Playback transport and the script preview in the mixer.

use std::sync::{Arc, OnceLock};

use gpui::{
    AnyElement, Context, FontFeatures, InteractiveElement, IntoElement, ParentElement, Styled,
    Window, div, px,
};
use gpui_component::{
    Disableable, Icon, IconName,
    button::{Button, ButtonCustomVariant, ButtonVariants},
};
use rfp_adapters::{playback::PlaybackAction, sources::media_server::ServerControl};

use super::{
    Modern, Sheet, clock,
    live::{self, Slot},
};
use crate::app::{
    Player, display_text,
    ui::{
        Placement, Shell, Surface,
        material::{self, Disable, Type, shape},
        style::Style,
    },
};
use crate::i18n::tr;

impl Player {
    pub(super) fn transport(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let scheme = Style::get(cx).scheme;
        let paused = self.media.paused;
        let playback_allowed = self.server_controls_available(ServerControl::Play(paused));
        let media_name = self
            .media_resource
            .as_ref()
            .and_then(|resource| resource.name.as_ref())
            .map(display_text);
        let script_name = self
            .axes
            .get(self.selected)
            .and_then(|axis| axis.resource.as_ref())
            .and_then(|resource| resource.origin.name.as_ref())
            .map(display_text);
        // The live layer writes the time; the page keeps its width.
        let time = time_template(&transport_time(self.cursor, self.media.duration));
        let hosted: Vec<AnyElement> = Surface::ALL
            .iter()
            .copied()
            .filter(|&surface| Modern::place(surface) == Placement::Within(Surface::Media))
            .filter_map(|surface| self.modern_surface(surface, window, cx))
            .collect();
        // The filled play button carries the primary action of the page.
        let play = Button::new("modern-play-pause")
            .custom(
                ButtonCustomVariant::new(cx)
                    .color(scheme.primary_container.hsla())
                    .foreground(scheme.on_primary_container.hsla())
                    .hover(material::layer(
                        scheme.primary_container.hsla(),
                        scheme.on_primary_container.hsla(),
                        0.08,
                    ))
                    .active(material::layer(
                        scheme.primary_container.hsla(),
                        scheme.on_primary_container.hsla(),
                        0.10,
                    )),
            )
            .bg(scheme.primary_container.hsla())
            .size(px(36.0))
            .rounded(shape::MEDIUM)
            .flex_shrink_0()
            .icon(
                Icon::new(if paused {
                    IconName::Play
                } else {
                    IconName::Pause
                })
                .size(px(18.0)),
            )
            .m3_disabled(!playback_allowed, cx)
            .tooltip(if paused {
                tr().msg_common_play()
            } else {
                tr().msg_common_pause()
            })
            .accessibility_label(if paused {
                tr().msg_common_play()
            } else {
                tr().msg_common_pause()
            })
            .on_click(cx.listener(|this, _, _, cx| {
                this.playback_command(PlaybackAction::PlayPause(this.media.paused), cx);
            }));
        let title = media_name
            .clone()
            .or_else(|| script_name.clone())
            .unwrap_or_else(|| tr().msg_ui_transport_no_media().into());
        let subtitle = script_name.filter(|_| media_name.is_some());
        material::card(1, cx)
            .flex()
            .flex_col()
            .gap(px(8.0))
            .p(px(8.0))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(12.0))
                    .child(play)
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(160.0))
                            .flex()
                            .flex_col()
                            .child(
                                Type::TitleMedium
                                    .apply(div().id("modern-media-name"))
                                    .truncate()
                                    .child(title),
                            )
                            .children(subtitle.map(|script| {
                                Type::BodySmall
                                    .apply(div())
                                    .truncate()
                                    .text_color(scheme.on_surface_variant.hsla())
                                    .child(script)
                            })),
                    )
                    .child(
                        Type::LabelMedium
                            .apply(div())
                            .relative()
                            .flex_shrink_0()
                            .font_features(tabular_figures())
                            .text_color(gpui::transparent_black())
                            .child(time)
                            .child(live::anchor(&self.modern.live.anchors, Slot::Clock)),
                    )
                    // The offset is adjusted often while watching, so it stays
                    // on the page instead of in the media sheet.
                    .child(
                        div()
                            .flex()
                            .flex_shrink_0()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                Type::LabelMedium
                                    .apply(div())
                                    .text_color(scheme.on_surface_variant.hsla())
                                    .child(tr().msg_ui_transport_offset()),
                            )
                            .child(self.media_offset_field(cx)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .child(
                                material::icon_button(
                                    "modern-media-location",
                                    Icon::default().path("rfp/folder-open.svg"),
                                    tr().msg_ui_transport_open_location(),
                                    false,
                                    cx,
                                )
                                .disabled(self.media_resource.is_none())
                                .on_click(
                                    cx.listener(|this, _, _, cx| this.open_media_location(cx)),
                                ),
                            )
                            .child(self.repository_settings_button(cx))
                            .child(self.media_path_buttons(cx))
                            .child(self.auto_skip_button(cx))
                            .child(self.media_loop_button(cx))
                            // The live layer draws the button with its sync progress.
                            .child(
                                div()
                                    .relative()
                                    .size(px(36.0))
                                    .flex_shrink_0()
                                    .child(live::anchor(&self.modern.live.anchors, Slot::Sync)),
                            )
                            .child(
                                material::icon_button(
                                    "modern-media-details",
                                    IconName::Settings2,
                                    tr().msg_ui_transport_media_file(),
                                    self.modern.sheet == Some(Sheet::Media),
                                    cx,
                                )
                                .on_click(cx.listener(
                                    |this, _, window, cx| this.open_sheet(Sheet::Media, window, cx),
                                )),
                            ),
                    ),
            )
            .children(hosted)
    }
}

/// The playback time beside the title: position and duration when both are
/// known.
pub(in crate::app) fn transport_time(cursor: f64, duration: Option<f64>) -> String {
    match (cursor.is_finite(), duration) {
        (true, Some(duration)) if duration.is_finite() => {
            format!("{} / {}", clock(cursor), clock(duration))
        }
        (true, _) => clock(cursor),
        _ => String::new(),
    }
}

/// A time with the same width as `time` in tabular figures. The page lays
/// it out, so it changes only when the number of digits does.
pub(in crate::app) fn time_template(time: &str) -> String {
    time.chars()
        .map(|character| {
            if character.is_ascii_digit() {
                '0'
            } else {
                character
            }
        })
        .collect()
}

pub(super) fn tabular_figures() -> FontFeatures {
    static FEATURES: OnceLock<FontFeatures> = OnceLock::new();
    FEATURES
        .get_or_init(|| FontFeatures(Arc::new(vec![("tnum".into(), 1)])))
        .clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_time_template_keeps_separators_and_only_replaces_digits() {
        assert_eq!(time_template("1:02:05 / 12:48"), "0:00:00 / 00:00");
        assert_eq!(time_template(&transport_time(f64::NAN, None)), "");
    }
}
