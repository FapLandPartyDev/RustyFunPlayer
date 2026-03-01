//! Dialogs that configure the value an assigned action carries.

use super::*;
use crate::app::widgets::modal::Modal;

mod points;
mod values;

impl ShortcutEditor {
    pub(super) fn configure_action(
        &self,
        shortcut: usize,
        action: usize,
        editor: &ActionEditor,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match editor {
            ActionEditor::ShortcutKey => self.configure_shortcut_key(shortcut, action, window, cx),
            ActionEditor::OutputRange(range) => {
                self.configure_output_range(shortcut, action, *range, window, cx)
            }
            ActionEditor::Number(setting) => {
                self.configure(shortcut, action, setting.clone(), window, cx)
            }
            ActionEditor::Text(setting) => {
                self.configure_text(shortcut, action, setting.clone(), window, cx)
            }
            ActionEditor::Boolean(label) => {
                self.configure_boolean(shortcut, action, label(&tr()), window, cx)
            }
            ActionEditor::Loop(relative) => {
                self.configure_loop(shortcut, action, *relative, window, cx)
            }
            ActionEditor::DebugLog => self.configure_debug_log(shortcut, action, window, cx),
            ActionEditor::NamedFlag => self.configure_named_flag(shortcut, action, window, cx),
            ActionEditor::Choice(kind) => {
                self.configure_choice(shortcut, action, *kind, window, cx)
            }
            ActionEditor::CurvePoints => self.configure_curve_points(shortcut, action, window, cx),
            ActionEditor::LimitPoints => self.configure_limit_points(shortcut, action, window, cx),
            ActionEditor::Axis => self.configure_axis(shortcut, action, window, cx),
        }
    }

    fn configure(
        &self,
        selected: usize,
        index: usize,
        setting: NumericActionSetting,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let action = &self.shortcuts.read(cx).settings.buttons[selected].actions[index];
        let targeted = action.compatible_with_native() && native::axis_number_setting(&action.name);
        let auto_skip = action.name == "Media::AutoSkipToScriptStartOffset::Set";
        let inline = auto_skip || action.name == "Sync::Duration::Set";
        let compact = inline || action.name.starts_with("MotionProvider::");
        let axes = targeted.then(|| self.axis_targets(cx));
        let shortcuts = self.shortcuts.clone();
        let default_value = setting.default_value;
        let integer = action.compatible_with_native() && native::integer_setting(&action.name);
        let (target_label, target_hint) = native::axis_target_setting(&action.name);
        let has_duration =
            action.compatible_with_native() && native::axis_duration_setting(&action.name);
        let field = self.number_setting_input(
            (selected, index),
            &setting,
            NumberField::Value { targeted, integer },
            window,
            cx,
        );
        let duration = has_duration.then(|| {
            self.number_setting_input(
                (selected, index),
                &native::duration_setting(),
                NumberField::Duration,
                window,
                cx,
            )
        });
        let label = setting
            .label
            .unwrap_or_else(|| crate::i18n::tr().msg_shortcut_value());
        window.open_modal(cx, move |dialog, window, cx| {
            let input = if compact {
                compact::number(&field, label.clone().into(), window, cx).into_any_element()
            } else {
                NumberInput::new(&field)
                    .small()
                    .accessibility_label(label.clone())
                    .into_any_element()
            };
            let body = compact::form(compact);
            let body = if let Some(axes) = &axes {
                let action = &shortcuts.read(cx).settings.buttons[selected].actions[index];
                let axis = action
                    .axis_number()
                    .and_then(|setting| setting.axis)
                    .map(|axis| axis.to_string());
                let shortcuts = shortcuts.clone();
                body.child(target_axis_row(
                    axis,
                    axes.clone(),
                    Some(target_label.clone()),
                    target_hint.clone(),
                    compact,
                    move |target, cx| {
                        shortcuts.update(cx, |state, cx| {
                            let action = &mut state.settings.buttons[selected].actions[index];
                            let value = action.configured_number().unwrap_or(default_value);
                            action.value = Some(ActionValue::AxisNumber(AxisNumberValue {
                                axis: target.and_then(|axis| axis.parse().ok()),
                                value,
                                ..action.axis_number().unwrap_or_default()
                            }));
                            cx.notify();
                        });
                    },
                ))
                .child(number_row(&label, input, compact))
                .when_some(duration.as_ref(), |body, state| {
                    body.child(number_row(
                        &tr().msg_shortcut_duration(),
                        NumberInput::new(state)
                            .small()
                            .accessibility_label(tr().msg_shortcut_duration()),
                        compact,
                    ))
                })
            } else if inline {
                body.child(
                    div()
                        .flex()
                        .items_center()
                        .h(px(26.0))
                        .gap(px(5.0))
                        .child(tr().msg_settings_row_label(&label))
                        .child(div().flex_1().min_w_0().child(input))
                        .when(auto_skip, |row| {
                            row.child(help_badge(
                                cx,
                                "auto-skip-offset-hint",
                                native::auto_skip_offset_hint(),
                            ))
                        }),
                )
            } else {
                body.child(label.clone()).child(input)
            };
            dialog
                .centered()
                .w(px(if compact { 192.0 } else { 220.0 }))
                .child(body.when_some(
                    setting.description.clone().filter(|_| !auto_skip),
                    |body, text| body.child(text),
                ))
                .on_ok(|_, _, _| false)
        });
    }

    fn configure_output_range(
        &self,
        selected: usize,
        index: usize,
        range: RangeShortcut,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let targets = self.axis_targets(cx);
        let shortcuts = self.shortcuts.clone();
        let fields: Vec<_> = range
            .fields()
            .map(|field| {
                let setting = range.field_setting(field);
                let input = self.number_setting_input(
                    (selected, index),
                    &setting,
                    NumberField::OutputRange(range, field),
                    window,
                    cx,
                );
                (setting.label.unwrap_or_default(), input)
            })
            .collect();
        window.open_modal(cx, move |dialog, _, cx| {
            let axis = shortcuts.read(cx).settings.buttons[selected].actions[index]
                .output_range()
                .and_then(|setting| setting.axis)
                .map(|axis| axis.to_string());
            let recipient = shortcuts.clone();
            dialog.centered().w(px(220.0)).child(
                compact::form(false)
                    .child(target_axis_row(
                        axis,
                        targets.clone(),
                        Some(tr().msg_shortcut_target_axis()),
                        None,
                        false,
                        move |target, cx| {
                            recipient.update(cx, |state, cx| {
                                state.settings.buttons[selected].actions[index].edit_output_range(
                                    range,
                                    |setting| {
                                        setting.axis = target.and_then(|axis| axis.parse().ok());
                                    },
                                );
                                cx.notify();
                            });
                        },
                    ))
                    .children(fields.iter().map(|(label, input)| {
                        number_row(
                            label,
                            NumberInput::new(input)
                                .small()
                                .accessibility_label(label.clone()),
                            false,
                        )
                    })),
            )
        });
    }

    fn number_setting_input(
        &self,
        (selected, index): (usize, usize),
        setting: &NumericActionSetting,
        kind: NumberField,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<InputState> {
        let action = &self.shortcuts.read(cx).settings.buttons[selected].actions[index];
        let value = kind.current(action).unwrap_or(setting.default_value);
        let integer = matches!(kind, NumberField::Value { integer: true, .. });
        let minimum = setting.minimum;
        let maximum = setting.maximum;
        let format = setting.format.clone();
        let commit_format = format.clone();
        let interval = setting.interval;
        let field = cx.new(|cx| {
            let mut field =
                InputState::new(window, cx).default_value(format_value(value, format.as_deref()));
            if numeric_format(format.as_deref())
                .is_some_and(|(pattern, suffix)| pattern.starts_with('P') || !suffix.is_empty())
            {
                field = field.mask_pattern(MaskPattern::None);
            }
            field.set_step(None, window, cx);
            field
        });
        cx.subscribe_in(
            &field,
            window,
            move |this, field, event: &gpui_component::input::InputEvent, window, cx| {
                use gpui_component::input::InputEvent;
                let commit = matches!(event, InputEvent::Blur | InputEvent::PressEnter { .. });
                if !commit
                    && (integer
                        || matches!(kind, NumberField::CurveDuration)
                        || !matches!(event, InputEvent::Change))
                {
                    return;
                }
                let text = field.read(cx).value();
                let parsed = parse_numeric_value(text.as_str(), commit_format.as_deref())
                    .filter(|value| !integer || value.fract() == 0.0);
                let applied = this.shortcuts.update(cx, |state, cx| {
                    let action = &mut state.settings.buttons[selected].actions[index];
                    let current = kind.current(action).unwrap_or(value);
                    if commit && text.as_str() == format_value(current, commit_format.as_deref()) {
                        return None;
                    }
                    let accepted = if commit {
                        parsed.map_or(current, |parsed| parsed.clamp(minimum, maximum))
                    } else {
                        parsed.filter(|value| (minimum..=maximum).contains(value))?
                    };
                    if accepted.to_bits() != current.to_bits() {
                        kind.save(action, accepted);
                        cx.notify();
                    }
                    Some(accepted)
                });
                if commit && let Some(applied) = applied {
                    field.update(cx, |field, cx| {
                        field.set_value(
                            format_value(applied, commit_format.as_deref()),
                            window,
                            cx,
                        );
                    });
                }
            },
        )
        .detach();
        cx.subscribe_in(
            &field,
            window,
            move |this, field, event: &NumberInputEvent, window, cx| {
                let NumberInputEvent::Step(direction) = event;
                let value = this.shortcuts.update(cx, |state, cx| {
                    let action = &mut state.settings.buttons[selected].actions[index];
                    let current = kind.current(action).unwrap_or(value);
                    let next = match direction {
                        StepAction::Increment => current + interval,
                        StepAction::Decrement => current - interval,
                    }
                    .clamp(minimum, maximum);
                    kind.save(action, next);
                    cx.notify();
                    next
                });
                field.update(cx, |field, cx| {
                    field.set_value(format_value(value, format.as_deref()), window, cx)
                });
            },
        )
        .detach();
        field
    }

    fn configure_loop(
        &self,
        selected: usize,
        index: usize,
        relative: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let tr = tr();
        let labels = if relative {
            [
                tr.msg_shortcut_loop_start_offset(),
                tr.msg_shortcut_loop_end_offset(),
            ]
        } else {
            [
                tr.msg_shortcut_loop_start_position(),
                tr.msg_shortcut_loop_end_position(),
            ]
        };
        let hints = relative.then(|| {
            [
                tr.msg_shortcut_loop_start_hint(),
                tr.msg_shortcut_loop_end_hint(),
            ]
        });
        let setting = NumericActionSetting {
            minimum: if relative { -f64::MAX } else { 0.0 },
            ..native::duration_setting()
        };
        let fields = [LoopEndpoint::Start, LoopEndpoint::End].map(|endpoint| {
            self.number_setting_input(
                (selected, index),
                &setting,
                NumberField::Loop(endpoint),
                window,
                cx,
            )
        });
        window.open_modal(cx, move |dialog, window, cx| {
            dialog
                .centered()
                .w(px(232.0))
                .child(compact::form(true).children(fields.iter().enumerate().map(
                    |(row, input)| {
                        let label = &labels[row];
                        div()
                            .flex()
                            .items_center()
                            .h(px(26.0))
                            .gap(px(5.0))
                            .child(div().w(px(85.0)).child(tr.msg_settings_row_label(label)))
                            .child(div().flex_1().min_w_0().child(compact::number(
                                input,
                                label.clone().into(),
                                window,
                                cx,
                            )))
                            .when_some(hints.as_ref(), |field, hints| {
                                let id = if row == 0 {
                                    "loop-start-offset-hint"
                                } else {
                                    "loop-end-offset-hint"
                                };
                                field.child(help_badge(cx, id, hints[row].clone()))
                            })
                    },
                )))
                .on_ok(|_, _, _| false)
        });
    }

    fn axis_targets(&self, cx: &gpui::App) -> Vec<String> {
        self.player.upgrade().map_or_else(Vec::new, |player| {
            player
                .read(cx)
                .axes
                .iter()
                .map(|axis| axis.id.to_string())
                .collect()
        })
    }

    fn configure_shortcut_key(
        &self,
        selected: usize,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let shortcuts = self.shortcuts.clone();
        let state = shortcuts.read(cx);
        let action = &state.settings.buttons[selected].actions[index];
        let name = action.name.clone();
        let previous = action.shortcut_key();
        let Some(label) = shortcut_key_label(&name).map(|label| label(&tr())) else {
            return;
        };
        let instance = if OutputCommand::is_handy_key_setting(&name) {
            let Some((target, _)) = state.output_connections.get(&name) else {
                return;
            };
            Some(target.instance)
        } else {
            None
        };
        let field = cx.new(|cx| InputState::new(window, cx).masked(true));
        let player = self.player.clone();
        window.open_alert_modal(cx, move |dialog, _, _| {
            let field = field.clone();
            let name = name.clone();
            let shortcuts = shortcuts.clone();
            let player = player.clone();
            dialog
                .centered()
                .title(label.clone())
                .child(
                    Input::new(&field)
                        .w_full()
                        .content_type(InputContentType::Password)
                        .aria_label(label.clone()),
                )
                .confirm()
                .ok_text(tr().msg_common_save())
                .ok_variant(Default::default())
                .on_ok(move |_, window, cx| {
                    let key = field.read(cx).value();
                    let key = key.trim();
                    if key.is_empty() {
                        return false;
                    }
                    let result: Result<(), String> = shortcuts.update(cx, |state, cx| {
                        if let Some(instance) = instance
                            && !state
                                .output_connections
                                .get(&name)
                                .is_some_and(|(target, _)| target.instance == instance)
                        {
                            return Ok(());
                        }
                        let Some(action) = state
                            .settings
                            .buttons
                            .get_mut(selected)
                            .and_then(|binding| binding.actions.get_mut(index))
                            .filter(|action| {
                                action.name == name && action.shortcut_key() == previous
                            })
                        else {
                            return Ok(());
                        };
                        state.shortcut_keys.stage(action, key.to_owned())?;
                        cx.notify();
                        Ok(())
                    });
                    if let Err(error) = result {
                        let _ = player.update(cx, |player, cx| {
                            player.errors.report(error.into());
                            cx.notify();
                        });
                        return false;
                    }
                    field.update(cx, |field, cx| field.set_value("", window, cx));
                    true
                })
        });
    }

    fn configure_axis(
        &self,
        selected: usize,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let axes = self.axis_targets(cx);
        let shortcuts = self.shortcuts.clone();
        window.open_modal(cx, move |dialog, _, cx| {
            let action = &shortcuts.read(cx).settings.buttons[selected].actions[index];
            let compact = action.name.starts_with("MotionProvider::");
            let flag_label = native::axis_flag_label(&action.name).map(|label| label(&tr()));
            let flagged = flag_label.is_some();
            let axis_label = if OutputCommand::is_handy_source_axis_setting(&action.name) {
                tr().msg_shortcut_source_axis()
            } else {
                tr().msg_shortcut_target_axis()
            };
            let link_priority = action.name == "Axis::LinkPriority::Set";
            let flag = action.axis_flag().unwrap_or(AxisFlagValue {
                axis: None,
                enabled: native::axis_flag_default(&action.name),
            });
            let axis = if flagged {
                flag.axis.map(|axis| axis.to_string())
            } else {
                action.text().map(str::to_owned)
            };
            let shortcuts = shortcuts.clone();
            let flags = shortcuts.clone();
            let save = move |target: Option<String>, cx: &mut gpui::App| {
                shortcuts.update(cx, |state, cx| {
                    if let Some(action) = state
                        .settings
                        .buttons
                        .get_mut(selected)
                        .and_then(|binding| binding.actions.get_mut(index))
                    {
                        action.value = if flagged {
                            let mut flag = action.axis_flag().unwrap_or(flag);
                            flag.axis = target.and_then(|target| target.parse().ok());
                            Some(ActionValue::AxisFlag(flag))
                        } else {
                            target.map(ActionValue::Text)
                        };
                        cx.notify();
                    }
                });
            };
            dialog
                .centered()
                .w(px(if compact {
                    192.0
                } else if flag_label.as_ref().is_some_and(|label| label.len() > 30) {
                    320.0
                } else {
                    220.0
                }))
                .child(
                    compact::form(compact)
                        .when(!flagged && !compact, |body| body.child(axis_label.clone()))
                        .child(target_axis_row(
                            axis,
                            axes.clone(),
                            (flagged || compact).then_some(axis_label),
                            None,
                            compact,
                            save,
                        ))
                        .when_some(flag_label, |body, label| {
                            body.child(
                                div()
                                    .h(px(if compact { 23.0 } else { 27.0 }))
                                    .flex()
                                    .items_center()
                                    .gap(px(10.0))
                                    .child(
                                        div()
                                            .id("shortcut-axis-flag-label")
                                            .child(tr().msg_settings_row_label(&label))
                                            .when(link_priority, |text| {
                                                text.tooltip(|window, cx| {
                                                    Tooltip::new(
                                                        tr().msg_shortcut_link_priority_hint(),
                                                    )
                                                    .build(window, cx)
                                                })
                                            }),
                                    )
                                    .child(
                                        material_checkbox(cx, "shortcut-axis-flag", flag.enabled)
                                            .accessibility_label(label)
                                            .on_change(move |checked, _, _, cx| {
                                                let enabled = checked == CheckboxState::Checked;
                                                flags.update(cx, |state, cx| {
                                                    if let Some(action) = state
                                                        .settings
                                                        .buttons
                                                        .get_mut(selected)
                                                        .and_then(|binding| {
                                                            binding.actions.get_mut(index)
                                                        })
                                                    {
                                                        let mut flag =
                                                            action.axis_flag().unwrap_or_default();
                                                        flag.enabled = enabled;
                                                        action.value =
                                                            Some(ActionValue::AxisFlag(flag));
                                                        cx.notify();
                                                    }
                                                });
                                            }),
                                    ),
                            )
                        }),
                )
                .on_ok(|_, _, _| false)
        });
    }
}

pub(super) enum ActionEditor {
    ShortcutKey,
    OutputRange(RangeShortcut),
    Number(NumericActionSetting),
    Text(native::TextSetting),
    Boolean(super::super::Text),
    Loop(bool),
    DebugLog,
    NamedFlag,
    Choice(ChoiceSetting),
    CurvePoints,
    LimitPoints,
    Axis,
}

impl ActionEditor {
    pub(super) fn for_native(name: &str) -> Option<Self> {
        if let Some(label) = native::boolean_label(name) {
            Some(Self::Boolean(label))
        } else if let Some(relative) = native::loop_pair(name) {
            Some(Self::Loop(relative))
        } else if name == native::DEBUG_LOG {
            Some(Self::DebugLog)
        } else if native::named_flag_setting(name) {
            Some(Self::NamedFlag)
        } else if let Some(kind) = native::axis_choice_setting(name) {
            Some(Self::Choice(kind))
        } else if native::curve_points_setting(name) {
            Some(Self::CurvePoints)
        } else if native::axis_limit_points_setting(name) {
            Some(Self::LimitPoints)
        } else if native::axis_setting(name) || native::axis_flag_label(name).is_some() {
            Some(Self::Axis)
        } else {
            None
        }
    }
}

fn numeric_format(format: Option<&str>) -> Option<(&str, &str)> {
    format?.strip_prefix("{0:")?.split_once('}')
}

fn parse_numeric_value(text: &str, format: Option<&str>) -> Option<f64> {
    let text = text.trim();
    let (pattern, suffix) = numeric_format(format).unwrap_or_default();
    let text = text.strip_suffix(suffix).unwrap_or(text).trim_end();
    let percent = pattern.starts_with('P');
    let number = if percent {
        text.strip_suffix('%').unwrap_or(text).trim_end()
    } else {
        text
    };
    let mut value = number.parse::<f64>().ok()?;
    if percent {
        // The editor accepts percentage points even when its numeric widget
        // omits the percent symbol from manually entered text.
        value /= 100.0;
    }
    value.is_finite().then_some(value)
}

#[derive(Clone, Copy)]
enum NumberField {
    Value { targeted: bool, integer: bool },
    Loop(LoopEndpoint),
    Duration,
    CurveDuration,
    OutputRange(RangeShortcut, RangeField),
}

impl NumberField {
    fn current(self, action: &ActionBinding) -> Option<f64> {
        match self {
            Self::Value { .. } => action.configured_number(),
            Self::Loop(endpoint) => action.loop_bounds().map(|bounds| match endpoint {
                LoopEndpoint::Start => bounds.start,
                LoopEndpoint::End => bounds.end,
            }),
            Self::Duration => action.axis_number().and_then(|setting| setting.duration),
            Self::CurveDuration => action.axis_curve_points().map(|setting| setting.duration),
            Self::OutputRange(_, field) => {
                action.output_range().map(|setting| field.value(setting))
            }
        }
    }

    fn save(self, action: &mut ActionBinding, value: f64) {
        match self {
            Self::Value { targeted, .. } => action.set_configured_number(value, targeted),
            Self::Loop(endpoint) => {
                let mut bounds = action.loop_bounds().unwrap_or_default();
                match endpoint {
                    LoopEndpoint::Start => bounds.start = value,
                    LoopEndpoint::End => bounds.end = value,
                }
                action.value = Some(ActionValue::LoopBounds(bounds));
            }
            Self::CurveDuration => action.edit_curve_points(|setting| {
                setting.duration = value;
                let last = setting
                    .points
                    .partition_point(|point| point.position <= value);
                if last != setting.points.len() {
                    setting.points = setting.points[..last].into();
                }
            }),
            Self::OutputRange(range, field) => {
                action.edit_output_range(range, |setting| field.save(setting, value));
            }
            Self::Duration => {
                let mut setting = action.axis_number().unwrap_or_default();
                setting.duration = Some(value);
                action.value = Some(ActionValue::AxisNumber(setting));
            }
        }
    }
}

fn number_row(label: &str, input: impl IntoElement, compact: bool) -> impl IntoElement {
    crate::app::widgets::number::field_row(tr().msg_settings_row_label(label), 10.0)
        .when(compact, |row| row.h(px(26.0)))
        .child(div().flex_1().min_w_0().child(input))
}

fn target_axis_row(
    axis: Option<String>,
    choices: Vec<String>,
    label: Option<String>,
    hint: Option<String>,
    compact: bool,
    save: impl Fn(Option<String>, &mut gpui::App) + Clone + 'static,
) -> impl IntoElement {
    choice_row(
        ChoiceRow {
            id: "shortcut-target-axis",
            clear_id: "clear-shortcut-target-axis",
            label,
            placeholder: if compact {
                String::new()
            } else {
                tr().msg_shortcut_select_axis()
            },
            hint,
            clearable: true,
            compact,
            display: None,
        },
        axis,
        choices,
        save,
    )
}

struct ChoiceRow {
    id: &'static str,
    clear_id: &'static str,
    label: Option<String>,
    placeholder: String,
    hint: Option<String>,
    clearable: bool,
    compact: bool,
    /// Shows saved choices by their translated names.
    display: Option<ChoiceSetting>,
}

fn choice_row(
    row: ChoiceRow,
    selected: Option<String>,
    choices: Vec<String>,
    save: impl Fn(Option<String>, &mut gpui::App) + Clone + 'static,
) -> impl IntoElement {
    let ChoiceRow {
        id,
        clear_id,
        label,
        placeholder,
        hint,
        clearable,
        compact,
        display,
    } = row;
    let shown =
        move |choice: &str| display.map_or_else(|| choice.to_owned(), |kind| kind.display(choice));
    let current = selected.as_deref().map_or(placeholder, shown);
    let can_clear = clearable && selected.is_some();
    let choose = save.clone();
    let dropdown = selector(id, current, choices.is_empty())
        .w_full()
        .accessibility_label(
            label
                .clone()
                .unwrap_or_else(|| tr().msg_shortcut_target_axis()),
        )
        .when_some(hint, |dropdown, hint| dropdown.tooltip(hint))
        .dropdown_menu(move |menu, _, _| {
            let choose = choose.clone();
            choice_items(
                menu,
                choices.iter().map(|choice| (choice.clone(), shown(choice))),
                |choice| selected.as_ref() == Some(choice),
                move |choice, _, cx| choose(Some(choice), cx),
            )
        })
        .trigger_style(StyleRefinement::default().w_full());
    let clear = can_clear.then(|| {
        let clear = toolbar_button(
            clear_id,
            Icon::default().path("rfp/close.svg"),
            if compact { 9.0 } else { 13.0 },
        )
        .size(px(if compact { 15.0 } else { 22.0 }))
        .flex_shrink_0()
        .tooltip(tr().msg_shortcut_clear())
        .accessibility_label(label.as_ref().map_or_else(
            || tr().msg_shortcut_clear_target_axis(),
            |label| tr().msg_shortcut_clear_field(label),
        ))
        .on_click(move |_, _, cx| save(None, cx));
        if compact {
            div().absolute().right(px(15.0)).top(px(5.0)).child(
                clear
                    .rounded_full()
                    .bg(rgb(colors::GREY_500))
                    .text_color(rgb(colors::WHITE)),
            )
        } else {
            div().child(clear)
        }
    });
    let row = div()
        .flex()
        .items_center()
        .when(compact, |row| row.h(px(26.0)))
        .when_some(label, |row, label| {
            row.gap(px(10.0)).child(tr().msg_settings_row_label(label))
        });
    let field = div().flex_1().min_w_0().child(dropdown);
    if compact {
        row.child(field.relative().children(clear))
    } else {
        row.child(field).children(clear)
    }
}

pub(super) fn format_value(value: f64, format: Option<&str>) -> String {
    let formatted = numeric_format(format).and_then(|(pattern, suffix)| {
        let code = pattern.chars().next()?;
        let digits = pattern
            .get(1..)?
            .parse::<usize>()
            .ok()
            .filter(|digits| *digits <= 99)?;
        match code {
            'F' => Some(format!("{value:.digits$}{suffix}")),
            'P' => Some(format!("{:.digits$}%{suffix}", value * 100.0)),
            _ => None,
        }
    });
    formatted.unwrap_or_else(|| value.to_string())
}

#[cfg(test)]
mod tests;
