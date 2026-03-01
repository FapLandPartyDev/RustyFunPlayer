//! Main window layout: pane sizing, the axis editor and the root render.

use gpui::{Context, IntoElement, Pixels, Render, Window, canvas, div, prelude::*, px, size};
use gpui_component::{ActiveTheme, Icon};
use rfp_adapters::playback::PlaybackAction;

use crate::i18n::tr;

use super::{
    NARROW_PANE_WIDTH, Player, TITLE_HEIGHT, axis,
    settings::AppOrientation,
    theme, ui,
    widgets::{self, motion::Disclosure, toolbar_button},
    window_resize,
};

impl Player {
    pub(super) fn side_by_side(&self, width: Pixels) -> bool {
        self.orientation == AppOrientation::Horizontal && width >= px(1100.0)
    }

    pub(super) fn pane_width(&self, window: &Window) -> Pixels {
        let width = window_resize::content_width(window);
        if self.side_by_side(width) {
            width / 2.0
        } else {
            width
        }
    }

    pub(super) fn axis_columns(&self, window: &Window) -> u16 {
        let width = self.pane_width(window);
        if width >= px(550.0) {
            3
        } else if width >= NARROW_PANE_WIDTH {
            2
        } else {
            1
        }
    }

    pub(super) fn workspace_size(&self, cx: &Context<Self>) -> impl IntoElement {
        let player = cx.entity().downgrade();
        let previous = self.fitted_size;
        let orientation = self.orientation;
        let width = orientation.width();
        canvas(
            move |bounds, window, cx| {
                let desired = bounds.size.height + TITLE_HEIGHT;
                let height = window
                    .display(cx)
                    .map_or(desired, |display| {
                        desired.min(display.visible_bounds().size.height)
                    })
                    .max(px(300.0))
                    .ceil();
                let desired = window_resize::outer_size(window, size(width, height));
                if previous == Some((orientation, desired)) {
                    return;
                }
                window.defer(cx, move |window, cx| {
                    let _ = player.update(cx, |player, cx| {
                        let previous = player.fitted_size.replace((orientation, desired));
                        let current = window.viewport_size();
                        if window.is_maximized() || window.is_fullscreen() {
                            return;
                        }
                        let orientation_changed =
                            previous.is_some_and(|(fitted, _)| fitted != orientation);
                        let fits_previous_content = previous.is_none_or(|(_, fitted)| {
                            (current.width - fitted.width).abs() < px(2.0)
                                && (current.height - fitted.height).abs() < px(2.0)
                        });
                        if player.window_resize.supported() {
                            if let Err(error) = player.window_resize.apply(window, width) {
                                player
                                    .errors
                                    .report(tr().msg_ui_window_resize_failed(&error).into());
                                cx.notify();
                            }
                            player.window_resize.observe(window);
                            if !player.window_resize.enabled {
                                // X11 acknowledges resizes asynchronously. A
                                // disclosure can request another height before
                                // the previous one reaches the viewport.
                                window.resize(desired);
                            } else if orientation_changed {
                                window.resize(size(desired.width, current.height));
                            }
                        } else if current != desired
                            && (orientation_changed || fits_previous_content)
                        {
                            window.resize(desired);
                        }
                    });
                });
            },
            |_, (), _, _| {},
        )
        .absolute()
        .inset_0()
    }
}

impl Player {
    pub(super) fn axis_editor(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let palette = theme::Palette::get(cx);
        let selection = self
            .selection_started
            .filter(|_| !cx.reduce_motion())
            .map_or_else(axis::Selection::settled, |started| {
                axis::Selection::at(started.elapsed())
            });
        if !selection.complete() {
            window.request_animation_frame();
        }
        let selected = &self.axes[self.selected];
        let friendly_name = crate::app::axis::friendly_name(&selected.friendly_name);
        let invert_script = selected.settings.invert_script;
        let selected_axis = selected.id;
        let disclosure = Disclosure::new("axis-disclosure", self.axis_expanded, window, cx);
        let settings_label = if self.axis_expanded {
            tr().msg_ui_axis_settings_close()
        } else {
            tr().msg_ui_axis_settings_open()
        };
        div()
            .id("axis-editor")
            .on_key_down(cx.listener(Self::axis_key_down))
            .on_drop::<gpui::ExternalPaths>(
                cx.listener(|this, paths, _, cx| this.drop_script(paths, this.selected, cx)),
            )
            .rounded(px(2.0))
            .shadow_sm()
            .bg(cx.theme().background)
            .child(
                div()
                    .id("axis-tabs")
                    .role(gpui::Role::TabList)
                    .aria_orientation(gpui::Orientation::Horizontal)
                    .flex()
                    .flex_wrap()
                    .min_h(px(36.0))
                    .bg(palette.toolbar())
                    .children(self.axes.iter().enumerate().map(|(index, axis)| {
                        axis::tab(
                            index,
                            axis,
                            self.selected == index,
                            selection,
                            cx.entity(),
                            palette,
                        )
                        .on_drop::<gpui::ExternalPaths>(cx.listener(move |this, paths, _, cx| {
                            this.drop_script(paths, index, cx);
                        }))
                        .on_mouse_down(
                            gpui::MouseButton::Left,
                            cx.listener(move |this, _, window, cx| {
                                this.select_axis(index, window, cx);
                            }),
                        )
                        .on_click(cx.listener(
                            move |this, event, window, cx| {
                                // Mouse selection already happened on down.
                                // Release must not undo a keyboard selection
                                // made while the button was held.
                                if !matches!(event, gpui::ClickEvent::Mouse(_)) {
                                    this.select_axis(index, window, cx);
                                }
                            },
                        ))
                    })),
            )
            .child(
                div()
                    .flex()
                    .h(px(36.0))
                    .items_center()
                    .bg(palette.toolbar())
                    .text_size(px(14.0))
                    .font_weight(gpui::FontWeight::BOLD)
                    .text_color(palette.mid)
                    .child(self.script_menu(cx))
                    .child(
                        toolbar_button(
                            "axis-invert",
                            Icon::default()
                                .path("rfp/flip-vertical.svg")
                                .text_color(if invert_script {
                                    palette.tone(0x008c1a, 0x6ecc52)
                                } else {
                                    palette.tone(0x000000, 0xffffff)
                                })
                                .opacity(if invert_script { 1.0 } else { 0.56 }),
                            20.0,
                        )
                        .toggled(invert_script)
                        .tooltip(tr().msg_ui_mixer_invert_script())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.playback_command(
                                PlaybackAction::ToggleAxisInvert(selected_axis),
                                cx,
                            );
                        })),
                    )
                    .child(self.motion_popups(cx))
                    .child(div().flex_1())
                    .child(
                        div()
                            .mr(px(10.0))
                            .font_features(widgets::all_small_caps())
                            .min_w_0()
                            .truncate()
                            .child(friendly_name),
                    )
                    .child(
                        toolbar_button("axis-settings-expand", disclosure.icon(), 24.0)
                            .tooltip(settings_label.clone())
                            .accessibility_label(settings_label)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.axis_expanded = !this.axis_expanded;
                                cx.notify();
                            })),
                    ),
            )
            .children(disclosure.body(|| self.axis_adjustments(window, cx)))
    }
}

impl Render for Player {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.present_errors(window, cx);
        let chapters = self
            .axes
            .iter()
            .find_map(|axis| axis.resource.as_ref()?.chapters.clone());
        let bookmarks = self
            .axes
            .iter()
            .find_map(|axis| axis.resource.as_ref()?.bookmarks.clone());
        let modern = ui::Interface::get(cx).settings.style == ui::InterfaceStyle::Modern;
        self.markers.update(cx, |markers, _| {
            markers.update(
                chapters,
                bookmarks,
                self.media.duration.unwrap_or(f64::NAN),
                self.cursor,
            );
            // The modern live layer draws the position over the strip.
            markers.draw_scrubber_elsewhere(modern);
        });
        let root = div();
        #[cfg(target_os = "linux")]
        let root = root.children(
            self.shortcuts
                .read(cx)
                .focused_mouse
                .as_ref()
                .map(|mouse| mouse.listeners()),
        );
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        let root = root.on_mouse_up(
            gpui::MouseButton::Left,
            cx.listener(|player, event: &gpui::MouseUpEvent, _, cx| {
                if player
                    .serial_popup
                    .is_some_and(|(_, anchor)| !anchor.contains(&event.position))
                {
                    player.close_serial_popup(cx);
                }
            }),
        );
        match ui::Interface::get(cx).settings.style {
            ui::InterfaceStyle::Classic => self.classic(root, window, cx),
            ui::InterfaceStyle::Unset => self.welcome(root, window, cx),
            // The page is a cached view of its own; playback redraws only
            // the live layer above it.
            ui::InterfaceStyle::Modern => root
                .size_full()
                .child(self.modern_layers(cx))
                .into_any_element(),
        }
    }
}
