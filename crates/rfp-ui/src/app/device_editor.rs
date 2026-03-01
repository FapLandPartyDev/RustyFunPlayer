//! Edit device profiles in the Settings window and apply valid changes live.

use crate::app::widgets::modal::Modal;
use crate::app::{theme::Palette, widgets::choice::choice_items};
use gpui::{
    ClipboardItem, Context, Entity, FontWeight, IntoElement, Render, ScrollHandle, StyleRefinement,
    Subscription, Window, div, prelude::*, px,
};
use gpui_base::CheckboxState;
use gpui_component::{
    Disableable, Icon, Sizable,
    button::{Button, ButtonVariants},
    input::{Input, InputState, NumberInput},
    menu::DropdownMenu,
    scroll::{Scrollbar, ScrollbarMode},
};
use gpui_component_assets::IconName;
use rfp_core::device::{AxisDefinition, DeviceDefinition};

use super::{
    device_catalog::{self, Devices},
    widgets::{help_badge, material_checkbox, toolbar_button},
};
use crate::i18n::tr;

const AXIS_NAME_WIDTH: f32 = 67.0;
const FRIENDLY_NAME_WIDTH: f32 = 130.0;
const DEFAULT_VALUE_WIDTH: f32 = 88.0;
const ENABLED_WIDTH: f32 = 66.0;
const REMOVE_WIDTH: f32 = 40.0;
const AXIS_SCROLLBAR_WIDTH: f32 = 16.0;

pub(super) struct DeviceEditor {
    devices: Entity<Devices>,
    rows: Vec<AxisEditor>,
    axis_scroll: ScrollHandle,
    precision: Entity<InputState>,
    fields: Vec<Subscription>,
    error: Option<String>,
}

#[derive(Clone)]
struct AxisEditor {
    name: Entity<InputState>,
    friendly_name: Entity<InputState>,
    default_value: Entity<InputState>,
}

#[derive(Clone, Copy, PartialEq)]
enum DeviceNameAction {
    Add,
    Clone,
    Rename,
}

impl DeviceEditor {
    pub fn new(devices: Entity<Devices>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let precision = cx.new(|cx| InputState::new(window, cx).min(1.0).max(10.0).step(1.0));
        let mut editor = Self {
            devices,
            rows: Vec::new(),
            axis_scroll: ScrollHandle::default(),
            precision,
            fields: Vec::new(),
            error: None,
        };
        editor.reload(window, cx);
        editor
    }

    fn update_model(
        &mut self,
        cx: &mut Context<Self>,
        action: impl FnOnce(&mut Devices) -> Result<(), String>,
    ) -> bool {
        match self.devices.update(cx, |devices, cx| {
            let result = action(devices);
            if result.is_ok() {
                cx.notify();
            }
            result
        }) {
            Ok(()) => {
                self.error = None;
                cx.notify();
                true
            }
            Err(error) => {
                self.error = Some(error);
                cx.notify();
                false
            }
        }
    }

    fn reload(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.fields.clear();
        let device = self.devices.read(cx).selected().clone();
        self.precision.update(cx, |input, cx| {
            input.set_value(device.output_precision.to_string(), window, cx);
        });
        // NumberInput can change its rendered text without emitting an input
        // event. Match that text to the profile before a close or export.
        let mut observed = self.precision.read(cx).value();
        self.fields
            .push(cx.observe(&self.precision, move |editor, input, cx| {
                let value = input.read(cx).value();
                if value == observed {
                    return;
                }
                observed = value;
                editor.update_model(cx, |devices| {
                    devices.edit(|device| {
                        device.output_precision = observed
                            .parse()
                            .map_err(|_| tr().msg_device_error_precision_invalid())?;
                        Ok(())
                    })
                });
            }));
        self.rows.clear();
        for (index, axis) in device.axes.into_iter().flatten().flatten().enumerate() {
            let row = AxisEditor {
                name: cx.new(|cx| {
                    InputState::new(window, cx).default_value(axis.name.unwrap_or_default())
                }),
                friendly_name: cx.new(|cx| {
                    InputState::new(window, cx)
                        .default_value(axis.friendly_name.unwrap_or_default())
                }),
                default_value: cx.new(|cx| {
                    InputState::new(window, cx)
                        .min(0.0)
                        .max(100.0)
                        .step(1.0)
                        .default_value((axis.default_value * 100.0).to_string())
                }),
            };
            self.fields.extend(
                [&row.name, &row.friendly_name, &row.default_value]
                    .into_iter()
                    .enumerate()
                    .map(|(field, input)| {
                        let mut observed = input.read(cx).value();
                        cx.observe(input, move |editor, input, cx| {
                            let value = input.read(cx).value();
                            // Focus changes also notify. Keep the stored
                            // double exact if the percent text is unchanged.
                            if value == observed {
                                return;
                            }
                            observed = value;
                            editor.edit_axis(index, cx, |axis| {
                                match field {
                                    0 => axis.name = Some(observed.trim().to_ascii_uppercase()),
                                    1 => axis.friendly_name = Some(observed.trim().to_owned()),
                                    _ => {
                                        let percent: f64 = observed
                                            .parse()
                                            .map_err(|_| tr().msg_device_error_default_invalid())?;
                                        axis.default_value = percent / 100.0;
                                    }
                                }
                                Ok(())
                            });
                        })
                    }),
            );
            self.rows.push(row);
        }
        cx.notify();
    }

    fn edit_axis(
        &mut self,
        index: usize,
        cx: &mut Context<Self>,
        update: impl FnOnce(&mut AxisDefinition) -> Result<(), String>,
    ) -> bool {
        self.update_model(cx, |devices| {
            devices.edit(|device| {
                let axis = device
                    .axes
                    .as_mut()
                    .and_then(|axes| axes.get_mut(index))
                    .and_then(Option::as_mut)
                    .ok_or_else(device_catalog::axis_unavailable)?;
                update(axis)
            })
        })
    }

    fn name_prompt(&self, action: DeviceNameAction, window: &mut Window, cx: &mut Context<Self>) {
        let current = self
            .devices
            .read(cx)
            .selected()
            .name
            .as_deref()
            .unwrap_or_default();
        let initial = if action == DeviceNameAction::Clone {
            tr().msg_device_clone_name(current)
        } else if action == DeviceNameAction::Rename {
            current.to_owned()
        } else {
            String::new()
        };
        let input = cx.new(|cx| InputState::new(window, cx).default_value(initial));
        let editor = cx.entity().downgrade();
        window.open_alert_modal(cx, move |dialog, _, _| {
            let owner = editor.clone();
            let name = input.clone();
            dialog
                .title(match action {
                    DeviceNameAction::Clone => tr().msg_device_clone_title(),
                    DeviceNameAction::Rename => tr().msg_device_rename_title(),
                    DeviceNameAction::Add => tr().msg_device_add(),
                })
                .centered()
                .child(
                    Input::new(&input)
                        .small()
                        .aria_label(tr().msg_device_name()),
                )
                .confirm()
                .on_ok(move |_, window, cx| {
                    let name = name.read(cx).value().trim().to_owned();
                    owner
                        .update(cx, |this, cx| {
                            let changed = this.update_model(cx, |devices| {
                                if action == DeviceNameAction::Clone {
                                    devices.clone_as(name)
                                } else if action == DeviceNameAction::Add {
                                    devices.insert(DeviceDefinition {
                                        name: Some(name),
                                        ..DeviceDefinition::default()
                                    })
                                } else {
                                    devices.edit(|device| {
                                        device.name = Some(name);
                                        Ok(())
                                    })
                                }
                            });
                            if changed {
                                this.reload(window, cx);
                            }
                            changed
                        })
                        .unwrap_or(false)
                })
        });
    }

    fn add_alias(&self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let input = cx.new(|cx| InputState::new(window, cx));
        let editor = cx.entity().downgrade();
        window.open_alert_modal(cx, move |dialog, _, _| {
            let owner = editor.clone();
            let field = input.clone();
            dialog
                .title(tr().msg_device_funscript_name())
                .centered()
                .child(
                    Input::new(&input)
                        .small()
                        .aria_label(tr().msg_device_funscript_name()),
                )
                .confirm()
                .on_ok(move |_, _, cx| {
                    let alias = field.read(cx).value().trim().to_owned();
                    owner
                        .update(cx, |this, cx| {
                            this.edit_axis(index, cx, |axis| {
                                let names = axis.funscript_names.as_mut().ok_or_else(|| {
                                    tr().msg_device_error_funscript_names_missing()
                                })?;
                                let mut added = false;
                                for alias in alias.split(',').filter_map(|name| {
                                    name.rsplit('.')
                                        .map(str::trim)
                                        .find(|part| !part.is_empty())
                                }) {
                                    if names.iter().flatten().any(|name| {
                                        rfp_core::text::ordinal::equals_utf16(
                                            name.encode_utf16(),
                                            alias.encode_utf16(),
                                        )
                                    }) {
                                        continue;
                                    }
                                    names.push(Some(alias.to_owned()));
                                    added = true;
                                }
                                if !added {
                                    return Err(tr().msg_device_error_funscript_name_exists());
                                }
                                Ok(())
                            })
                        })
                        .unwrap_or(false)
                })
        });
    }

    fn paste(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(contents) = cx.read_from_clipboard().and_then(|item| item.text()) else {
            return;
        };
        if self.update_model(cx, |devices| {
            let device: DeviceDefinition = serde_json::from_str(&contents)
                .map_err(|_| tr().msg_device_error_clipboard_invalid())?;
            devices.insert(device)
        }) {
            self.reload(window, cx);
        }
    }

    fn copy(&self, cx: &mut Context<Self>) {
        let current = self.devices.read(cx).selected();
        let Ok(serde_json::Value::Object(mut json)) = serde_json::to_value(current) else {
            return;
        };
        json.remove("IsDefault");
        if let Ok(text) = serde_json::to_string_pretty(&json) {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }

    fn line(
        &self,
        index: usize,
        input: &AxisEditor,
        axis: &AxisDefinition,
        unlocked: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let palette = Palette::get(cx);
        let aliases = axis.funscript_names.iter().flatten().flatten();
        axis_columns()
            .min_h(px(33.0))
            .flex_shrink_0()
            .when(index + 1 < self.rows.len(), |row| {
                row.border_b_1()
                    .border_color(palette.tone(0xdcdcdc, 0x535353))
            })
            .child(axis_text(
                AXIS_NAME_WIDTH,
                &input.name,
                axis.name.as_deref().unwrap_or_default(),
                tr().msg_device_axis_name(),
                unlocked,
            ))
            .child(axis_text(
                FRIENDLY_NAME_WIDTH,
                &input.friendly_name,
                axis.friendly_name.as_deref().unwrap_or_default(),
                tr().msg_device_friendly_name(),
                unlocked,
            ))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .pr(px(4.0))
                    .when(!unlocked, |names| {
                        names.child(aliases.cloned().collect::<Vec<_>>().join(", "))
                    })
                    .when(unlocked, |names| {
                        names.child(self.alias_editor(index, axis, cx))
                    }),
            )
            .child(
                div()
                    .w(px(DEFAULT_VALUE_WIDTH))
                    .flex_shrink_0()
                    .pr(px(10.0))
                    .text_right()
                    .when(!unlocked, |value| {
                        value
                            .text_size(px(12.0))
                            .text_color(palette.tone(0xbdbdbd, 0xa0a0a0))
                            .child(tr().msg_unit_percent(input.default_value.read(cx).value()))
                    })
                    .when(unlocked, |value| {
                        value.child(
                            NumberInput::new(&input.default_value)
                                .small()
                                .stepper(false)
                                .suffix("%")
                                .accessibility_label(tr().msg_device_default_value()),
                        )
                    }),
            )
            .child(centered_cell(
                ENABLED_WIDTH,
                material_checkbox(cx, ("enable-axis", index), axis.enabled)
                    .accessibility_label(tr().msg_device_enable_axis())
                    .on_change({
                        let owner = cx.entity().downgrade();
                        move |state, _, _, cx| {
                            let _ = owner.update(cx, |this, cx| {
                                this.update_model(cx, |devices| {
                                    devices.set_enabled(index, state == CheckboxState::Checked)
                                });
                            });
                        }
                    }),
            ))
            .child(centered_cell(
                REMOVE_WIDTH,
                toolbar_button(
                    ("remove-device-axis", index),
                    Icon::default()
                        .path("rfp/delete.svg")
                        .text_color(if unlocked {
                            palette.tone(0xf44357, 0xff7886)
                        } else {
                            palette.tone(0xfcc9ce, 0x966168)
                        }),
                    14.0,
                )
                .size(px(24.0))
                .disabled(!unlocked)
                .accessibility_label(tr().msg_device_remove_axis())
                .tooltip(tr().msg_common_remove())
                .on_click(cx.listener(move |this, _, window, cx| {
                    if this.update_model(cx, |devices| {
                        devices.edit(|device| {
                            let axes = device
                                .axes
                                .as_mut()
                                .ok_or_else(device_catalog::no_axis_list)?;
                            if index < axes.len() {
                                axes.remove(index);
                            }
                            Ok(())
                        })
                    }) {
                        this.reload(window, cx);
                    }
                })),
            ))
            .when(!unlocked, |row| {
                row.text_color(palette.tone(0x959595, 0xbebebe))
            })
    }

    fn alias_editor(
        &self,
        index: usize,
        axis: &AxisDefinition,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        div()
            .flex()
            .items_center()
            .flex_wrap()
            .gap(px(3.0))
            .children(
                axis.funscript_names
                    .iter()
                    .flatten()
                    .enumerate()
                    .filter_map(|(alias_index, name)| {
                        let name = name.as_ref()?.clone();
                        Some(
                            div()
                                .flex()
                                .items_center()
                                .px(px(4.0))
                                .gap(px(2.0))
                                .bg(Palette::get(cx).tone(0xeceff1, 0x575757))
                                .rounded(px(8.0))
                                .child(name)
                                .child(
                                    Button::new(("remove-alias", index * 4096 + alias_index))
                                        .ghost()
                                        .xsmall()
                                        .icon(Icon::default().path("rfp/close.svg"))
                                        .accessibility_label(
                                            tr().msg_device_remove_funscript_name(),
                                        )
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.edit_axis(index, cx, |axis| {
                                                if let Some(names) = &mut axis.funscript_names
                                                    && alias_index < names.len()
                                                {
                                                    names.remove(alias_index);
                                                }
                                                Ok(())
                                            });
                                        })),
                                ),
                        )
                    }),
            )
            .child(
                Button::new(("add-alias", index))
                    .ghost()
                    .xsmall()
                    .icon(IconName::Plus)
                    .accessibility_label(tr().msg_device_add_funscript_name())
                    .on_click(
                        cx.listener(move |this, _, window, cx| this.add_alias(index, window, cx)),
                    ),
            )
    }

    fn profile_controls(
        &self,
        selected: &DeviceDefinition,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let palette = Palette::get(cx);
        let unlocked = !selected.is_default;
        let current = selected.name.clone().unwrap_or_default();
        let names = self
            .devices
            .read(cx)
            .all()
            .filter_map(|device| {
                device
                    .name
                    .as_ref()
                    .map(|name| (name.clone(), profile_label(name, device.is_default)))
            })
            .collect::<Vec<_>>();
        let editor = cx.entity().downgrade();
        let action =
            |id, icon: Icon| toolbar_button(id, icon.text_color(palette.mid), 16.0).size(px(24.0));
        let selector = Button::new("device-profile")
            .text()
            .w_full()
            .h(px(34.0))
            .px_0()
            .rounded_none()
            .border_b_1()
            .border_color(palette.tone(0x888888, 0xa0a0a0))
            .accessibility_label(tr().msg_device_selected())
            .child(
                div()
                    .flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .gap(px(6.0))
                    .text_size(px(13.0))
                    .child(
                        div()
                            .min_w_0()
                            .text_ellipsis()
                            .font_weight(FontWeight::BOLD)
                            .child(profile_label(&current, selected.is_default)),
                    )
                    .child(
                        Icon::new(IconName::ChevronDown)
                            .size(px(10.0))
                            .flex_shrink_0(),
                    ),
            )
            .dropdown_menu(move |menu, _, _| {
                let editor = editor.clone();
                choice_items(
                    menu,
                    names.iter().cloned(),
                    |name| *name == current,
                    move |name, window, cx| {
                        let _ = editor.update(cx, |this, cx| {
                            this.devices.update(cx, |devices, cx| {
                                devices.select(&name);
                                cx.notify();
                            });
                            this.reload(window, cx);
                        });
                    },
                )
            })
            .trigger_style(StyleRefinement::default().w_full());
        div()
            .flex()
            .flex_shrink_0()
            .h(px(34.0))
            .items_center()
            .mt(px(18.0))
            .mb(px(4.0))
            .gap(px(10.0))
            .child(
                div()
                    .flex_shrink_0()
                    .w(px(94.0))
                    .child(crate::app::widgets::field_label(
                        tr().msg_device_selected_label(),
                        cx,
                    )),
            )
            .child(div().flex_1().min_w_0().child(selector))
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .child(
                        action("add-device", Icon::default().path("rfp/plus.svg"))
                            .tooltip(tr().msg_device_add())
                            .accessibility_label(tr().msg_device_add())
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.name_prompt(DeviceNameAction::Add, window, cx)
                            })),
                    )
                    .child(
                        action("clone-device", Icon::new(IconName::Copy))
                            .tooltip(tr().msg_device_clone_selected())
                            .accessibility_label(tr().msg_device_clone_selected())
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.name_prompt(DeviceNameAction::Clone, window, cx)
                            })),
                    )
                    .child(
                        action(
                            "import-device",
                            Icon::default().path("rfp/sync-reason-clipboard.svg"),
                        )
                        .tooltip(tr().msg_device_create_from_clipboard())
                        .accessibility_label(tr().msg_device_create_from_clipboard())
                        .on_click(cx.listener(|this, _, window, cx| this.paste(window, cx))),
                    )
                    .child(
                        action("copy-device", Icon::default().path("rfp/file-download.svg"))
                            .disabled(!unlocked)
                            .when(!unlocked, |button| button.opacity(0.4))
                            .tooltip(tr().msg_device_export_selected())
                            .accessibility_label(tr().msg_device_export_selected())
                            .on_click(cx.listener(|this, _, _, cx| this.copy(cx))),
                    )
                    .child(
                        action(
                            "rename-device",
                            Icon::default().path("rfp/file-replace-outline.svg"),
                        )
                        .disabled(!unlocked)
                        .when(!unlocked, |button| button.opacity(0.4))
                        .tooltip(tr().msg_device_rename_selected())
                        .accessibility_label(tr().msg_device_rename_selected())
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.name_prompt(DeviceNameAction::Rename, window, cx)
                        })),
                    )
                    .child(
                        toolbar_button(
                            "remove-device",
                            Icon::default()
                                .path("rfp/delete.svg")
                                .text_color(if unlocked {
                                    palette.tone(0xf44357, 0xff7886)
                                } else {
                                    palette.tone(0xf69ba4, 0xb06570)
                                }),
                            14.0,
                        )
                        .size(px(24.0))
                        .disabled(!unlocked)
                        .tooltip(tr().msg_device_remove_selected())
                        .accessibility_label(tr().msg_device_remove_selected())
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.devices.update(cx, |devices, cx| {
                                devices.remove();
                                cx.notify();
                            });
                            this.reload(window, cx);
                        })),
                    ),
            )
    }

    fn axis_table(&self, selected: &DeviceDefinition, cx: &Context<Self>) -> impl IntoElement {
        let palette = Palette::get(cx);
        let unlocked = !selected.is_default;
        device_card(palette)
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(
                axis_columns()
                    .h(px(36.0))
                    .flex_shrink_0()
                    .pr(px(AXIS_SCROLLBAR_WIDTH))
                    .border_b_1()
                    .border_color(palette.tone(0xdcdcdc, 0x535353))
                    .text_color(palette.tone(0x636363, 0xd5d5d5))
                    .font_weight(FontWeight::MEDIUM)
                    .child(
                        div()
                            .w(px(AXIS_NAME_WIDTH))
                            .pl(px(6.0))
                            .child(tr().msg_device_column_name()),
                    )
                    .child(
                        div()
                            .w(px(FRIENDLY_NAME_WIDTH))
                            .pl(px(6.0))
                            .child(tr().msg_device_friendly_name()),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .items_center()
                            .pl(px(6.0))
                            .gap(px(4.0))
                            // Keep the badge inside the column when the label does not fit.
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .child(tr().msg_device_funscript_names()),
                            )
                            .child(help_badge(
                                cx,
                                "axis-funscript-help",
                                tr().msg_device_funscript_names_help(),
                            )),
                    )
                    .child(centered_cell(
                        DEFAULT_VALUE_WIDTH,
                        tr().msg_device_default_value(),
                    ))
                    .child(centered_cell(ENABLED_WIDTH, tr().msg_common_enabled()))
                    .child(div().w(px(REMOVE_WIDTH))),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .relative()
                    .child(
                        div()
                            .id("device-axes")
                            .size_full()
                            .pr(px(AXIS_SCROLLBAR_WIDTH))
                            .overflow_y_scroll()
                            .track_scroll(&self.axis_scroll)
                            .children(
                                self.rows
                                    .iter()
                                    .zip(selected.axes.iter().flatten().flatten())
                                    .enumerate()
                                    .map(|(index, (input, axis))| {
                                        self.line(index, input, axis, unlocked, cx)
                                    }),
                            ),
                    )
                    .child(
                        div().absolute().inset_0().child(
                            Scrollbar::vertical(&self.axis_scroll)
                                .viewport_from_layout()
                                .mode(ScrollbarMode::Always)
                                .styles(|styles| {
                                    styles
                                        .track(|track| {
                                            track
                                                .width(px(AXIS_SCROLLBAR_WIDTH))
                                                .bg(palette.tone(0xf1f1f1, 0x373737).into())
                                        })
                                        .thumb(|thumb| {
                                            thumb
                                                .width(px(AXIS_SCROLLBAR_WIDTH))
                                                .inset(px(0.0))
                                                .radius(px(0.0))
                                                .bg(palette.tone(0xc5c5c5, 0x777777))
                                        })
                                }),
                        ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .h(px(49.0))
                    .items_center()
                    .justify_center()
                    .child(
                        toolbar_button("add-axis", Icon::default().path("rfp/plus.svg"), 18.0)
                            .size(px(32.0))
                            .rounded_full()
                            .bg(palette.light)
                            .text_color(super::theme::foreground(palette.light))
                            .shadow_sm()
                            .disabled(!unlocked)
                            .when(!unlocked, |button| {
                                button
                                    .bg(palette.tone(0xc9d1d6, 0x555d62))
                                    .text_color(palette.tone(0x9e9e9e, 0x959595))
                            })
                            .tooltip(tr().msg_device_add_axis())
                            .accessibility_label(tr().msg_device_add_axis())
                            .on_click(cx.listener(|this, _, window, cx| {
                                if this.update_model(cx, Devices::add_axis) {
                                    this.reload(window, cx);
                                }
                            })),
                    ),
            )
    }
}

impl Render for DeviceEditor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = Palette::get(cx);
        let devices = self.devices.read(cx);
        let selected = devices.selected();
        let unlocked = !selected.is_default;
        div()
            .size_full()
            .min_h_0()
            .flex()
            .flex_col()
            .text_color(palette.ink())
            .child(
                notice(
                    palette,
                    Icon::default()
                        .path("rfp/exclamation-thick.svg")
                        .size(px(24.0))
                        .text_color(palette.tone(0xf00018, 0xff7886)),
                    div()
                        .line_height(px(16.0))
                        .child(tr().msg_device_reset_notice())
                        .child(div().child(tr().msg_device_apply_notice())),
                )
                .h(px(51.0)),
            )
            .child(self.profile_controls(selected, cx))
            .when(!unlocked, |body| {
                body.child(
                    notice(
                        palette,
                        Icon::new(IconName::TriangleAlert)
                            .size(px(18.0))
                            .text_color(palette.tone(0xffd300, 0xffd74a)),
                        tr().msg_device_clone_notice(),
                    )
                    .h(px(32.0))
                    .mb(px(8.0)),
                )
            })
            .child(
                device_card(palette)
                    .flex()
                    .flex_shrink_0()
                    .h(px(48.0))
                    .items_center()
                    .px(px(10.0))
                    .gap(px(10.0))
                    .mb(px(9.0))
                    .child(crate::app::widgets::field_label(
                        tr().msg_device_output_precision_label(),
                        cx,
                    ))
                    .child(
                        div()
                            .when(!unlocked, |field| {
                                field
                                    .w(px(60.0))
                                    .text_right()
                                    .text_size(px(12.0))
                                    .text_color(palette.tone(0xbdbdbd, 0xa0a0a0))
                                    .pb(px(4.0))
                                    .border_b_1()
                                    .border_dashed()
                                    .border_color(palette.tone(0xbdbdbd, 0xa0a0a0))
                                    .child(self.precision.read(cx).value())
                            })
                            .when(unlocked, |field| {
                                field.w(px(82.0)).child(
                                    NumberInput::new(&self.precision)
                                        .small()
                                        .accessibility_label(tr().msg_device_output_precision()),
                                )
                            }),
                    ),
            )
            .child(self.axis_table(selected, cx))
            .when(devices.has_unavailable_profiles(), |body| {
                body.child(
                    div()
                        .mt(px(8.0))
                        .text_color(palette.tone(0x79520b, 0xffd74a))
                        .child(tr().msg_device_unavailable_profiles()),
                )
            })
            .when_some(self.error.clone(), |body, error| {
                body.child(
                    div()
                        .mt(px(8.0))
                        .text_color(palette.tone(0xa91212, 0xff7886))
                        .child(error),
                )
            })
    }
}

fn profile_label(name: &str, default: bool) -> String {
    if default {
        tr().msg_device_default_profile(name)
    } else {
        name.to_owned()
    }
}

fn device_card(palette: Palette) -> gpui::Div {
    div().rounded(px(4.0)).bg(palette.panel()).shadow_sm()
}

fn notice(palette: Palette, icon: Icon, text: impl IntoElement) -> gpui::Div {
    device_card(palette)
        .flex()
        .flex_shrink_0()
        .items_center()
        .child(centered_cell(64.0, icon))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .pl(px(30.0))
                .pr(px(10.0))
                .child(text),
        )
}

fn axis_columns() -> gpui::Div {
    div().flex().items_center().pl(px(10.0))
}

fn centered_cell(width: f32, element: impl IntoElement) -> gpui::Div {
    div()
        .w(px(width))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .child(element)
}

fn axis_text(
    width: f32,
    field: &Entity<InputState>,
    text: &str,
    label: String,
    unlocked: bool,
) -> impl IntoElement {
    div()
        .w(px(width))
        .flex_shrink_0()
        .pr(px(4.0))
        .when(!unlocked, |cell| cell.child(text.to_owned()))
        .when(unlocked, |cell| {
            cell.child(Input::new(field).small().aria_label(label))
        })
}
