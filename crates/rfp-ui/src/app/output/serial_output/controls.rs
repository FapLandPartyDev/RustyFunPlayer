//! The serial output panel: toolbar, port row and axis ranges.

use std::sync::Arc;

use gpui::{Context, EntityId, FontWeight, IntoElement, WeakEntity, Window, div, prelude::*, px};
use gpui_component::{
    Disableable, Icon, Sizable,
    input::Input,
    menu::{DropdownMenu, PopupMenuItem},
};

use super::SerialOutput;
use crate::{
    app::{
        Connection, Player,
        output::toolbar,
        settings::OutputKind,
        theme::Palette,
        widgets::{all_small_caps, motion::Disclosure, range, toolbar_button},
    },
    i18n::tr,
    serial_discovery,
};

impl Player {
    pub(in crate::app::output) fn serial_controls(
        &self,
        index: usize,
        output: &SerialOutput,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let disclosure = Disclosure::new(
            ("serial-disclosure", index),
            self.output_expanded,
            window,
            cx,
        );
        let toolbar = self.serial_toolbar(index, output, disclosure.icon(), cx);
        let material = crate::app::ui::Interface::modern(cx);
        let token = output.port.entity_id();
        let device = output.state.device.borrow().clone();
        let connected = output.live.connection == Connection::Connected;
        div()
            .id(("serial-panel", index))
            .flex()
            .flex_col()
            .child(toolbar)
            .children(disclosure.body(|| {
                div()
                    .p(px(20.0))
                    .flex()
                    .flex_col()
                    .child(self.serial_port_row(index, output, window, cx))
                    .when(!material, |panel| {
                        panel.children(self.serial_range_grid(index, output, window, cx))
                    })
                    .when_some(output.state.input.borrow().clone(), |card, input| {
                        card.child(div().text_size(px(11.0)).child(input))
                    })
                    .child(self.tcode_device_row(
                        ("serial-device", index),
                        &device,
                        connected,
                        Arc::new(move |player: &Player| {
                            player
                                .serial_instance(index, token)
                                .map(|output| (&output.state, &output.ranges))
                        }),
                        cx,
                    ))
            }))
    }

    /// Connect, auto-connect, update-settings and expand buttons.
    fn serial_toolbar(
        &self,
        index: usize,
        output: &SerialOutput,
        expand_icon: Icon,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let token = output.port.entity_id();
        let automatic = output.state.with_settings(|settings| settings.auto_connect);
        let connected = output.live.connection == Connection::Connected;
        let busy = output.live.connection.busy();
        toolbar::output_toolbar(
            [
                toolbar::connect_button("serial-connect", connected)
                    .loading(busy)
                    .disabled(
                        output.refreshing.is_some()
                            || !connected && !busy && output.port.read(cx).value().is_empty(),
                    )
                    .on_click(
                        cx.listener(move |this, _, _, cx| this.toggle_serial(index, token, cx)),
                    )
                    .into_any_element(),
                toolbar::auto_connect_button(
                    ("serial-auto-connect", index),
                    automatic,
                    20.0,
                    toolbar::AutoConnectMark::Toggled,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(output) = this.serial_instance(index, token) {
                        output.state.set_auto_connect(None);
                        cx.notify();
                    }
                }))
                .into_any_element(),
            ],
            self.serial_update_settings(index, token, cx),
            toolbar_button("serial-expand", expand_icon, 24.0)
                .tooltip(tr().msg_output_serial_settings())
                .on_click(cx.listener(Self::toggle_output_expansion)),
            cx,
        )
    }

    /// The port field with its discovered ports, the refresh button and the
    /// line settings.
    fn serial_port_row(
        &self,
        index: usize,
        output: &SerialOutput,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let token = output.port.entity_id();
        let palette = Palette::get(cx);
        let material = crate::app::ui::Interface::modern(cx);
        let scheme = crate::app::ui::style::Style::get(cx).scheme;
        let compact = material && f32::from(window.viewport_size().width) < 760.0;
        let locked =
            output.live.connection != Connection::Disconnected || output.live.worker.is_some();
        let ports_locked = !output.can_change_port();
        div()
            .flex()
            .items_center()
            .gap(px(3.0))
            .mb(px(if material { 0.0 } else { 17.0 }))
            .when(material, |row| row.gap(px(8.0)))
            .when(compact, |row| row.flex_wrap())
            .when(material, |row| {
                row.child(
                    div()
                        .w(px(120.0))
                        .when(compact, |label| label.w_full())
                        .child(tr().msg_output_serial_port()),
                )
            })
            .child(
                div()
                    .relative()
                    .flex()
                    .w(px(150.0))
                    .mr(px(7.0))
                    .items_center()
                    .map(|field| {
                        if material {
                            field
                                .w(px(260.0))
                                .max_w_full()
                                .h(px(40.0))
                                .px(px(12.0))
                                .mr_0()
                                .rounded(px(4.0))
                                .border_1()
                                .border_color(scheme.outline.hsla())
                        } else {
                            field
                                .border_b_1()
                                .border_color(palette.tone(0x868686, 0x9d9d9d))
                        }
                    })
                    .when(
                        !material && !output.port.read(cx).value().is_empty(),
                        |port| {
                            port.child(
                                div()
                                    .absolute()
                                    .top(px(-9.0))
                                    .left(px(2.0))
                                    .text_size(px(9.0))
                                    .text_color(palette.tone(0x626262, 0xaeaeae))
                                    .child(tr().msg_output_serial_port_placeholder()),
                            )
                        },
                    )
                    .child(
                        div().flex_1().min_w_0().child(
                            Input::new(&output.port)
                                .small()
                                .appearance(false)
                                .cleanable(true)
                                .disabled(ports_locked)
                                .aria_label(tr().msg_output_serial_port()),
                        ),
                    )
                    .child(
                        toolbar_button(
                            "serial-ports",
                            Icon::default().path("rfp/chevron-down.svg"),
                            18.0,
                        )
                        .w(px(20.0))
                        .h(px(24.0))
                        .disabled(ports_locked)
                        .tooltip(tr().msg_output_serial_select_port_tooltip())
                        .dropdown_menu({
                            let view = cx.entity().downgrade();
                            let ports = output.ports.clone();
                            move |menu, _, _| {
                                (0..ports.len()).fold(menu, |menu, entry| {
                                    menu.item(serial_port_item(
                                        &ports,
                                        entry,
                                        &view,
                                        (index, token),
                                    ))
                                })
                            }
                        }),
                    ),
            )
            .child(
                toolbar_button(
                    "serial-refresh",
                    Icon::default()
                        .path("rfp/refresh.svg")
                        .text_color(if material {
                            scheme.on_surface_variant.hsla()
                        } else {
                            crate::app::theme::foreground(palette.mid)
                        }),
                    if material { 20.0 } else { 16.0 },
                )
                .w(px(20.0))
                .h(px(20.0))
                .rounded_full()
                .bg(palette.mid)
                .when(material, |button| {
                    button.size(px(40.0)).bg(gpui::transparent_black())
                })
                .loading(output.refreshing.is_some())
                .disabled(ports_locked)
                .tooltip(tr().msg_output_serial_refresh_ports())
                .on_click(cx.listener(move |this, _, _, cx| {
                    if this.serial_instance(index, token).is_some() {
                        this.refresh_ports(index, cx);
                    }
                })),
            )
            .child(self.serial_line_settings(index, output, locked, window, cx))
    }

    fn serial_range_grid(
        &self,
        index: usize,
        output: &SerialOutput,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> [gpui::Div; 2] {
        let token = output.port.entity_id();
        let axes = output
            .state
            .with_settings(|settings| settings.fixed.axes.clone());
        range::axis_grid(
            &OutputKind::Serial.display_name(),
            self.axis_columns(window),
            &output.ranges,
            |axis| axes.get(&axis).copied().unwrap_or_default().enabled,
            false,
            move |player, axis, cx| {
                player.update_serial_settings(index, token, cx, |settings| {
                    let range = settings.fixed.axes.entry(axis).or_default();
                    range.enabled = !range.enabled;
                });
            },
            window,
            cx,
        )
    }
}

/// One discovered port: its name, manufacturer and device ID.
fn serial_port_item(
    ports: &Arc<[serial_discovery::Port]>,
    entry: usize,
    view: &WeakEntity<Player>,
    (index, token): (usize, EntityId),
) -> PopupMenuItem {
    let port = &ports[entry];
    let path = port.path.clone();
    let view = view.clone();
    let details = ports.clone();
    let label = format!("{}, {}", port.name, port.device_id);
    PopupMenuItem::element(move |_, _| {
        let port = &details[entry];
        div()
            .flex()
            .flex_col()
            .min_w_0()
            .py(px(3.0))
            .child(
                div()
                    .font_weight(FontWeight::BOLD)
                    .truncate()
                    .child(port.name.clone()),
            )
            .when_some(port.manufacturer.as_ref(), |row, manufacturer| {
                row.child(
                    div()
                        .text_size(px(10.0))
                        .font_features(all_small_caps())
                        .truncate()
                        .child(manufacturer.clone()),
                )
            })
            .child(
                div()
                    .text_size(px(10.0))
                    .font_features(all_small_caps())
                    .truncate()
                    .child(port.device_id.clone()),
            )
    })
    .element_accessibility_label(label)
    .on_click(move |_, window, cx| {
        let _ = view.update(cx, |this, cx| {
            let Some(output) = this
                .serial_instance(index, token)
                .filter(|output| output.can_change_port())
            else {
                return;
            };
            output.port.update(cx, |input, cx| {
                input.set_value(path.to_string_lossy().as_ref(), window, cx)
            });
        });
    })
}
