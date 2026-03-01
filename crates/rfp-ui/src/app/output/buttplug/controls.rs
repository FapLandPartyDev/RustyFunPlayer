//! The Buttplug output panel: connection toolbar, device mapping and ranges.

use std::collections::BTreeSet;

use gpui::{Context, FontWeight, IntoElement, Window, div, prelude::*, px, rgb};
use gpui_component::{
    Disableable, Sizable,
    button::{Button, ButtonVariants},
    input::Input,
    menu::{DropdownMenu, PopupMenuItem},
    slider::Slider,
};
use rfp_adapters::outputs::buttplug::{Mapping, UpdateMode};

use super::{ButtplugOutput, EndpointOwner, glyph, update_label};
use crate::{
    app::{
        output::{Connection, OutputDetail, Player, toolbar, toolbar_button},
        settings::OutputKind,
        theme::{Palette, colors},
        widgets::{all_small_caps, choice::choice_items, motion::Disclosure, range},
    },
    i18n::tr,
};

impl Player {
    pub(in crate::app::output) fn buttplug_controls(
        &self,
        index: usize,
        output: &ButtplugOutput,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let owner = EndpointOwner {
            index,
            field: output.endpoint.entity_id(),
        };
        let connected = output.live.connection == Connection::Connected;
        let expanded = self.output_expanded;
        let disclosure = Disclosure::new(("buttplug-disclosure", index), expanded, window, cx);
        let settings_view = cx.entity().downgrade();
        div()
            .id(("buttplug-output", index))
            .child(toolbar::output_toolbar(
                [
                    toolbar::connect_button("buttplug-connect", connected)
                        .loading(output.live.connection.busy())
                        .disabled(output.live.connection.busy())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if this.buttplug_at(owner).is_none() {
                                return;
                            }
                            if connected {
                                this.disconnect_buttplug(index, cx);
                            } else {
                                this.connect_buttplug(index, false, cx);
                            }
                        }))
                        .into_any_element(),
                    toolbar::auto_connect_button(
                        "buttplug-auto-connect",
                        output.settings.auto_connect,
                        19.0,
                        toolbar::AutoConnectMark::Tinted,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(output) = this.buttplug_at_mut(owner) {
                            output.set_auto_connect(None);
                            cx.notify();
                        }
                    }))
                    .into_any_element(),
                    toolbar_button("buttplug-scan", glyph("magnify-scan"), 20.0)
                        .tooltip(tr().msg_output_buttplug_toggle_scan())
                        .disabled(!connected)
                        .when(output.feedback.scanning, |button| {
                            button.bg(rgb(colors::TOGGLED))
                        })
                        .on_click(cx.listener(move |this, _, _, _| {
                            if let Some(session) = this
                                .buttplug_at(owner)
                                .and_then(|output| output.session.as_ref())
                            {
                                session.toggle_scan();
                            }
                        }))
                        .into_any_element(),
                ],
                toolbar::update_settings_menu(
                    toolbar::update_settings_button(
                        "buttplug-timing",
                        "rfp/timer-cog-outline.svg",
                        19.0,
                    ),
                    move |cx| {
                        let view = settings_view.upgrade()?;
                        let output = view.read(cx).buttplug_at(owner)?;
                        let frequency = 1000.0 / f64::from(output.settings.interval_ms);
                        let text = tr();
                        Some(
                            toolbar::update_settings_panel(5.0)
                                .child(
                                    div()
                                        .font_features(all_small_caps())
                                        .font_weight(FontWeight::BOLD)
                                        .child(text.msg_output_file_fixed_update()),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .justify_between()
                                        .text_size(px(11.0))
                                        .child(text.msg_output_buttplug_average(
                                            text.msg_unit_hertz(
                                                text.integer(output.feedback.fixed_rate),
                                            ),
                                        ))
                                        .child(text.msg_output_buttplug_jitter(
                                            text.msg_unit_hertz(
                                                text.integer(output.feedback.fixed_jitter),
                                            ),
                                        )),
                                )
                                .child(Slider::new(&output.interval))
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .child(text.msg_unit_hertz(text.number(frequency, 1))),
                                )
                                .child(
                                    div()
                                        .border_t_1()
                                        .border_color(rgb(0xdddddd))
                                        .pt(px(5.0))
                                        .font_features(all_small_caps())
                                        .font_weight(FontWeight::BOLD)
                                        .child(text.msg_output_buttplug_polled_update()),
                                )
                                .child(div().text_size(px(11.0)).child(
                                    text.msg_output_polled_error(text.msg_unit_milliseconds(
                                        text.number(output.feedback.polled_error_ms, 2),
                                    )),
                                ))
                                .into_any_element(),
                        )
                    },
                ),
                toolbar_button("buttplug-expand", disclosure.icon(), 19.0)
                    .tooltip(if expanded {
                        tr().msg_output_collapse()
                    } else {
                        tr().msg_output_expand()
                    })
                    .on_click(cx.listener(Self::toggle_output_expansion)),
                cx,
            ))
            .children(disclosure.body(|| self.buttplug_body(owner, output, window, cx)))
    }

    fn buttplug_body(
        &self,
        owner: EndpointOwner,
        output: &ButtplugOutput,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let disclosure = Disclosure::new(
            ("buttplug-map-disclosure", owner.index),
            output.settings.map_expanded,
            window,
            cx,
        );
        div()
            .p(px(20.0))
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .mb(px(16.0))
                    .child(crate::app::widgets::field_label(
                        tr().msg_output_network_endpoint_label(),
                        cx,
                    ))
                    .child(
                        div().w(px(242.0)).child(
                            Input::new(&output.endpoint)
                                .small()
                                .disabled(output.live.connection != Connection::Disconnected)
                                .aria_label(tr().msg_output_buttplug_endpoint()),
                        ),
                    ),
            )
            .when(!crate::app::ui::Interface::modern(cx), |panel| {
                panel.children(range::axis_grid(
                    OutputKind::Buttplug.label(),
                    self.axis_columns(window),
                    &output.ranges,
                    |axis| {
                        output
                            .settings
                            .axes
                            .get(&axis)
                            .is_none_or(|range| range.enabled)
                    },
                    false,
                    move |this, axis, cx| {
                        if let Some(output) = this.buttplug_at_mut(owner) {
                            output.toggle_axis(axis);
                            cx.notify();
                        }
                    },
                    window,
                    cx,
                ))
            })
            .child(
                div()
                    .mt(px(16.0))
                    .rounded(px(2.0))
                    .shadow_sm()
                    .bg(Palette::get(cx).panel())
                    .child(
                        Button::new("buttplug-mapping-expand")
                            .ghost()
                            .w_full()
                            .accessibility_label(tr().msg_output_buttplug_device_map())
                            .child(
                                div()
                                    .size_full()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .px(px(14.0))
                                    .font_features(all_small_caps())
                                    .font_weight(FontWeight::BOLD)
                                    .child(tr().msg_output_buttplug_device_map())
                                    .child(disclosure.icon().with_size(px(17.0))),
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(output) = this.buttplug_at_mut(owner) {
                                    output.settings.map_expanded = !output.settings.map_expanded;
                                    cx.notify();
                                }
                            })),
                    )
                    .children(disclosure.body(|| self.buttplug_map(owner, output, cx))),
            )
    }

    fn buttplug_map(
        &self,
        owner: EndpointOwner,
        output: &ButtplugOutput,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let selected_device = output
            .feedback
            .devices
            .iter()
            .find(|device| Some(*device) == output.draft.device.as_ref());
        let types: BTreeSet<_> = selected_device
            .into_iter()
            .flat_map(|device| {
                device
                    .actuators
                    .iter()
                    .map(|actuator| actuator.kind.clone())
            })
            .collect();
        let indices = selected_device.into_iter().flat_map(|device| {
            device.actuators.iter().filter_map(|actuator| {
                let available = output.settings.mappings.iter().all(|mapping| {
                    mapping.destination.device_index != device.index
                        || mapping.destination.actuator != *actuator
                });
                (available && Some(&actuator.kind) == output.draft.actuator.as_ref())
                    .then_some(actuator.index)
            })
        });
        let fit = |name: &str, index: u32| format!("{name} [{index}]");
        div()
            .px(px(10.0))
            .pb(px(10.0))
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                div()
                    .id("buttplug-mappings")
                    .max_h(px(150.0))
                    .overflow_y_scroll()
                    .children(
                        output
                            .settings
                            .mappings
                            .iter()
                            .enumerate()
                            .map(|(row, mapping)| {
                                Self::buttplug_mapping_row(owner, output, row, mapping, cx)
                            }),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(5.0))
                    .child(selector(
                        (owner, "buttplug-map-axis"),
                        tr().msg_output_buttplug_axes(),
                        60.0,
                        output.draft.axis,
                        self.axes
                            .iter()
                            .map(|axis| (axis.id, axis.id.to_string()))
                            .collect(),
                        |output, axis| output.draft.axis = axis,
                        cx,
                    ))
                    .child(selector(
                        (owner, "buttplug-map-device"),
                        tr().msg_output_buttplug_connected_devices(),
                        196.0,
                        output.draft.device.clone(),
                        output
                            .feedback
                            .devices
                            .iter()
                            .map(|device| {
                                (
                                    device.clone(),
                                    fit(
                                        device.display_name.as_deref().unwrap_or(&device.name),
                                        device.index,
                                    ),
                                )
                            })
                            .collect(),
                        |output, device| output.draft.select_device(device),
                        cx,
                    ))
                    .child(selector(
                        (owner, "buttplug-map-actuator"),
                        tr().msg_output_buttplug_actuator_types(),
                        118.0,
                        output.draft.actuator.clone(),
                        types
                            .into_iter()
                            .map(|kind| (kind.clone(), kind.label().to_owned()))
                            .collect(),
                        |output, kind| output.draft.set_actuator(kind),
                        cx,
                    ))
                    .child(selector(
                        (owner, "buttplug-map-index"),
                        tr().msg_output_buttplug_indices(),
                        62.0,
                        output.draft.index,
                        indices.map(|index| (index, index.to_string())).collect(),
                        |output, index| output.draft.index = index,
                        cx,
                    ))
                    .child(
                        toolbar_button("buttplug-map-add", glyph("plus"), 19.0)
                            .disabled(output.selected_mapping().is_none())
                            .tooltip(tr().msg_common_add())
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(output) = this.buttplug_at_mut(owner)
                                    && let Some(mapping) = output.selected_mapping()
                                {
                                    output.settings.mappings.push(mapping);
                                    output.draft.index = None;
                                    output.update_motion();
                                    cx.notify();
                                }
                            })),
                    ),
            )
    }
    fn buttplug_mapping_row(
        owner: EndpointOwner,
        output: &ButtplugOutput,
        row: usize,
        mapping: &Mapping,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let destination = mapping.destination.clone();
        let remove = destination.clone();
        let available = output.feedback.devices.iter().any(|device| {
            device.index == destination.device_index
                && device.name.eq_ignore_ascii_case(&mapping.device_name)
                && device.actuators.contains(&destination.actuator)
        });
        let mode = mapping.mode;
        let view = cx.entity().downgrade();
        let detail = |label: String, value: String| {
            div()
                .flex()
                .h(px(12.0))
                .items_center()
                .text_size(px(11.0))
                .child(div().w(px(55.0)).font_weight(FontWeight::BOLD).child(label))
                .child(div().min_w_0().truncate().child(value))
        };
        div()
            .flex()
            .items_center()
            .min_h(px(24.0))
            .rounded(px(4.0))
            .shadow_sm()
            .mt(px(4.0))
            .mx(px(4.0))
            .bg(Palette::get(cx).panel())
            .gap(px(5.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .w(px(28.0))
                    .h(px(24.0))
                    .bg(rgb(if available { 0xd0ead6 } else { 0xf5d5d5 }))
                    .child(
                        glyph(if available {
                            "power-plug"
                        } else {
                            "power-plug-off"
                        })
                        .with_size(px(16.0)),
                    ),
            )
            .child(
                div()
                    .ml(px(5.0))
                    .font_weight(FontWeight::BOLD)
                    .child(mapping.axis.to_string()),
            )
            .child(glyph("transfer-right").with_size(px(16.0)))
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .child(detail(
                        tr().msg_output_buttplug_device_label(),
                        format!("{}/{}", mapping.device_name, destination.device_index),
                    ))
                    .child(detail(
                        tr().msg_output_buttplug_actuator_label(),
                        format!(
                            "{}/{}",
                            destination.actuator.kind.label(),
                            destination.actuator.index
                        ),
                    )),
            )
            .child(
                div()
                    .text_size(px(12.0))
                    .font_weight(FontWeight::BOLD)
                    .child(tr().msg_output_buttplug_update_label()),
            )
            .child(
                Button::new(("buttplug-update-mode", row))
                    .ghost()
                    .small()
                    .w(px(98.0))
                    .label(update_label(mode))
                    .accessibility_label(tr().msg_output_buttplug_update_mode())
                    .dropdown_menu(move |menu, _, _| {
                        let view = view.clone();
                        let destination = destination.clone();
                        choice_items(
                            menu,
                            [UpdateMode::Fixed, UpdateMode::Polled]
                                .map(|choice| (choice, update_label(choice))),
                            |&choice| choice == mode,
                            move |choice, _, cx| {
                                let _ = view.update(cx, |this, cx| {
                                    if let Some(output) = this.buttplug_at_mut(owner)
                                        && let Some(mapping) = output
                                            .settings
                                            .mappings
                                            .iter_mut()
                                            .find(|mapping| mapping.destination == destination)
                                    {
                                        mapping.mode = choice;
                                        output.update_motion();
                                        cx.notify();
                                    }
                                });
                            },
                        )
                    }),
            )
            .child(
                toolbar_button(("buttplug-remove-mapping", row), glyph("delete"), 16.0)
                    .w(px(24.0))
                    .h(px(24.0))
                    .text_color(rgb(0xa72f35))
                    .tooltip(tr().msg_common_remove())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(output) = this.buttplug_at_mut(owner) {
                            output
                                .settings
                                .mappings
                                .retain(|mapping| mapping.destination != remove);
                            output.update_motion();
                            cx.notify();
                        }
                    })),
            )
    }
}

fn selector<T: Clone + Eq + 'static>(
    key: (EndpointOwner, &'static str),
    placeholder: String,
    width: f32,
    selected: Option<T>,
    choices: Vec<(T, String)>,
    change: impl Fn(&mut ButtplugOutput, Option<T>) + Copy + 'static,
    cx: &Context<Player>,
) -> impl IntoElement {
    let (owner, id) = key;
    let label = choices
        .iter()
        .find(|(choice, _)| Some(choice) == selected.as_ref())
        .map(|(_, label)| label.clone())
        .unwrap_or_else(|| placeholder.clone());
    let view = cx.entity().downgrade();
    Button::new(id)
        .ghost()
        .small()
        .w(px(width))
        .disabled(choices.is_empty())
        .label(label)
        .accessibility_label(placeholder)
        .dropdown_menu(move |mut menu, _, _| {
            if selected.is_some() {
                let view = view.clone();
                menu = menu.item(
                    PopupMenuItem::new(tr().msg_output_buttplug_clear()).on_click(
                        move |_, _, cx| {
                            let _ = view.update(cx, |this, cx| {
                                if let Some(output) = this.buttplug_at_mut(owner) {
                                    change(output, None);
                                    cx.notify();
                                }
                            });
                        },
                    ),
                );
            }
            let view = view.clone();
            choice_items(
                menu,
                choices.iter().cloned(),
                |item| Some(item) == selected.as_ref(),
                move |selection, _, cx| {
                    let _ = view.update(cx, |this, cx| {
                        if let Some(output) = this.buttplug_at_mut(owner) {
                            change(output, Some(selection));
                            cx.notify();
                        }
                    });
                },
            )
        })
}
