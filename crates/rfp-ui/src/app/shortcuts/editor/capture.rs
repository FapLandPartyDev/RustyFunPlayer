//! The shortcut list and the capture of a shortcut's gesture.

use super::*;

impl ShortcutEditor {
    pub(super) fn capture_controls(&self, cx: &Context<Self>) -> impl IntoElement {
        let state = self.shortcuts.read(cx);
        let now = std::time::Instant::now();
        let deadline = state.capture_deadline(now);
        let capturing = deadline.is_some();
        let remaining = deadline.map(|end| (end - now).as_secs_f32() / CAPTURE_TIME.as_secs_f32());
        let captured = state
            .capture
            .as_ref()
            .map_or_else(Vec::new, |capture| capture.gestures.clone());
        #[cfg(target_os = "linux")]
        let captured = with_wayland_global_gestures(state, captured);
        let gesture = self.selected_gesture.as_ref();
        let palette = Palette::get(cx);
        let editor = cx.entity().downgrade();
        let shortcut_editor = editor.clone();
        let choices = Trigger::choices(gesture.is_some_and(|gesture| gesture.axis));

        let gesture_picker = gesture_picker(gesture, captured, capturing, palette, editor);
        let trigger_picker = trigger_picker(
            gesture,
            self.selected_trigger,
            choices,
            capturing,
            palette,
            shortcut_editor,
        );

        let capture = capture_button(capturing, remaining, palette, cx);
        let can_add = self.selected_trigger.is_some() && gesture.is_some() && !capturing;
        let add = toolbar_button(
            "add-shortcut",
            Icon::default().path("rfp/plus.svg").text_color(if can_add {
                palette.tone(0x008c1a, 0x81c784)
            } else {
                palette.tone(0x9ed3a8, 0x426949)
            }),
            28.0,
        )
        .size(px(32.0))
        .flex_shrink_0()
        .tooltip(tr().msg_shortcut_add())
        .accessibility_label(tr().msg_shortcut_add())
        .disabled(!can_add)
        .on_click(cx.listener(|this, _, window, cx| this.add_shortcut(window, cx)));

        let clear_gesture = (gesture.is_some() && !capturing).then(|| {
            clear_capture_field(
                "clear-captured-gesture",
                tr().msg_shortcut_clear_gesture(),
                palette,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.selected_gesture = None;
                this.selected_trigger = None;
                cx.notify();
            }))
        });
        let clear_trigger = (self.selected_trigger.is_some() && !capturing).then(|| {
            clear_capture_field(
                "clear-shortcut-type",
                tr().msg_shortcut_clear_type(),
                palette,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.selected_trigger = None;
                cx.notify();
            }))
        });

        let controls = shortcut_card(palette)
            .p(px(5.0))
            .child(capture_row(
                tr().msg_settings_row_label(tr().msg_shortcut_gesture()),
                gesture_picker,
                clear_gesture,
                capture,
            ))
            .child(capture_row(
                tr().msg_settings_row_label(tr().msg_shortcut_shortcut()),
                trigger_picker,
                clear_trigger,
                add,
            ));
        #[cfg(target_os = "linux")]
        let controls = controls.children(self.wayland_global_controls(cx));
        controls
    }

    pub(super) fn shortcut_tools(&self, cx: &Context<Self>) -> impl IntoElement {
        let capturing = self
            .shortcuts
            .read(cx)
            .capture_deadline(std::time::Instant::now())
            .is_some();
        div()
            .flex()
            .items_center()
            .child(
                toolbar_button(
                    "replace-shortcut",
                    Icon::default().path("rfp/file-replace-outline.svg"),
                    16.0,
                )
                .size(px(24.0))
                .tooltip(tr().msg_shortcut_replace())
                .accessibility_label(tr().msg_shortcut_replace_label())
                .disabled(
                    self.selected_trigger.is_none()
                        || self.selected.is_none()
                        || self.selected_gesture.is_none()
                        || capturing,
                )
                .on_click(cx.listener(|this, _, window, cx| this.replace_shortcut(window, cx))),
            )
            .child(
                toolbar_button(
                    "copy-shortcut",
                    Icon::default().path("rfp/file-download.svg"),
                    16.0,
                )
                .size(px(24.0))
                .tooltip(tr().msg_shortcut_copy())
                .accessibility_label(tr().msg_shortcut_copy())
                .disabled(self.selected.is_none())
                .on_click(cx.listener(|this, _, _, cx| this.copy_shortcut(cx))),
            )
            .child(
                toolbar_button(
                    "paste-shortcut",
                    Icon::default().path("rfp/sync-reason-clipboard.svg"),
                    16.0,
                )
                .size(px(24.0))
                .tooltip(tr().msg_shortcut_paste())
                .accessibility_label(tr().msg_shortcut_paste())
                .disabled(capturing)
                .on_click(cx.listener(|this, _, window, cx| this.paste_shortcut(window, cx))),
            )
    }

    #[cfg(target_os = "linux")]
    fn wayland_global_controls(&self, cx: &Context<Self>) -> Option<impl IntoElement> {
        use crate::app::shortcuts::wayland_global::{Status, id, is_hyprland_session};

        let state = self.shortcuts.read(cx);
        if !state
            .settings
            .buttons
            .iter()
            .any(|binding| binding.input_kind == InputKind::WaylandGlobal)
        {
            return None;
        }
        let selected = self
            .selected
            .and_then(|index| state.settings.buttons.get(index))
            .filter(|binding| binding.input_kind == InputKind::WaylandGlobal);
        let mut manual_id = None;
        let tr = tr();
        let (status, can_apply, can_configure) = match &state.wayland_global_status {
            _ if state.wayland_global.is_none() => {
                (tr.msg_shortcut_wayland_native_required(), false, false)
            }
            Status::Idle => (tr.msg_shortcut_wayland_ready(), true, false),
            Status::Connecting => (tr.msg_shortcut_wayland_waiting(), false, false),
            Status::Unavailable(error) => (tr.msg_shortcut_wayland_unavailable(error), true, false),
            Status::Connected {
                shortcuts,
                can_configure,
                notice,
            } => {
                let status = if let Some(notice) = notice {
                    notice.clone()
                } else if let Some(binding) = selected {
                    if !binding.enabled {
                        tr.msg_shortcut_wayland_disabled()
                    } else {
                        let id = id(&binding.input);
                        match shortcuts.get(&id).map(String::as_str) {
                            Some("") => {
                                if is_hyprland_session() {
                                    manual_id = Some(format!("{}:{id}", crate::APP_ID));
                                    tr.msg_shortcut_wayland_assign_hyprland()
                                } else {
                                    let status = tr.msg_shortcut_wayland_registered(&id);
                                    manual_id = Some(id);
                                    status
                                }
                            }
                            Some(key) => tr.msg_shortcut_wayland_assignment(key),
                            None => tr.msg_shortcut_wayland_unassigned(),
                        }
                    }
                } else {
                    tr.msg_shortcut_wayland_count(shortcuts.len())
                };
                (status, true, *can_configure)
            }
        };
        Some(
            div()
                .border_t_1()
                .border_color(rgb(colors::BLUE_GREY_400))
                .pt(px(4.0))
                .child(div().child(status))
                .child(
                    div()
                        .flex()
                        .gap(px(4.0))
                        .child(
                            Button::new("apply-wayland-global-shortcuts")
                                .label(tr.msg_shortcut_wayland_apply())
                                .disabled(!can_apply)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.shortcuts.read(cx).register_wayland_shortcuts(true);
                                })),
                        )
                        .children(manual_id.map(|id| {
                            Button::new("copy-wayland-global-shortcut-id")
                                .label(tr.msg_shortcut_wayland_copy_id())
                                .on_click(move |_, _, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(id.clone()));
                                })
                        }))
                        .when(can_configure, |row| {
                            row.child(
                                Button::new("configure-wayland-global-shortcuts")
                                    .label(tr.msg_shortcut_wayland_configure())
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        if let Some(monitor) =
                                            &this.shortcuts.read(cx).wayland_global
                                        {
                                            monitor.configure();
                                        }
                                    })),
                            )
                        }),
                ),
        )
    }

    pub(super) fn entries(&self, cx: &Context<Self>) -> impl IntoElement {
        let rows = &self.shortcuts.read(cx).settings.buttons;
        let palette = Palette::get(cx);
        shortcut_card(palette).flex_1().min_h(px(73.0)).child(
            div()
                .id("shortcut-entries")
                .min_h_0()
                .size_full()
                .overflow_y_scroll()
                .px(px(8.0))
                .pr(px(25.0))
                .pb(px(8.0))
                .children(rows.iter().enumerate().map(|(index, row)| {
                    div()
                        .flex()
                        .h(px(30.0))
                        .mt(px(8.0))
                        .pr(px(5.0))
                        .items_center()
                        .rounded(px(4.0))
                        .shadow_sm()
                        .bg(if self.selected == Some(index) {
                            palette.tone(0xe4eaed, 0x6b6b6b)
                        } else {
                            palette.panel()
                        })
                        .child(
                            Button::new(("shortcut-row", index))
                                .text()
                                .flex_1()
                                .h(px(30.0))
                                .px_0()
                                .justify_start()
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .w_full()
                                        .overflow_hidden()
                                        .child(gesture_badge(
                                            row.input_kind,
                                            row.trigger.is_axis(),
                                            34.0,
                                            30.0,
                                        ))
                                        .child(
                                            div()
                                                .flex()
                                                .min_w_0()
                                                .flex_col()
                                                .items_start()
                                                .pl(px(5.0))
                                                .line_height(px(12.0))
                                                .child(
                                                    div()
                                                        .text_size(px(11.0))
                                                        .font_features(all_small_caps())
                                                        .child(row.name.as_ref().map_or_else(
                                                            || row.trigger.label(),
                                                            |name| {
                                                                tr().msg_shortcut_named_entry(
                                                                    row.trigger.label(),
                                                                    name,
                                                                )
                                                            },
                                                        )),
                                                )
                                                .child(div().text_size(px(12.0)).truncate().child(
                                                    descriptor(
                                                        &row.input,
                                                        row.input_kind,
                                                        row.trigger.is_axis(),
                                                    ),
                                                )),
                                        ),
                                )
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.select(index, window, cx)
                                })),
                        )
                        .child(
                            div()
                                .px(px(6.0))
                                .font_features(all_small_caps())
                                .child(tr().msg_shortcut_action_count(row.actions.len())),
                        )
                        .child(
                            toggle_switch(
                                cx,
                                ("shortcut-enabled", index),
                                tr().msg_shortcut_enable(),
                                row.enabled,
                            )
                            .on_change({
                                let shortcuts = self.shortcuts.clone();
                                move |enabled, _, _, cx| {
                                    shortcuts.update(cx, |state, cx| {
                                        state.settings.buttons[index].enabled = enabled;
                                        cx.notify();
                                    })
                                }
                            }),
                        )
                        .child(
                            toolbar_button(
                                ("remove-shortcut", index),
                                Icon::default()
                                    .path("rfp/delete.svg")
                                    .text_color(palette.tone(0xf00018, 0xff6574)),
                                15.0,
                            )
                            .size(px(24.0))
                            .tooltip(tr().msg_shortcut_remove())
                            .accessibility_label(tr().msg_shortcut_remove())
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    this.selected = None;
                                    this.shortcuts.update(cx, |state, cx| {
                                        state.settings.buttons.remove(index);
                                        cx.notify();
                                    });
                                    cx.notify();
                                },
                            )),
                        )
                })),
        )
    }
}

/// Adds the preferred global trigger of each captured key, when the
/// compositor provides global shortcuts.
#[cfg(target_os = "linux")]
fn with_wayland_global_gestures(
    state: &Shortcuts,
    mut captured: Vec<CapturedGesture>,
) -> Vec<CapturedGesture> {
    if state.wayland_global.is_some() {
        let global: Vec<_> = captured
            .iter()
            .filter(|gesture| gesture.input_kind == InputKind::Keyboard)
            .filter_map(|gesture| {
                crate::app::shortcuts::wayland_global::preferred_trigger(&gesture.name)
            })
            .map(|name| CapturedGesture {
                name,
                input_kind: InputKind::WaylandGlobal,
                axis: false,
            })
            .collect();
        for gesture in global {
            if !captured.contains(&gesture) {
                captured.push(gesture);
            }
        }
    }
    captured
}

fn gesture_picker(
    gesture: Option<&CapturedGesture>,
    captured: Vec<CapturedGesture>,
    capturing: bool,
    palette: Palette,
    editor: WeakEntity<ShortcutEditor>,
) -> impl IntoElement {
    capture_selector(
        "captured-gesture",
        div()
            .flex()
            .items_center()
            .gap(px(5.0))
            .when_some(gesture, |field, gesture| {
                field
                    .child(gesture_badge(gesture.input_kind, gesture.axis, 28.0, 24.0))
                    .child(gesture.label())
            }),
        captured.is_empty() || capturing,
        palette,
    )
    .dropdown_menu(move |mut menu, _, _| {
        menu = menu.min_w(px(420.0));
        for gesture in &captured {
            let gesture = gesture.clone();
            let editor = editor.clone();
            menu = menu.item(
                PopupMenuItem::new(gesture.label()).on_click(move |_, _, cx| {
                    let _ = editor.update(cx, |editor, cx| {
                        if editor
                            .selected_trigger
                            .is_some_and(|trigger| trigger.is_axis() != gesture.axis)
                        {
                            editor.selected_trigger = None;
                        }
                        editor.selected_gesture = Some(gesture.clone());
                        cx.notify();
                    });
                }),
            );
        }
        menu
    })
}

fn trigger_picker(
    gesture: Option<&CapturedGesture>,
    selected: Option<Trigger>,
    choices: &'static [Trigger],
    capturing: bool,
    palette: Palette,
    shortcut_editor: WeakEntity<ShortcutEditor>,
) -> impl IntoElement {
    capture_selector(
        "shortcut-type",
        div().flex().items_center().gap(px(5.0)).when_some(
            gesture.zip(selected),
            |field, (gesture, trigger)| {
                field
                    .child(
                        div()
                            .w(px(28.0))
                            .h(px(24.0))
                            .rounded_tl(px(4.0))
                            .rounded_bl(px(4.0))
                            .bg(gesture_style(gesture.input_kind, gesture.axis).0),
                    )
                    .child(div().font_features(all_small_caps()).child(trigger.label()))
            },
        ),
        gesture.is_none() || capturing,
        palette,
    )
    .dropdown_menu(move |menu, _, _| {
        choices
            .iter()
            .copied()
            .fold(menu.min_w(px(420.0)), |menu, trigger| {
                let editor = shortcut_editor.clone();
                menu.item(
                    PopupMenuItem::new(trigger.label()).on_click(move |_, _, cx| {
                        let _ = editor.update(cx, |editor, cx| {
                            editor.selected_trigger = Some(trigger);
                            cx.notify();
                        });
                    }),
                )
            })
    })
}

fn capture_button(
    capturing: bool,
    remaining: Option<f32>,
    palette: Palette,
    cx: &Context<ShortcutEditor>,
) -> impl IntoElement {
    let capture_color = if capturing {
        palette.tone(0xc6c9cb, 0x757575).into()
    } else {
        palette.mid
    };
    div()
        .relative()
        .size(px(32.0))
        .flex_shrink_0()
        .child(
            toolbar_button(
                "capture-gestures",
                Icon::default()
                    .path("rfp/input.svg")
                    .text_color(capture_color),
                28.0,
            )
            .size(px(32.0))
            .tooltip(tr().msg_shortcut_start_capture())
            .accessibility_label(tr().msg_shortcut_start_capture())
            .disabled(capturing)
            .on_click(cx.listener(|this, _, _, cx| {
                this.selected_gesture = None;
                this.selected_trigger = None;
                this.shortcuts.update(cx, Shortcuts::capture);
                cx.notify();
            })),
        )
        .when_some(remaining, |button, remaining| {
            button.child(
                div()
                    .absolute()
                    .left(px(3.0))
                    .right(px(3.0))
                    .bottom(px(1.0))
                    .h(px(2.0))
                    .bg(palette.tone(0xe2e6e8, 0x626262))
                    .child(div().h_full().w(gpui::relative(remaining)).bg(palette.mid)),
            )
        })
}

fn capture_row(
    label: String,
    picker: impl IntoElement,
    clear: Option<Button>,
    action: impl IntoElement,
) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .h(px(35.0))
        .gap(px(10.0))
        .pl(px(5.0))
        .child(
            div()
                .w(px(52.0))
                .flex_shrink_0()
                .whitespace_nowrap()
                .child(label),
        )
        .child(
            div()
                .relative()
                .flex_1()
                .min_w_0()
                .child(picker)
                .when_some(clear, |field, clear| {
                    field.child(div().absolute().right(px(15.0)).top(px(3.0)).child(clear))
                }),
        )
        .child(action)
}

fn clear_capture_field(id: &'static str, label: String, palette: Palette) -> Button {
    toolbar_button(
        id,
        Icon::default()
            .path("rfp/close.svg")
            .text_color(palette.ink()),
        12.0,
    )
    .size(px(22.0))
    .tooltip(label.clone())
    .accessibility_label(label)
}

fn capture_selector(
    id: &'static str,
    label: impl IntoElement,
    disabled: bool,
    palette: Palette,
) -> Button {
    Button::new(id)
        .text()
        .w_full()
        .h(px(28.0))
        .px_0()
        .rounded(px(0.0))
        .disabled(disabled)
        .accessibility_label(if id == "captured-gesture" {
            tr().msg_shortcut_gesture()
        } else {
            tr().msg_shortcut_shortcut()
        })
        .child(
            div()
                .size_full()
                .flex()
                .items_center()
                .justify_between()
                .border_b_1()
                .border_color(palette.tone(0xb2b2b2, 0x858585))
                .child(label)
                .child(
                    Icon::default()
                        .path("rfp/chevron-down.svg")
                        .size(px(9.0))
                        .text_color(if disabled {
                            palette.tone(0xdadada, 0x797979)
                        } else {
                            palette.ink()
                        }),
                ),
        )
}

fn gesture_style(kind: InputKind, axis: bool) -> (gpui::Rgba, &'static str) {
    match (kind, axis) {
        (InputKind::Keyboard | InputKind::WaylandGlobal, _) => {
            (rgb(0xbd6eca), "rfp/keyboard-outline.svg")
        }
        (InputKind::Mouse, false) => (rgb(colors::MOUSE_INPUT), "rfp/mouse.svg"),
        (InputKind::Mouse, true) => (rgb(colors::MOUSE_INPUT), "rfp/mouse-move-vertical.svg"),
        (InputKind::TCode, _) => (rgb(0xd8494c), "rfp/alpha-t-box-outline.svg"),
        (InputKind::Gamepad, _) => (rgb(0xf4b800), "rfp/microsoft-xbox-controller.svg"),
    }
}

fn gesture_badge(kind: InputKind, axis: bool, width: f32, height: f32) -> impl IntoElement {
    let (color, icon) = gesture_style(kind, axis);
    div()
        .flex()
        .items_center()
        .justify_center()
        .w(px(width))
        .h(px(height))
        .flex_shrink_0()
        .rounded_tl(px(4.0))
        .rounded_bl(px(4.0))
        .bg(color)
        .child(
            Icon::default()
                .path(icon)
                .size(px(height - 6.0))
                .text_color(rgb(0x000000)),
        )
}
