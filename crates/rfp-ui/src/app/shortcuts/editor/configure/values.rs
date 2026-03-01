//! Dialogs that edit text, boolean, debug log, named flag and choice values.

use super::*;

impl ShortcutEditor {
    pub(super) fn configure_text(
        &self,
        selected: usize,
        index: usize,
        setting: native::TextSetting,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let action = &self.shortcuts.read(cx).settings.buttons[selected].actions[index];
        let inline = setting.targeted
            || matches!(
                action.name.as_str(),
                "Media::Path::Set" | "Shortcut::Enabled::Toggle"
            );
        let initial = action.axis_text().map_or_else(
            || action.text().unwrap_or_default().to_owned(),
            |setting| setting.text.clone(),
        );
        let field = cx.new(|cx| InputState::new(window, cx).default_value(initial));
        cx.subscribe(&field, move |this, field, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                let text = field.read(cx).value();
                this.shortcuts.update(cx, |state, cx| {
                    let action = &mut state.settings.buttons[selected].actions[index];
                    action.value = if native::server_endpoint_setting(&action.name) {
                        rfp_adapters::sources::media_server::normalize_endpoint(text.as_str())
                            .ok()
                            .map(|_| ActionValue::Text(text.to_string()))
                    } else if setting.targeted {
                        Some(ActionValue::AxisText(AxisTextValue {
                            axis: action.axis_text().and_then(|setting| setting.axis),
                            text: text.to_string(),
                        }))
                    } else {
                        Some(ActionValue::Text(text.to_string()))
                    };
                    cx.notify();
                });
            }
        })
        .detach();
        let native::TextSetting {
            label,
            hint,
            targeted,
        } = setting;
        let axes = targeted.then(|| self.axis_targets(cx));
        let shortcuts = self.shortcuts.clone();
        window.open_modal(cx, move |dialog, window, cx| {
            let input = if inline {
                compact::text(&field, label.clone(), window, cx).into_any_element()
            } else {
                Input::new(&field)
                    .small()
                    .aria_label(label.clone())
                    .into_any_element()
            };
            let body = compact::form(inline);
            let body = if let Some(axes) = &axes {
                let action = &shortcuts.read(cx).settings.buttons[selected].actions[index];
                let axis = action.axis_text().and_then(|setting| setting.axis);
                let shortcuts = shortcuts.clone();
                body.child(target_axis_row(
                    axis.map(|axis| axis.to_string()),
                    axes.clone(),
                    Some(tr().msg_shortcut_target_axis()),
                    None,
                    targeted,
                    move |target, cx| {
                        shortcuts.update(cx, |state, cx| {
                            let action = &mut state.settings.buttons[selected].actions[index];
                            let mut setting = action.axis_text().cloned().unwrap_or_default();
                            setting.axis = target.and_then(|axis| axis.parse().ok());
                            action.value = Some(ActionValue::AxisText(setting));
                            cx.notify();
                        });
                    },
                ))
            } else {
                body
            };
            let body = if inline {
                body.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(tr().msg_settings_row_label(&label))
                        .child(div().flex_1().min_w_0().child(input)),
                )
            } else {
                body.child(label.clone()).child(input)
            };
            dialog
                .centered()
                .w(if inline {
                    compact::path_width(&field, window, cx)
                } else {
                    px(if hint.is_some() { 360.0 } else { 220.0 })
                })
                .child(body.when_some(hint.clone(), |body, hint| body.child(hint)))
                .on_ok(|_, _, _| false)
        });
    }

    pub(super) fn configure_boolean(
        &self,
        selected: usize,
        index: usize,
        label: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let caption: gpui::SharedString = tr().msg_settings_row_label(&label).into();
        let font_size = px(13.0);
        let text_run = window.text_style().to_run(caption.len());
        let caption_width = window
            .text_system()
            .shape_line(caption.clone(), font_size, &[text_run], None)
            .width;
        let width = (caption_width + px(70.0)).clamp(px(220.0), px(340.0));
        let shortcuts = self.shortcuts.clone();
        window.open_modal(cx, move |dialog, _, cx| {
            let action = &shortcuts.read(cx).settings.buttons[selected].actions[index];
            let checked = action.boolean().unwrap_or_default();
            let shortcuts = shortcuts.clone();
            dialog
                .centered()
                .w(width)
                .child(
                    div()
                        .min_h(px(27.0))
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(div().min_w_0().text_size(font_size).child(caption.clone()))
                        .child(
                            material_checkbox(cx, "shortcut-boolean", checked)
                                .accessibility_label(label.clone())
                                .on_change(move |checked, _, _, cx| {
                                    shortcuts.update(cx, |state, cx| {
                                        let enabled = checked == CheckboxState::Checked;
                                        state.settings.buttons[selected].actions[index].value =
                                            Some(ActionValue::Boolean(enabled));
                                        cx.notify();
                                    });
                                }),
                        ),
                )
                .on_ok(|_, _, _| false)
        });
    }

    pub(super) fn configure_debug_log(
        &self,
        selected: usize,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let action = &self.shortcuts.read(cx).settings.buttons[selected].actions[index];
        let message = action
            .debug_log()
            .map_or_else(String::new, |log| log.message.clone());
        let field = cx.new(|cx| InputState::new(window, cx).default_value(message));
        cx.subscribe(&field, move |editor, field, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                let message = field.read(cx).value().to_string();
                editor.shortcuts.update(cx, |state, cx| {
                    state.settings.buttons[selected].actions[index]
                        .edit_debug_log(|log| log.message = message);
                    cx.notify();
                });
            }
        })
        .detach();
        let shortcuts = self.shortcuts.clone();
        window.open_modal(cx, move |dialog, window, cx| {
            let action = &shortcuts.read(cx).settings.buttons[selected].actions[index];
            let level = action.debug_log().map_or(LogLevel::Info, |log| log.level);
            let shortcuts = shortcuts.clone();
            let picker = Button::new("shortcut-debug-log-level")
                .small()
                .outline()
                .label(log_level_label(level))
                .accessibility_label(tr().msg_settings_log_level())
                .dropdown_menu(move |menu, _, _| {
                    let shortcuts = shortcuts.clone();
                    choice_items(
                        menu,
                        LogLevel::ALL
                            .into_iter()
                            .filter(|&level| level != LogLevel::Off)
                            .map(|choice| (choice, log_level_label(choice))),
                        |&choice| level == choice,
                        move |choice, _, cx| {
                            shortcuts.update(cx, |state, cx| {
                                state.settings.buttons[selected].actions[index]
                                    .edit_debug_log(|log| log.level = choice);
                                cx.notify();
                            });
                        },
                    )
                });
            dialog
                .centered()
                .w(px(294.0))
                .child(
                    compact::form(true)
                        .child(number_row(&tr().msg_settings_log_level(), picker, true))
                        .child(number_row(
                            &tr().msg_shortcut_message(),
                            compact::text(&field, tr().msg_shortcut_message(), window, cx),
                            true,
                        )),
                )
                .on_ok(|_, _, _| false)
        });
    }

    pub(super) fn configure_named_flag(
        &self,
        selected: usize,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let action = &self.shortcuts.read(cx).settings.buttons[selected].actions[index];
        let name = action
            .named_flag()
            .map_or_else(String::new, |flag| flag.name.clone());
        let field = cx.new(|cx| InputState::new(window, cx).default_value(name));
        cx.subscribe(&field, move |editor, field, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                let name = field.read(cx).value().to_string();
                editor.shortcuts.update(cx, |state, cx| {
                    state.settings.buttons[selected].actions[index]
                        .edit_named_flag(|flag| flag.name = name);
                    cx.notify();
                });
            }
        })
        .detach();
        let shortcuts = self.shortcuts.clone();
        window.open_modal(cx, move |dialog, window, cx| {
            let checked = shortcuts.read(cx).settings.buttons[selected].actions[index]
                .named_flag()
                .is_some_and(|flag| flag.enabled);
            let toggle = shortcuts.clone();
            dialog
                .centered()
                .w(px(294.0))
                .child(
                    compact::form(true)
                        .child(number_row(
                            &tr().msg_shortcut_target_shortcut_name(),
                            compact::text(
                                &field,
                                tr().msg_shortcut_target_shortcut_name(),
                                window,
                                cx,
                            ),
                            true,
                        ))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(10.0))
                                .h(px(26.0))
                                .child(tr().msg_settings_row_label(tr().msg_common_enabled()))
                                .child(
                                    material_checkbox(cx, "shortcut-named-enabled", checked)
                                        .accessibility_label(tr().msg_common_enabled())
                                        .on_change(move |value, _, _, cx| {
                                            toggle.update(cx, |state, cx| {
                                                state.settings.buttons[selected].actions[index]
                                                    .edit_named_flag(|flag| {
                                                        flag.enabled =
                                                            value == CheckboxState::Checked;
                                                    });
                                                cx.notify();
                                            });
                                        }),
                                ),
                        ),
                )
                .on_ok(|_, _, _| false)
        });
    }

    pub(super) fn configure_choice(
        &self,
        selected: usize,
        index: usize,
        kind: ChoiceSetting,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let axes = self.axis_targets(cx);
        let choices = kind.items(&axes);
        let shortcuts = self.shortcuts.clone();
        window.open_modal(cx, move |dialog, _, cx| {
            let action = &shortcuts.read(cx).settings.buttons[selected].actions[index];
            let compact = action.name.starts_with("MotionProvider::");
            let setting = action.axis_choice().cloned().unwrap_or_default();
            let default = kind.default_choice();
            let axis = setting.axis.map(|axis| axis.to_string());
            let choice = setting.choice.or_else(|| default.map(str::to_owned));
            let axis_owner = shortcuts.clone();
            let choice_owner = shortcuts.clone();
            let target_row = target_axis_row(
                axis,
                axes.clone(),
                Some(kind.axis_label()),
                None,
                compact,
                move |axis, cx| {
                    axis_owner.update(cx, |state, cx| {
                        let action = &mut state.settings.buttons[selected].actions[index];
                        let choice = action
                            .axis_choice()
                            .and_then(|setting| setting.choice.clone())
                            .or_else(|| default.map(str::to_owned));
                        action.value = Some(ActionValue::AxisChoice(AxisChoiceValue {
                            axis: axis.and_then(|axis| axis.parse().ok()),
                            choice,
                        }));
                        cx.notify();
                    });
                },
            );
            let value_row = choice_row(
                ChoiceRow {
                    id: "shortcut-axis-choice",
                    clear_id: "clear-shortcut-axis-choice",
                    label: Some(kind.choice_label()),
                    placeholder: if compact {
                        String::new()
                    } else {
                        tr().msg_shortcut_select()
                    },
                    hint: None,
                    clearable: default.is_none(),
                    compact,
                    display: Some(kind),
                },
                choice,
                choices.clone(),
                move |choice, cx| {
                    choice_owner.update(cx, |state, cx| {
                        let action = &mut state.settings.buttons[selected].actions[index];
                        let axis = action.axis_choice().and_then(|setting| setting.axis);
                        action.value =
                            Some(ActionValue::AxisChoice(AxisChoiceValue { axis, choice }));
                        cx.notify();
                    });
                },
            );
            dialog
                .centered()
                .w(px(if compact { 230.0 } else { 250.0 }))
                .child(compact::form(compact).child(target_row).child(value_row))
                .on_ok(|_, _, _| false)
        });
    }
}
