//! General settings of the settings window: window behaviour, orientation,
//! error display and logging.

use super::*;

#[derive(Clone, Copy)]
pub(super) enum DiagnosticLogging {
    Ui,
    Json,
}

impl DiagnosticLogging {
    fn label(self) -> String {
        match self {
            Self::Ui => tr().msg_settings_ui_logging(),
            Self::Json => tr().msg_settings_json_logging(),
        }
    }

    fn id(self) -> &'static str {
        match self {
            Self::Ui => "enable-ui-logging",
            Self::Json => "enable-json-logging",
        }
    }

    fn enabled(self, mut options: crate::logging::Preferences) -> bool {
        *self.preference_mut(&mut options)
    }

    fn preference_mut(self, options: &mut crate::logging::Preferences) -> &mut bool {
        match self {
            Self::Ui => &mut options.ui,
            Self::Json => &mut options.json,
        }
    }
}

impl ShortcutEditor {
    pub(super) fn integration_range_control(&self, cx: &Context<Self>) -> impl IntoElement {
        let player = self.player.clone();
        let checked = player
            .upgrade()
            .is_some_and(|player| player.read(cx).per_integration_device_range);
        let editor = cx.entity().downgrade();
        let checkbox = material_checkbox(cx, "per-integration-device-range", checked).on_change(
            move |checked, _, window, cx| {
                let _ = player.update(cx, |player, cx| {
                    player.set_per_integration_device_range(
                        checked == CheckboxState::Checked,
                        window,
                        cx,
                    );
                    cx.notify();
                });
                let _ = editor.update(cx, |_, cx| cx.notify());
            },
        );
        window_setting_row(
            cx,
            "integration-device-range-setting",
            tr().msg_settings_integration_range(),
            checkbox,
            true,
            false,
        )
        .tooltip(|window, cx| {
            Tooltip::new(tr().msg_settings_integration_range_description()).build(window, cx)
        })
    }

    pub(super) fn stacking_control(&self, wayland: bool, cx: &Context<Self>) -> impl IntoElement {
        let player = self.player.clone();
        let (supported, checked) = player.upgrade().map_or((false, false), |player| {
            let stacking = &player.read(cx).window_stacking;
            (stacking.supported(), stacking.always_on_top)
        });
        let editor = cx.entity().downgrade();
        let description = move || {
            if supported {
                tr().msg_settings_always_on_top_description()
            } else if wayland {
                tr().msg_settings_stacking_compositor()
            } else {
                tr().msg_settings_stacking_desktop()
            }
        };
        let checkbox = material_checkbox(cx, "window-always-on-top", checked).on_change(
            move |checked, _, _, cx| {
                let _ = player.update(cx, |player, cx| {
                    if let Err(error) = player
                        .window_stacking
                        .set(checked == CheckboxState::Checked)
                    {
                        player
                            .errors
                            .report(tr().msg_settings_always_on_top_error(&error).into());
                    }
                    cx.notify();
                });
                let _ = editor.update(cx, |_, cx| cx.notify());
            },
        );
        window_setting_row(
            cx,
            "window-stacking-setting",
            tr().msg_settings_always_on_top(),
            checkbox,
            supported,
            wayland,
        )
        .tooltip(move |window, cx| Tooltip::new(description()).build(window, cx))
    }

    pub(super) fn background_fps_control(&self, cx: &Context<Self>) -> impl IntoElement {
        let player = self.player.clone();
        let editor = cx.entity().downgrade();
        let checked = player
            .upgrade()
            .is_some_and(|player| player.read(cx).throttle_background_fps);
        let checkbox = material_checkbox(cx, "throttle-background-fps", checked).on_change(
            move |checked, _, _, cx| {
                let _ = player.update(cx, |player, cx| {
                    player.throttle_background_fps = checked == CheckboxState::Checked;
                    let interval = player
                        .throttle_background_fps
                        .then_some(std::time::Duration::from_micros(33_333));
                    let _ = player.main_window.update(cx, |_, window, _| {
                        window.set_inactive_frame_interval(interval);
                    });
                    cx.notify();
                });
                let _ = editor.update(cx, |_, cx| cx.notify());
            },
        );
        window_setting_row(
            cx,
            "background-fps-setting",
            tr().msg_settings_background_fps(),
            checkbox,
            true,
            false,
        )
        .tooltip(|window, cx| {
            Tooltip::new(tr().msg_settings_background_fps_description()).build(window, cx)
        })
    }

    pub(super) fn resize_control(&self, wayland: bool, cx: &Context<Self>) -> impl IntoElement {
        let player = self.player.clone();
        let editor = cx.entity().downgrade();
        let (supported, checked) = player.upgrade().map_or((false, false), |player| {
            let resize = &player.read(cx).window_resize;
            (resize.supported(), resize.enabled)
        });
        let checkbox = material_checkbox(cx, "window-allow-resize", checked).on_change(
            move |checked, _, _, cx| {
                let _ = player.update(cx, |player, cx| {
                    player.window_resize.enabled = checked == CheckboxState::Checked;
                    if !player.window_resize.enabled {
                        player.window_resize.height = None;
                    }
                    player.fitted_size = None;
                    cx.notify();
                });
                let _ = editor.update(cx, |_, cx| cx.notify());
            },
        );
        window_setting_row(
            cx,
            "window-resize-setting",
            tr().msg_settings_allow_resize(),
            checkbox,
            supported,
            wayland,
        )
        .when(wayland, |row| {
            row.tooltip(|window, cx| {
                Tooltip::new(tr().msg_settings_resize_compositor()).build(window, cx)
            })
        })
    }

    pub(super) fn location_control(&self, wayland: bool, cx: &Context<Self>) -> impl IntoElement {
        let player = self.player.clone();
        let (supported, checked) = player.upgrade().map_or((false, false), |player| {
            let player = player.read(cx);
            (
                player.window_position_supported,
                player.window_location.remember,
            )
        });
        let editor = cx.entity().downgrade();
        let description = move || {
            if supported {
                tr().msg_settings_remember_location_description()
            } else {
                tr().msg_settings_location_compositor()
            }
        };
        let checkbox = material_checkbox(cx, "remember-window-location", checked).on_change(
            move |checked, _, _, cx| {
                let _ = player.update(cx, |player, cx| {
                    player.window_location.remember = checked == CheckboxState::Checked;
                    cx.notify();
                });
                let _ = editor.update(cx, |_, cx| cx.notify());
            },
        );
        window_setting_row(
            cx,
            "window-location-setting",
            tr().msg_settings_remember_location(),
            checkbox,
            supported,
            wayland,
        )
        .tooltip(move |window, cx| Tooltip::new(description()).build(window, cx))
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    pub(super) fn mcp_control(&self, cx: &Context<Self>) -> impl IntoElement {
        let editor = cx.entity().downgrade();
        let player = self.player.clone();
        let label = tr().msg_settings_enable_mcp();
        general_row(cx, &label, px(18.0)).child(
            material_checkbox(cx, "mcp-enabled", crate::mcp::enabled(cx))
                .accessibility_label(label)
                .on_change(move |checked, _, _, cx| {
                    if let Err(error) =
                        crate::mcp::set_enabled(checked == CheckboxState::Checked, cx)
                    {
                        let _ = player.update(cx, |player, cx| {
                            player
                                .errors
                                .report(tr().msg_settings_mcp_error(error.to_string()).into());
                            cx.notify();
                        });
                    }
                    let _ = editor.update(cx, |_, cx| cx.notify());
                }),
        )
    }

    pub(super) fn language_control(&self, cx: &Context<Self>) -> impl IntoElement {
        let tr = crate::i18n::tr();
        let (language, region) = tr.preferences().clone();
        let system = tr.msg_language_system(crate::i18n::system_language().language_name());
        let label = match language.tag() {
            None => system.clone(),
            Some(_) => tr.language().language_name().to_owned(),
        };
        let choices = std::iter::once((crate::i18n::Preference::System, system)).chain(
            crate::i18n::L10n::iter().map(|lang| {
                (
                    crate::i18n::Preference::Tag(lang.to_string()),
                    lang.language_name().to_owned(),
                )
            }),
        );
        let choices: Vec<_> = choices.collect();
        let editor = cx.entity().downgrade();
        let focus = self.language_focus.clone();
        let name = tr.msg_language_setting();
        general_row(cx, &name, px(24.0))
            .child(
                general_selector(cx, "interface-language", name.clone(), label, px(120.0))
                    .track_focus(&focus)
                    .dropdown_menu(move |menu, _, _| {
                        let editor = editor.clone();
                        let region = region.clone();
                        choice_items(
                            menu,
                            choices.clone(),
                            |choice| *choice == language,
                            move |choice, window, cx| {
                                crate::i18n::apply(choice, region.clone());
                                window.refresh();
                                cx.refresh_windows();
                                let _ = editor.update(cx, |_, cx| cx.notify());
                            },
                        )
                    })
                    .on_open_change(restore_selector_focus(focus)),
            )
            .id("interface-language-setting")
            .tooltip(|window, cx| {
                Tooltip::new(crate::i18n::tr().msg_language_setting_description()).build(window, cx)
            })
    }

    pub(super) fn regional_format_control(&self, cx: &Context<Self>) -> impl IntoElement {
        let tr = crate::i18n::tr();
        let (language, region) = tr.preferences().clone();
        let system = tr.msg_regional_format_system(
            crate::i18n::system_region().unwrap_or_else(|| tr.language().to_string()),
        );
        let label = match region.tag() {
            None => system.clone(),
            Some(tag) => crate::i18n::regional_sample(tag),
        };
        let choices: Vec<_> = std::iter::once((crate::i18n::Preference::System, system))
            .chain(crate::i18n::REGIONAL_FORMATS.iter().map(|&tag| {
                (
                    crate::i18n::Preference::Tag(tag.to_owned()),
                    crate::i18n::regional_sample(tag),
                )
            }))
            .collect();
        let editor = cx.entity().downgrade();
        let focus = self.regional_format_focus.clone();
        let name = tr.msg_regional_format_setting();
        general_row(cx, &name, px(24.0))
            .child(
                general_selector(cx, "regional-format", name.clone(), label, px(120.0))
                    .track_focus(&focus)
                    .dropdown_menu(move |menu, _, _| {
                        let editor = editor.clone();
                        let language = language.clone();
                        choice_items(
                            menu,
                            choices.clone(),
                            |choice| *choice == region,
                            move |choice, window, cx| {
                                crate::i18n::apply(language.clone(), choice);
                                window.refresh();
                                cx.refresh_windows();
                                let _ = editor.update(cx, |_, cx| cx.notify());
                            },
                        )
                    })
                    .on_open_change(restore_selector_focus(focus)),
            )
            .id("regional-format-setting")
            .tooltip(|window, cx| {
                Tooltip::new(crate::i18n::tr().msg_regional_format_setting_description())
                    .build(window, cx)
            })
    }

    pub(super) fn orientation_control(&self, cx: &Context<Self>) -> impl IntoElement {
        let orientation = self
            .player
            .upgrade()
            .map_or(AppOrientation::default(), |player| {
                player.read(cx).orientation
            });
        let width = if orientation == AppOrientation::Vertical {
            px(64.0)
        } else {
            px(76.0)
        };
        let player = self.player.clone();
        let editor = cx.entity().downgrade();
        let focus = self.orientation_focus.clone();
        let name = if crate::app::ui::Interface::modern(cx) {
            tr().msg_settings_orientation_modern()
        } else {
            tr().msg_settings_orientation()
        };
        general_row(cx, &name, px(24.0)).child(
            general_selector(
                cx,
                "app-orientation",
                name.clone(),
                orientation.label(),
                width,
            )
            .track_focus(&focus)
            .dropdown_menu(move |menu, _, _| {
                let player = player.clone();
                let editor = editor.clone();
                choice_items(
                    menu,
                    [AppOrientation::Horizontal, AppOrientation::Vertical]
                        .map(|choice| (choice, choice.label())),
                    |&choice| choice == orientation,
                    move |choice, _, cx| {
                        let _ = player.update(cx, |player, cx| {
                            player.orientation = choice;
                            cx.notify();
                        });
                        let _ = editor.update(cx, |_, cx| cx.notify());
                    },
                )
            })
            .on_open_change(restore_selector_focus(focus)),
        )
    }

    pub(super) fn error_display_control(&self, cx: &Context<Self>) -> impl IntoElement {
        let mode = self
            .player
            .upgrade()
            .map_or(ErrorDisplay::default(), |player| {
                player.read(cx).errors.mode
            });
        let player = self.player.clone();
        let editor = cx.entity().downgrade();
        let focus = self.error_display_focus.clone();
        let name = tr().msg_settings_show_errors();
        general_row(cx, &name, px(24.0)).child(
            general_selector(cx, "show-errors-as", name.clone(), mode.label(), px(72.0))
                .track_focus(&focus)
                .dropdown_menu(move |menu, _, _| {
                    let player = player.clone();
                    let editor = editor.clone();
                    choice_items(
                        menu,
                        [
                            ErrorDisplay::None,
                            ErrorDisplay::Dialog,
                            ErrorDisplay::Snackbar,
                        ]
                        .map(|choice| (choice, choice.label())),
                        |&choice| choice == mode,
                        move |choice, _, cx| {
                            let _ = player.update(cx, |player, cx| {
                                player.errors.mode = choice;
                                cx.notify();
                            });
                            let _ = editor.update(cx, |_, cx| cx.notify());
                        },
                    )
                })
                .on_open_change(restore_selector_focus(focus)),
        )
    }

    pub(super) fn update_check_control(&self, cx: &Context<Self>) -> impl IntoElement {
        let player = self.player.clone();
        let editor = cx.entity().downgrade();
        let label = tr().msg_settings_check_updates();
        let checked = player
            .upgrade()
            .is_some_and(|player| player.read(cx).updates.check_on_startup);
        general_row(cx, &label, px(18.0)).child(
            material_checkbox(cx, "check-for-updates", checked)
                .accessibility_label(label)
                .on_change(move |state, _, _, cx| {
                    let _ = player.update(cx, |player, _| {
                        player.updates.check_on_startup = state == CheckboxState::Checked;
                    });
                    let _ = editor.update(cx, |_, cx| cx.notify());
                }),
        )
    }

    pub(super) fn update_channel_control(&self, cx: &Context<Self>) -> impl IntoElement {
        use rfp_adapters::update::UpdateChannel;

        let current = self
            .player
            .upgrade()
            .map_or(UpdateChannel::default(), |player| {
                player.read(cx).updates.channel
            });
        let player = self.player.clone();
        let editor = cx.entity().downgrade();
        let focus = self.update_channel_focus.clone();
        let name = tr().msg_settings_update_channel();
        general_row(cx, &name, px(24.0)).child(
            general_selector(
                cx,
                "update-channel",
                name.clone(),
                update_channel_label(current),
                px(84.0),
            )
            .track_focus(&focus)
            .dropdown_menu(move |menu, _, _| {
                let player = player.clone();
                let editor = editor.clone();
                choice_items(
                    menu,
                    UpdateChannel::ALL.map(|channel| (channel, update_channel_label(channel))),
                    |&channel| channel == current,
                    move |channel, _, cx| {
                        let _ = player.update(cx, |player, _| {
                            player.updates.channel = channel;
                        });
                        let _ = editor.update(cx, |_, cx| cx.notify());
                    },
                )
            })
            .on_open_change(restore_selector_focus(focus)),
        )
    }

    pub(super) fn log_level_control(&self, cx: &Context<Self>) -> impl IntoElement {
        use crate::logging::LogLevel;

        let current = self
            .player
            .upgrade()
            .map_or(LogLevel::default(), |player| player.read(cx).logging.level);
        let player = self.player.clone();
        let editor = cx.entity().downgrade();
        let focus = self.log_level_focus.clone();
        let name = tr().msg_settings_log_level();
        general_row(cx, &name, px(24.0)).child(
            general_selector(
                cx,
                "log-level",
                name.clone(),
                log_level_label(current),
                px(100.0),
            )
            .track_focus(&focus)
            .dropdown_menu(move |menu, _, _| {
                let player = player.clone();
                let editor = editor.clone();
                choice_items(
                    menu,
                    LogLevel::ALL.map(|level| (level, log_level_label(level))),
                    |&level| level == current,
                    move |level, _, cx| {
                        let _ = player.update(cx, |player, _| {
                            log::info!("Changing log level to {}", level.label());
                            player.logging.level = level;
                            player.logging.apply();
                        });
                        let _ = editor.update(cx, |_, cx| cx.notify());
                    },
                )
            })
            .on_open_change(restore_selector_focus(focus)),
        )
    }

    pub(super) fn diagnostic_control(
        &self,
        cx: &Context<Self>,
        kind: DiagnosticLogging,
    ) -> impl IntoElement {
        let player = self.player.clone();
        let editor = cx.entity().downgrade();
        let label = kind.label();
        let checked = player
            .upgrade()
            .is_some_and(|player| kind.enabled(player.read(cx).logging));
        general_row(cx, &label, px(18.0)).child(
            material_checkbox(cx, kind.id(), checked)
                .accessibility_label(label)
                .on_change(move |state, _, _, cx| {
                    let _ = player.update(cx, |player, _| {
                        *kind.preference_mut(&mut player.logging) = state == CheckboxState::Checked;
                        player.logging.apply();
                    });
                    let _ = editor.update(cx, |_, cx| cx.notify());
                }),
        )
    }
}

fn window_setting_row(
    cx: &gpui::App,
    id: &'static str,
    label: String,
    checkbox: Checkbox,
    supported: bool,
    wayland: bool,
) -> gpui::Stateful<gpui::Div> {
    let compositor_controlled = wayland && !supported;
    let modern = crate::app::ui::Interface::modern(cx);
    let scheme = crate::app::ui::style::Style::get(cx).scheme;
    let palette = Palette::get(cx);
    general_row(cx, &label, px(18.0))
        .id(id)
        .when(!supported, |row| {
            row.text_color(palette.tone(0x666666, 0xb0b0b0))
        })
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(12.0))
                .flex_shrink_0()
                .child(
                    checkbox
                        .disabled(!supported)
                        .accessibility_label(if compositor_controlled {
                            tr().msg_settings_compositor_controlled(&label)
                        } else {
                            label.clone()
                        })
                        .when(!supported, |checkbox| {
                            checkbox.opacity(0.5).cursor_default()
                        }),
                )
                .when(compositor_controlled, |row| {
                    row.child(
                        div()
                            .flex_shrink_0()
                            .px(px(5.0))
                            .rounded(px(3.0))
                            .bg(palette.tone(0xe8e8e8, 0x474747))
                            .text_size(px(10.0))
                            .line_height(px(14.0))
                            .when(modern, |badge| {
                                badge
                                    .px(px(10.0))
                                    .py(px(4.0))
                                    .rounded_full()
                                    .bg(scheme.surface_container_high.hsla())
                                    .text_color(scheme.on_surface_variant.hsla())
                            })
                            .child(tr().msg_settings_compositor_badge()),
                    )
                }),
        )
}

/// In the mixer interface a settings page sits on a Material card.
pub(super) fn material_card(body: gpui::Div, cx: &gpui::App) -> gpui::Div {
    if crate::app::ui::Interface::modern(cx) {
        body.rounded(px(12.0))
            .bg(crate::app::ui::style::Style::get(cx).container(2))
    } else {
        body
    }
}

/// A General page row: a label and its control. The mixer interface lays
/// it out as a Material 3 list row, the classic one as the original form.
pub(super) fn general_row(cx: &gpui::App, label: &str, height: Pixels) -> gpui::Div {
    if crate::app::ui::Interface::modern(cx) {
        return div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(16.0))
            .min_h(px(64.0))
            .py(px(8.0))
            .px(px(16.0))
            .text_size(px(15.0))
            .child(div().flex_1().min_w_0().child(label.to_owned()));
    }
    div()
        .flex()
        .h(height)
        .items_center()
        .gap(px(10.0))
        .child(tr().msg_settings_row_label(label))
}

fn update_channel_label(channel: rfp_adapters::update::UpdateChannel) -> String {
    use rfp_adapters::update::UpdateChannel;

    match channel {
        UpdateChannel::Stable => tr().msg_settings_update_stable(),
        UpdateChannel::Prerelease => tr().msg_settings_update_prerelease(),
    }
}

/// The name of a log level, also used by the debug log action.
pub(super) fn log_level_label(level: LogLevel) -> String {
    match level {
        LogLevel::Trace => tr().msg_settings_log_trace(),
        LogLevel::Debug => tr().msg_settings_log_debug(),
        LogLevel::Info => tr().msg_settings_log_info(),
        LogLevel::Warn => tr().msg_settings_log_warn(),
        LogLevel::Error => tr().msg_settings_log_error(),
        LogLevel::Fatal => tr().msg_settings_log_fatal(),
        LogLevel::Off => tr().msg_common_off(),
    }
}

fn general_selector(
    cx: &gpui::App,
    id: &'static str,
    name: impl Into<SharedString>,
    value: impl Into<SharedString>,
    width: Pixels,
) -> Button {
    let (name, value) = (name.into(), value.into());
    if crate::app::ui::Interface::modern(cx) {
        let scheme = crate::app::ui::style::Style::get(cx).scheme;
        return Button::new(id)
            .text()
            .h(px(40.0))
            .min_w(px(152.0))
            .px(px(16.0))
            .rounded(px(12.0))
            .bg(scheme.surface_container_high.hsla())
            .text_color(scheme.on_surface.hsla())
            .accessibility_label(name)
            .child(
                div()
                    .flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .gap(px(12.0))
                    .child(value)
                    .child(Icon::new(IconName::ChevronDown).size(px(18.0))),
            );
    }
    Button::new(id)
        .text()
        .h(px(23.0))
        .w(width)
        .px_0()
        .rounded(px(0.0))
        .border_b_1()
        .border_color(rgb(0x888888))
        .accessibility_label(name)
        .child(
            div()
                .flex()
                .w_full()
                .items_center()
                .justify_between()
                .text_size(px(13.0))
                .child(value)
                .child(Icon::new(IconName::ChevronDown).size(px(8.0))),
        )
}
