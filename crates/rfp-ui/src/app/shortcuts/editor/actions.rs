//! The assigned and the available actions of the selected shortcut.

use super::*;

impl ShortcutEditor {
    fn resize_actions(&mut self, height: Pixels, cx: &mut Context<Self>) {
        let height = height.clamp(
            MIN_ACTION_LIST_HEIGHT,
            ACTION_LIST_SPACE - MIN_ACTION_LIST_HEIGHT,
        );
        if self.assigned_height != height {
            self.assigned_height = height;
            cx.notify();
        }
    }

    fn action_catalog(
        &self,
        shortcuts: &Shortcuts,
        kind: rfp_adapters::plugin_host::ShortcutGestureKind,
        cx: &App,
    ) -> Rc<ActionCatalog> {
        let key = shortcuts.catalog_key(kind, cx);
        let mut cache = self.catalog.borrow_mut();
        if let Some((cached, catalog)) = cache.as_ref()
            && *cached == key
        {
            return catalog.clone();
        }
        let plugin_actions = shortcuts.plugin_actions(kind, cx);
        let entries = shortcuts
            .full_catalog(plugin_actions.clone())
            .values()
            .filter(|action| action.accepts(kind))
            .map(|action| CatalogEntry {
                name: action.name.clone().into(),
                lowercase: action.name.to_lowercase(),
                default: action.setting.as_ref().map(|setting| setting.default_value),
            })
            .collect();
        let catalog = Rc::new(ActionCatalog {
            entries,
            plugin_actions: plugin_actions
                .into_iter()
                .map(|(name, info)| (name.to_owned(), info.clone()))
                .collect(),
        });
        *cache = Some((key, catalog.clone()));
        catalog
    }

    pub(super) fn action_panel(&self, index: usize, cx: &Context<Self>) -> impl IntoElement {
        let shortcuts = self.shortcuts.read(cx);
        let binding = &shortcuts.settings.buttons[index];
        let action_kind = binding.trigger.action_kind();
        let catalog = self.action_catalog(shortcuts, action_kind, cx);
        let words = self.filter.read(cx).value().to_lowercase();
        let assigned = binding
            .actions
            .iter()
            .enumerate()
            .map(|(action_index, action)| {
                let assigned = AssignedAction::resolve(
                    action,
                    action_kind,
                    shortcuts,
                    &catalog.plugin_actions,
                );
                self.assigned_action_row(
                    index,
                    action_index,
                    binding.actions.len(),
                    action,
                    assigned,
                    cx,
                )
            })
            .collect::<Vec<_>>();
        let available = catalog
            .entries
            .iter()
            .filter(|action| {
                words
                    .split_whitespace()
                    .all(|word| action.lowercase.contains(word))
            })
            .enumerate()
            .map(|(action_index, action)| available_action_row(index, action_index, action, cx));
        div().p(px(10.0)).child(
            div()
                .id("action-editor-split")
                .flex()
                .flex_col()
                .on_drag_move::<ActionDividerDrag>(cx.listener(
                    |this, event: &DragMoveEvent<ActionDividerDrag>, _, cx| {
                        this.resize_actions(
                            event.event.position.y
                                - event.bounds.origin.y
                                - ACTION_DIVIDER_HEIGHT * 0.5,
                            cx,
                        );
                    },
                ))
                .child(
                    div()
                        .id("assigned-actions")
                        .h(self.assigned_height)
                        .flex_shrink_0()
                        .overflow_y_scroll()
                        .children(assigned),
                )
                .child(self.action_divider(cx))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .child(self.action_filter(index, binding.actions.is_empty(), cx))
                        .child(
                            div()
                                .id("available-actions")
                                .h(ACTION_LIST_SPACE - self.assigned_height)
                                .flex_shrink_0()
                                .overflow_y_scroll()
                                .children(available),
                        ),
                ),
        )
    }

    /// One assigned action: its switch, summary, editor and order buttons.
    fn assigned_action_row(
        &self,
        index: usize,
        action_index: usize,
        action_count: usize,
        binding: &ActionBinding,
        assigned: AssignedAction,
        cx: &Context<Self>,
    ) -> gpui::Div {
        let AssignedAction {
            available,
            editor,
            summary,
            text,
        } = assigned;
        div()
            .flex()
            .h(px(24.0))
            .items_center()
            .child(
                toggle_switch(
                    cx,
                    ("action-enabled", action_index),
                    tr().msg_shortcut_enable_action(),
                    binding.enabled,
                )
                .on_change({
                    let shortcuts = self.shortcuts.clone();
                    move |enabled, _, _, cx| {
                        shortcuts.update(cx, |state, cx| {
                            state.settings.buttons[index].actions[action_index].enabled = enabled;
                            cx.notify();
                        });
                    }
                }),
            )
            .child(
                div()
                    .flex_1()
                    .when(text, |label| label.min_w_0())
                    .pl(px(5.0))
                    .child(
                        div()
                            .relative()
                            .w(gpui::relative(1.0))
                            .when(!binding.enabled || !available, |row| row.opacity(0.56))
                            .when(!available, |row| {
                                row.child(
                                    div()
                                        .absolute()
                                        .top(gpui::relative(0.5))
                                        .h(px(1.0))
                                        .w_full()
                                        .bg(rgb(0x535758)),
                                )
                            })
                            .child(div().when(text, |text| text.truncate()).child(summary)),
                    ),
            )
            .when_some(editor, |row, editor| {
                row.child(
                    toolbar_button(
                        ("configure-action", action_index),
                        Icon::default().path("rfp/wrench.svg"),
                        14.0,
                    )
                    .size(px(24.0))
                    .tooltip(tr().msg_shortcut_configure())
                    .accessibility_label(tr().msg_shortcut_configure_action())
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.configure_action(index, action_index, &editor, window, cx);
                    })),
                )
            })
            .children(
                [
                    (
                        -1,
                        "Move up",
                        "rfp/arrow-up.svg",
                        tr().msg_shortcut_move_up(),
                    ),
                    (
                        1,
                        "Move down",
                        "rfp/arrow-down.svg",
                        tr().msg_shortcut_move_down(),
                    ),
                ]
                .into_iter()
                .map(|(direction, id, icon, title)| {
                    let destination = action_index
                        .checked_add_signed(direction)
                        .filter(|destination| *destination < action_count);
                    toolbar_button((id, action_index), Icon::default().path(icon), 14.0)
                        .size(px(24.0))
                        .tooltip(title.clone())
                        .accessibility_label(title)
                        .disabled(destination.is_none())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(destination) = destination {
                                this.shortcuts.update(cx, |state, cx| {
                                    state.settings.buttons[index]
                                        .actions
                                        .swap(action_index, destination);
                                    cx.notify();
                                });
                            }
                        }))
                }),
            )
            .child(
                toolbar_button(
                    ("remove-action", action_index),
                    Icon::default().path("rfp/delete.svg"),
                    14.0,
                )
                .size(px(24.0))
                .tooltip(tr().msg_common_remove())
                .accessibility_label(tr().msg_shortcut_remove_action())
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.shortcuts.update(cx, |state, cx| {
                        state.settings.buttons[index].actions.remove(action_index);
                        cx.notify();
                    });
                })),
            )
    }

    /// The splitter between the assigned and the available actions.
    fn action_divider(&self, cx: &Context<Self>) -> impl IntoElement {
        let divider_color = Palette::get(cx).tone(0xdce1e4, 0x626262);
        div()
            .id("resize-actions")
            .track_focus(&self.action_divider_focus)
            .tab_stop(true)
            .role(gpui::Role::Splitter)
            .aria_label(tr().msg_shortcut_resize_actions())
            .flex()
            .items_center()
            .h(ACTION_DIVIDER_HEIGHT)
            .cursor_row_resize()
            .hover(move |style| style.bg(divider_color))
            .focus(move |style| style.bg(divider_color))
            .child(div().w_full().h(px(1.0)).bg(divider_color))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _: &MouseDownEvent, window, cx| {
                    this.action_divider_focus.focus(window, cx);
                }),
            )
            .on_drag(ActionDividerDrag, |_, _, _, cx| {
                cx.new(|_| ActionDividerDrag)
            })
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                let height = match event.keystroke.key.as_str() {
                    "up" => this.assigned_height - px(8.0),
                    "down" => this.assigned_height + px(8.0),
                    "home" => ACTION_LIST_SPACE * 0.5,
                    _ => return,
                };
                cx.stop_propagation();
                this.resize_actions(height, cx);
            }))
    }

    /// The action filter, with copying and pasting of the assigned actions.
    fn action_filter(
        &self,
        index: usize,
        no_actions: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        div()
            .flex()
            .items_center()
            .gap(px(4.0))
            .child(
                div().flex_1().min_w_0().child(
                    Input::new(&self.filter)
                        .small()
                        .appearance(false)
                        .px_0()
                        .border_b_1()
                        .rounded(px(0.0))
                        .border_color(Palette::get(cx).tone(0xababab, 0x858585))
                        .aria_label(tr().msg_shortcut_filter_actions()),
                ),
            )
            .child(
                toolbar_button(
                    "copy-shortcut-actions",
                    Icon::default().path("rfp/file-download.svg"),
                    15.0,
                )
                .size(px(24.0))
                .tooltip(tr().msg_shortcut_copy_actions())
                .accessibility_label(tr().msg_shortcut_copy_actions())
                .disabled(no_actions)
                .on_click(cx.listener(move |this, _, _, cx| this.copy_actions(index, cx))),
            )
            .child(
                toolbar_button(
                    "paste-shortcut-actions",
                    Icon::default().path("rfp/sync-reason-clipboard.svg"),
                    15.0,
                )
                .size(px(24.0))
                .tooltip(tr().msg_shortcut_paste_actions())
                .accessibility_label(tr().msg_shortcut_paste_actions())
                .on_click(cx.listener(move |this, _, _, cx| this.paste_actions(index, cx))),
            )
    }
}

/// How an assigned action presents itself.
struct AssignedAction {
    available: bool,
    editor: Option<ActionEditor>,
    summary: String,
    /// Free text truncates instead of widening the row.
    text: bool,
}

impl AssignedAction {
    fn resolve(
        binding: &ActionBinding,
        action_kind: rfp_adapters::plugin_host::ShortcutGestureKind,
        shortcuts: &Shortcuts,
        plugin_actions: &std::collections::BTreeMap<
            String,
            rfp_adapters::plugin_host::ShortcutActionInfo,
        >,
    ) -> Self {
        let name = binding.name.as_str();
        let use_native = binding.compatible_with_native();
        let action = native::catalog()
            .get(name)
            .filter(|_| use_native)
            .map(|(_, info)| info)
            .or_else(|| {
                shortcuts
                    .output_connections
                    .get(name)
                    .filter(|(action, _)| action.accepts(binding.value.as_ref()))
                    .map(|(_, info)| info)
            })
            .or_else(|| plugin_actions.get(name));
        // Native labels follow the language; the catalog keeps the first one.
        let native_setting = use_native.then(|| native::numeric_setting(name)).flatten();
        let info = native_setting
            .as_ref()
            .or_else(|| action.and_then(|action| action.setting.as_ref()));
        let range = output_range_editor(name);
        let available = action.is_some_and(|action| action.accepts(action_kind));
        let shortcut_key = shortcut_key_label(name).is_some();
        let text = use_native.then(|| native::text_setting(name)).flatten();
        let free_text = text.is_some();
        let editor = range
            .map(ActionEditor::OutputRange)
            .or_else(|| info.cloned().map(ActionEditor::Number))
            .or_else(|| text.map(ActionEditor::Text))
            .or_else(|| use_native.then(|| ActionEditor::for_native(name)).flatten());
        let editor = if shortcut_key && (available || editor.is_some()) {
            Some(ActionEditor::ShortcutKey)
        } else {
            editor
        };
        Self {
            available,
            editor,
            summary: action_summary(binding, shortcut_key, info, range),
            text: free_text,
        }
    }
}

/// The assigned action's name with its configured value.
fn action_summary(
    binding: &ActionBinding,
    shortcut_key: bool,
    info: Option<&NumericActionSetting>,
    range: Option<RangeShortcut>,
) -> String {
    let name = binding.name.as_str();
    match &binding.value {
        _ if shortcut_key => binding.name.clone(),
        Some(ActionValue::HandyKey(_) | ActionValue::ServerKey(_)) => binding.name.clone(),
        Some(ActionValue::Number(value)) => {
            let value = format_value(*value, info.and_then(|setting| setting.format.as_deref()));
            format!("{} [{value}]", binding.name)
        }
        Some(ActionValue::Text(value)) => format!("{} [{value}]", binding.name),
        Some(ActionValue::Boolean(value)) => format!("{} [{}]", binding.name, flag_text(*value)),
        Some(ActionValue::LoopBounds(bounds)) => {
            let start = format_value(bounds.start, Some("{0:F2}s"));
            let end = format_value(bounds.end, Some("{0:F2}s"));
            format!("{} [{start}, {end}]", binding.name)
        }
        Some(ActionValue::NamedFlag(flag)) => {
            format!(
                "{} [{}, {}]",
                binding.name,
                flag.name,
                flag_text(flag.enabled)
            )
        }
        Some(ActionValue::DebugLog(log)) => {
            format!(
                "{} [{}, {}]",
                binding.name,
                log_level_label(log.level),
                log.message
            )
        }
        Some(ActionValue::AxisCurvePoints(setting)) => {
            let points = tr().msg_shortcut_summary_points(setting.points.len());
            match setting.axis {
                Some(axis) => format!("{} [{axis}, {points}]", binding.name),
                None => format!("{} [{points}]", binding.name),
            }
        }
        Some(ActionValue::AxisLimitPoints(setting)) => {
            let points = tr().msg_shortcut_summary_points(setting.points.len());
            match setting.axis {
                Some(axis) => format!("{} [{axis}, {points}]", binding.name),
                None => format!("{} [{points}]", binding.name),
            }
        }
        Some(ActionValue::AxisChoice(setting)) => match (setting.axis, &setting.choice) {
            (Some(axis), Some(choice)) => {
                let choice = native::axis_choice_setting(name)
                    .map_or_else(|| choice.clone(), |kind| kind.display(choice));
                format!("{} [{axis}, {choice}]", binding.name)
            }
            (Some(axis), None) => format!("{} [{axis}]", binding.name),
            _ => binding.name.clone(),
        },
        Some(ActionValue::AxisText(setting)) => match setting.axis {
            Some(axis) => format!("{} [{axis}, {}]", binding.name, setting.text),
            None => binding.name.clone(),
        },
        Some(ActionValue::AxisNumber(setting)) => match setting.axis {
            Some(axis) => {
                let value = format_value(
                    setting.value,
                    info.and_then(|setting| setting.format.as_deref()),
                );
                if native::axis_duration_setting(name) {
                    let duration =
                        format_value(setting.duration.unwrap_or_default(), Some("{0:F2}s"));
                    format!("{} [{axis}, {value}, {duration}]", binding.name)
                } else {
                    format!("{} [{axis}, {value}]", binding.name)
                }
            }
            None => binding.name.clone(),
        },
        Some(ActionValue::OutputRange(settings)) => match (range, settings.axis) {
            (Some(range), Some(axis)) => {
                let values = range
                    .fields()
                    .map(|field| format_value(field.value(*settings), Some("{0:P0}")))
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("{} [{axis}, {values}]", binding.name)
            }
            _ => binding.name.clone(),
        },
        Some(ActionValue::AxisFlag(value)) => match value.axis {
            Some(axis) => format!("{} [{axis}, {}]", binding.name, flag_text(value.enabled)),
            None => binding.name.clone(),
        },
        None => binding.name.clone(),
    }
}

/// A configured true or false value in an action summary.
fn flag_text(value: bool) -> String {
    if value {
        tr().msg_shortcut_summary_true()
    } else {
        tr().msg_shortcut_summary_false()
    }
}

/// One catalog action with its assign button.
fn available_action_row(
    index: usize,
    action_index: usize,
    action: &CatalogEntry,
    cx: &Context<ShortcutEditor>,
) -> gpui::Div {
    let name = action.name.clone();
    let default = action.default;
    div()
        .flex()
        .h(px(24.0))
        .items_center()
        .child(div().flex_1().child(name.clone()))
        .child(
            toolbar_button(
                ("assign-action", action_index),
                Icon::default().path("rfp/plus.svg"),
                15.0,
            )
            .size(px(24.0))
            .tooltip(tr().msg_shortcut_assign_action())
            .accessibility_label(tr().msg_shortcut_assign_action())
            .on_click(cx.listener(move |this, _, _, cx| {
                this.shortcuts.update(cx, |state, cx| {
                    state.settings.buttons[index].actions.push(ActionBinding {
                        name: name.to_string(),
                        value: default_action_value(&name, default),
                        enabled: true,
                    });
                    cx.notify();
                });
            })),
        )
}

fn output_range_editor(name: &str) -> Option<RangeShortcut> {
    OutputCommand::range(name).filter(|range| !matches!(range.operation, RangeOperation::Set))
}

fn default_action_value(name: &str, default: Option<f64>) -> Option<ActionValue> {
    Some(if native::curve_points_setting(name) {
        ActionValue::AxisCurvePoints(AxisCurvePoints::default())
    } else if native::axis_limit_points_setting(name) {
        ActionValue::AxisLimitPoints(AxisLimitPoints::default())
    } else if let Some(kind) = native::axis_choice_setting(name) {
        ActionValue::AxisChoice(AxisChoiceValue {
            axis: None,
            choice: kind.default_choice().map(str::to_owned),
        })
    } else if native::axis_flag_default(name) {
        ActionValue::AxisFlag(AxisFlagValue {
            axis: None,
            enabled: true,
        })
    } else if let Some(range) = output_range_editor(name) {
        ActionValue::OutputRange(range.default_value())
    } else if OutputCommand::is_auto_connect_setting(name)
        || native::source_auto_connect_setting(name)
        || (name.starts_with("Internal::") && native::boolean_label(name).is_some())
    {
        ActionValue::Boolean(false)
    } else if native::axis_number_setting(name) {
        ActionValue::AxisNumber(AxisNumberValue {
            axis: None,
            value: default?,
            duration: native::axis_duration_setting(name).then_some(0.0),
        })
    } else {
        ActionValue::Number(default?)
    })
}
