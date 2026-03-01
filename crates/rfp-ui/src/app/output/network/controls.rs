//! The network output panel: toolbar, timing settings and connection fields.

use std::sync::Arc;

use gpui::{Context, IntoElement, Window, div, prelude::*, px, rgb};
use gpui_component::{
    Disableable, Icon, Sizable,
    button::{Button, ButtonVariants},
    checkbox::Checkbox,
    input::Input,
    menu::DropdownMenu,
    popover::Popover,
};

use super::{EndpointInputs, Scheme, Transport};
use crate::{
    app::{
        Connection, Player,
        output::{additional_elapsed_input, toolbar},
        settings::{OutputId, TCodeUpdateMode},
        theme::colors,
        widgets::{choice::choice_items, motion::Disclosure, range, timing, toolbar_button},
    },
    i18n::tr,
};

impl Player {
    pub(in crate::app::output) fn network_controls(
        &self,
        id: OutputId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let output = self.network_output(id);
        let transport = output.transport;
        let instance = output.interval.entity_id();
        let name = id.kind.display_name();
        let connection = output.live.connection;
        let connected = connection == Connection::Connected;
        let expanded = self.output_expanded;
        let (panel_id, disclosure_id) = transport.element_names();
        let disclosure = Disclosure::new((disclosure_id, id.index), expanded, window, cx);
        let automatic = output.state.with_settings(|settings| settings.auto_connect);
        div()
            .id((panel_id, id.index))
            .child(toolbar::output_toolbar(
                [
                    toolbar::connect_button(("network-connect", transport as usize), connected)
                        .loading(connection.busy())
                        .accessibility_label(if connected {
                            tr().msg_output_disconnect_accessible(name.clone())
                        } else {
                            tr().msg_output_connect_accessible(name.clone())
                        })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if this.network_instance(id, instance).is_some() {
                                this.toggle_network(id, cx);
                            }
                        }))
                        .into_any_element(),
                    toolbar::auto_connect_button(
                        ("network-auto-connect", transport as usize),
                        automatic,
                        20.0,
                        toolbar::AutoConnectMark::Toggled,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(output) = this.network_instance(id, instance) {
                            output.state.set_auto_connect(None);
                            cx.notify();
                        }
                    }))
                    .into_any_element(),
                ],
                self.network_timing_settings(id, cx),
                toolbar_button(
                    ("network-expand", transport as usize),
                    disclosure.icon(),
                    19.0,
                )
                .tooltip(if expanded {
                    tr().msg_common_close()
                } else {
                    tr().msg_common_open()
                })
                .accessibility_label(tr().msg_output_settings_accessible(name))
                .on_click(cx.listener(Self::toggle_output_expansion)),
                cx,
            ))
            .children(disclosure.body(|| self.network_settings_body(id, window, cx)))
    }

    fn network_timing_settings(&self, id: OutputId, cx: &Context<Self>) -> impl IntoElement {
        let output = self.network_output(id);
        let transport = output.transport;
        let instance = output.interval.entity_id();
        let view = cx.entity().downgrade();
        let icon = match transport {
            Transport::Udp => "rfp/cog.svg",
            Transport::Tcp | Transport::WebSocket | Transport::Pipe => "rfp/timer-cog-outline.svg",
        };
        Popover::new(("network-update-settings", instance))
            .trigger(toolbar::update_settings_button(
                ("network-update-trigger", transport as usize),
                icon,
                20.0,
            ))
            .content(move |_, _, cx| {
                let panel = toolbar::update_settings_panel(3.0).text_size(px(12.0));
                let Some(view) = view.upgrade() else {
                    return panel;
                };
                let Some(output) = view.read(cx).network_instance(id, instance) else {
                    return panel;
                };
                let name = id.kind.display_name();
                let mode = output.state.with_settings(|settings| settings.update_mode);
                let mode_owner = view.downgrade();
                let mode_selector = div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(tr().msg_output_update_type())
                    .child(timing::update_mode(
                        Button::new(("network-update-mode", transport as usize)).h(px(18.0)),
                        mode,
                        output.live.connection != Connection::Disconnected,
                        move |choice, cx| {
                            let _ = mode_owner.update(cx, |player, cx| {
                                if let Some(output) = player.network_instance(id, instance)
                                    && output.live.connection == Connection::Disconnected
                                {
                                    let mut settings = output.state.settings();
                                    settings.update_mode = choice;
                                    output.state.set_settings(settings);
                                    cx.notify();
                                }
                            });
                        },
                    ));
                let (cubic_moves, stop_on_pause) = output
                    .state
                    .with_settings(|settings| (settings.cubic_moves, settings.stop_on_pause));
                let disconnected = output.live.connection == Connection::Disconnected;
                let stop_owner = view.downgrade();
                let stop = Checkbox::new(("network-stop-on-pause", transport as usize))
                    .label(tr().msg_output_stop_on_pause())
                    .checked(stop_on_pause)
                    .tooltip(tr().msg_output_stop_on_pause_tooltip())
                    .on_click(move |checked, _, cx| {
                        let _ = stop_owner.update(cx, |player, cx| {
                            if let Some(output) = player.network_instance(id, instance) {
                                let mut settings = output.state.settings();
                                settings.stop_on_pause = *checked;
                                output.state.set_settings(settings);
                                cx.notify();
                            }
                        });
                    });
                if mode == TCodeUpdateMode::Polled {
                    let error = toolbar::worker_polled_error(&output.live.status);
                    let cubic_owner = view.downgrade();
                    let replies = transport != Transport::Pipe;
                    return panel
                        .child(mode_selector)
                        .child(timing::polled_duration(&output.polled_duration))
                        .child(tr().msg_output_polled_error(
                            tr().msg_unit_milliseconds(tr().number(error, 2)),
                        ))
                        .child(
                            Checkbox::new(("network-cubic-moves", transport as usize))
                                .label(tr().msg_output_network_smooth_moves())
                                .checked(cubic_moves && replies)
                                .disabled(!replies || !disconnected)
                                .tooltip(if replies {
                                    tr().msg_output_network_smooth_moves_tooltip()
                                } else {
                                    tr().msg_output_network_smooth_moves_pipe()
                                })
                                .on_click(move |checked, _, cx| {
                                    let _ = cubic_owner.update(cx, |player, cx| {
                                        if let Some(output) = player.network_instance(id, instance)
                                            && output.live.connection == Connection::Disconnected
                                        {
                                            let mut settings = output.state.settings();
                                            settings.cubic_moves = *checked;
                                            output.state.set_settings(settings);
                                            cx.notify();
                                        }
                                    });
                                }),
                        )
                        .child(stop);
                }
                let (average, jitter) = toolbar::worker_rate(&output.live.status);
                let panel = panel
                    .child(mode_selector)
                    .child(toolbar::update_settings_rule(rgb(colors::RULE)));
                output.state.with_settings(|settings| {
                    let config = &settings.fixed;
                    panel
                        .children(timing::update_rate(
                            &output.interval,
                            tr().msg_output_update_rate_accessible(name),
                            rgb(colors::BLUE_GREY_400).into(),
                            config.interval_ms,
                            (average, jitter),
                        ))
                        .children(timing::fixed_options(
                            cx,
                            timing::FixedOptions::Network {
                                show_precise_sleep: transport != Transport::WebSocket,
                            },
                            config,
                            move |set, enabled, cx| {
                                view.update(cx, |player, cx| {
                                    let Some(output) = player.network_instance(id, instance) else {
                                        return;
                                    };
                                    let mut settings = output.state.settings();
                                    set(&mut settings.fixed, enabled);
                                    output.state.set_settings(settings);
                                    cx.notify();
                                });
                            },
                        ))
                        .child(additional_elapsed_input(
                            cx,
                            &output.additional_elapsed,
                            config.offload_elapsed_time,
                        ))
                        .child(stop)
                })
            })
    }

    fn network_settings_body(
        &self,
        id: OutputId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let output = self.network_output(id);
        let transport = output.transport;
        let instance = output.interval.entity_id();
        let name = id.kind.display_name();
        let locked = output.live.connection != Connection::Disconnected;
        let columns = self.axis_columns(window);
        let wrap_websocket = columns == 1 && transport == Transport::WebSocket;
        let endpoint = div()
            .flex()
            .when(wrap_websocket, |row| row.flex_wrap())
            .items_center()
            .gap(px(5.0))
            .mb(px(15.0))
            .child(
                div()
                    .mr(px(5.0))
                    .when(wrap_websocket, |label| label.w_full())
                    .child(if transport == Transport::Pipe {
                        tr().msg_output_network_pipe_name_label()
                    } else {
                        tr().msg_output_network_endpoint_label()
                    }),
            );
        let endpoint = match &output.endpoint {
            EndpointInputs::Socket { host, port } => endpoint
                .child(
                    div().w(px(145.0)).child(
                        Input::new(host)
                            .small()
                            .disabled(locked)
                            .aria_label(tr().msg_output_network_host_accessible(name.clone())),
                    ),
                )
                .child(":")
                .child(
                    div().w(px(55.0)).child(
                        Input::new(port)
                            .small()
                            .disabled(locked)
                            .aria_label(tr().msg_output_network_port_accessible(name.clone())),
                    ),
                ),
            EndpointInputs::WebSocket(fields) => {
                let selected = fields.scheme;
                let view = cx.entity().downgrade();
                endpoint
                    .child(
                        Button::new("websocket-scheme")
                            .ghost()
                            .small()
                            .label(selected.label())
                            .icon(Icon::default().path("rfp/chevron-down.svg"))
                            .disabled(locked)
                            .accessibility_label(tr().msg_output_network_websocket_scheme())
                            .dropdown_menu(move |menu, _, _| {
                                let view = view.clone();
                                choice_items(
                                    menu,
                                    [Scheme::Ws, Scheme::Wss]
                                        .map(|scheme| (scheme, scheme.label())),
                                    |&scheme| selected == scheme,
                                    move |scheme, _, cx| {
                                        let _ = view.update(cx, |player, cx| {
                                            let Some(output) = player
                                                .networks
                                                .get_mut(&id)
                                                .filter(|output| output.is_instance(instance))
                                            else {
                                                return;
                                            };
                                            if output.live.connection == Connection::Disconnected
                                                && let EndpointInputs::WebSocket(fields) =
                                                    &mut output.endpoint
                                            {
                                                fields.scheme = scheme;
                                                cx.notify();
                                            }
                                        });
                                    },
                                )
                            }),
                    )
                    .child("://")
                    .child(
                        div().w(px(122.0)).child(
                            Input::new(&fields.host)
                                .small()
                                .disabled(locked)
                                .aria_label(tr().msg_output_network_websocket_host()),
                        ),
                    )
                    .child(":")
                    .child(
                        div().w(px(54.0)).child(
                            Input::new(&fields.port)
                                .small()
                                .disabled(locked)
                                .aria_label(tr().msg_output_network_websocket_port()),
                        ),
                    )
                    .child(
                        div()
                            .map(|field| {
                                if wrap_websocket {
                                    field.w_full()
                                } else {
                                    field.min_w(px(64.0)).max_w(px(170.0)).flex_1()
                                }
                            })
                            .child(
                                Input::new(&fields.path)
                                    .small()
                                    .disabled(locked)
                                    .aria_label(tr().msg_output_network_websocket_path()),
                            ),
                    )
            }
            EndpointInputs::Pipe(input) => endpoint.child(
                div().w(px(150.0)).child(
                    Input::new(input)
                        .small()
                        .disabled(locked)
                        .aria_label(tr().msg_output_network_pipe_name()),
                ),
            ),
        };
        let device = output.state.device.borrow().clone();
        let connected = output.live.connection == Connection::Connected;
        div()
            .p(px(20.0))
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(endpoint)
            .when(transport != Transport::Pipe, |panel| {
                panel.child(self.tcode_device_row(
                    ("network-device", transport as usize),
                    &device,
                    connected,
                    Arc::new(move |player: &Player| {
                        player
                            .network_instance(id, instance)
                            .map(|output| (&output.state, &output.ranges))
                    }),
                    cx,
                ))
            })
            .when(!crate::app::ui::Interface::modern(cx), |panel| {
                let axes = output
                    .state
                    .with_settings(|settings| settings.fixed.axes.clone());
                panel.children(range::axis_grid(
                    &name,
                    columns,
                    &output.ranges,
                    |axis| axes.get(&axis).copied().unwrap_or_default().enabled,
                    false,
                    move |this, axis, cx| {
                        let Some(output) = this.network_instance(id, instance) else {
                            return;
                        };
                        output.state.toggle_axis(axis);
                        cx.notify();
                    },
                    window,
                    cx,
                ))
            })
    }
}
