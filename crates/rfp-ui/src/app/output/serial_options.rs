use crate::app::{theme::colors, widgets::choice::choice_items};
use gpui::{
    Context, Entity, EntityId, IntoElement, TextAlign, WeakEntity, Window, div, prelude::*, px,
};
use gpui_component::{
    Disableable, Icon, Sizable,
    button::{Button, ButtonVariants},
    checkbox::Checkbox,
    input::{Input, InputEvent, InputState},
    menu::DropdownMenu,
    popover::Popover,
};

use super::{Connection, Palette, Player, SerialOutput, toolbar_button};
use crate::{
    app::{
        settings::{SerialHandshake, SerialLine, SerialParity, SerialStopBits},
        theme::foreground,
        widgets::toggle_switch,
    },
    i18n::tr,
};

type SerialInstance = (usize, EntityId);

const BAUD_RATES: [u32; 23] = [
    50, 75, 110, 134, 150, 200, 300, 600, 1200, 1800, 2400, 4800, 9600, 19_200, 28_800, 38_400,
    57_600, 76_800, 115_200, 230_400, 460_800, 576_000, 921_600,
];

#[derive(Clone, Debug)]
pub(super) struct SerialLineInputs {
    data_bits: Entity<InputState>,
    read_timeout: Entity<InputState>,
    write_timeout: Entity<InputState>,
}

impl SerialLineInputs {
    pub(super) fn new(
        line: SerialLine,
        instance: SerialInstance,
        window: &mut Window,
        cx: &mut Context<Player>,
        subscriptions: &mut Vec<gpui::Subscription>,
    ) -> Self {
        Self {
            data_bits: number_input(line, instance, window, cx, subscriptions, |line| {
                &mut line.data_bits
            }),
            read_timeout: number_input(line, instance, window, cx, subscriptions, |line| {
                &mut line.read_timeout_ms
            }),
            write_timeout: number_input(line, instance, window, cx, subscriptions, |line| {
                &mut line.write_timeout_ms
            }),
        }
    }
}

fn number_input<T: ToString + std::str::FromStr + 'static>(
    mut line: SerialLine,
    instance: SerialInstance,
    window: &mut Window,
    cx: &mut Context<Player>,
    subscriptions: &mut Vec<gpui::Subscription>,
    field: fn(&mut SerialLine) -> &mut T,
) -> Entity<InputState> {
    let input =
        cx.new(|cx| InputState::new(window, cx).default_value(field(&mut line).to_string()));
    subscriptions.push(
        cx.subscribe_in(&input, window, move |player, input, event, window, cx| {
            if !matches!(event, InputEvent::Blur | InputEvent::PressEnter { .. }) {
                return;
            }
            if let Ok(value) = input.read(cx).value().trim().parse() {
                player.change_serial_line(instance, |line| *field(line) = value, cx);
            }
            if let Some(output) = player.serial_instance(instance.0, instance.1) {
                let accepted = field(&mut output.state.settings().line).to_string();
                if input.read(cx).value().as_str() != accepted {
                    input.update(cx, |input, cx| input.set_value(accepted, window, cx));
                }
            }
        }),
    );
    input
}

/// How the panel draws its rows: the original form, or Material list rows
/// with outlined fields in the mixer interface.
#[derive(Clone, Copy)]
struct Skin {
    material: bool,
    outline: gpui::Hsla,
}

impl Skin {
    fn get(cx: &gpui::App) -> Self {
        Self {
            material: crate::app::ui::Interface::modern(cx),
            outline: crate::app::ui::style::Style::get(cx).scheme.outline.hsla(),
        }
    }
}

/// A label and its control. `boxed` outlines a field in the Material form.
fn option_row(
    skin: Skin,
    label: String,
    boxed: bool,
    control: impl IntoElement,
) -> impl IntoElement {
    if skin.material {
        return div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(16.0))
            .h(px(48.0))
            .px(px(16.0))
            .child(label.trim_end_matches([':', '：']).to_owned())
            .child(if boxed {
                div()
                    .flex()
                    .items_center()
                    .h(px(36.0))
                    .min_w(px(112.0))
                    .px(px(10.0))
                    .rounded(px(4.0))
                    .border_1()
                    .border_color(skin.outline)
                    .child(control)
            } else {
                div().child(control)
            });
    }
    div()
        .flex()
        .items_center()
        .gap(px(10.0))
        .h(px(26.0))
        .child(label)
        .child(control)
}

#[derive(Clone)]
struct LineEditor {
    owner: WeakEntity<Player>,
    instance: SerialInstance,
    locked: bool,
    underline: gpui::Rgba,
}

impl LineEditor {
    fn choice<T: Copy + 'static, Choices: IntoIterator<Item = T>>(
        &self,
        id: &'static str,
        current: T,
        choices: Choices,
        label: fn(T) -> String,
        set: fn(&mut SerialLine, T),
    ) -> impl IntoElement + use<T, Choices> {
        let choices: Vec<_> = choices.into_iter().collect();
        let editor = self.clone();
        Button::new(id)
            .ghost()
            .small()
            .h(px(25.0))
            .px_0()
            .rounded_none()
            .border_b_1()
            .border_color(self.underline)
            .disabled(self.locked)
            .accessibility_label(label(current))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(label(current))
                    .child(choice_arrow()),
            )
            .dropdown_menu(move |menu, _, _| {
                let editor = editor.clone();
                choice_items(
                    menu,
                    choices.iter().map(|&choice| (choice, label(choice))),
                    |_| false,
                    move |choice, _, cx| {
                        let _ = editor.owner.update(cx, |player, cx| {
                            player.change_serial_line(
                                editor.instance,
                                |line| set(line, choice),
                                cx,
                            );
                        });
                    },
                )
            })
    }

    fn pin(
        &self,
        cx: &gpui::App,
        (id, label): (&'static str, String),
        checked: bool,
        disabled: bool,
        set: fn(&mut SerialLine, bool),
    ) -> impl IntoElement + use<> {
        let editor = self.clone();
        toggle_switch(cx, id, label, checked)
            .disabled(self.locked || disabled)
            .on_change(move |enabled, _, _, cx| {
                let _ = editor.owner.update(cx, |player, cx| {
                    player.change_serial_line(editor.instance, |line| set(line, enabled), cx);
                });
            })
    }
}

fn choice_arrow() -> impl IntoElement {
    div()
        .text_size(px(11.0))
        .text_color(gpui::rgb(colors::GREY_600))
        .child("▾")
}

impl Player {
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    pub(in crate::app) fn close_serial_popup(&mut self, cx: &mut gpui::App) -> bool {
        self.serial_popup.take().is_some_and(|(popup, _)| {
            popup
                .update(cx, |_, window, cx| {
                    window.blur(cx);
                    window.remove_window();
                })
                .is_ok()
        })
    }

    fn change_serial_line(
        &self,
        (index, token): SerialInstance,
        update: impl FnOnce(&mut SerialLine),
        cx: &mut Context<Self>,
    ) {
        if let Some(output) = self.serial_instance(index, token)
            && output.live.connection == Connection::Disconnected
        {
            let mut settings = output.state.settings();
            let previous = settings.line;
            update(&mut settings.line);
            if settings.line != previous && settings.line.validate().is_ok() {
                output.state.set_settings(settings);
                cx.notify();
            }
        }
    }

    pub(super) fn serial_line_settings(
        &self,
        index: usize,
        output: &SerialOutput,
        locked: bool,
        _window: &Window,
        cx: &Context<Self>,
    ) -> gpui::AnyElement {
        let instance = (index, output.port.entity_id());
        let owner = cx.entity().downgrade();
        let palette = Palette::get(cx);
        // A standard icon button in the mixer interface.
        let material = crate::app::ui::Interface::modern(cx);
        let scheme = crate::app::ui::style::Style::get(cx).scheme;
        let trigger = toolbar_button(
            "serial-line-settings-trigger",
            Icon::default().path("rfp/cog.svg").text_color(if material {
                scheme.on_surface_variant.hsla()
            } else {
                foreground(palette.mid)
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
        .disabled(locked)
        .accessibility_label(tr().msg_output_serial_line_settings())
        .tooltip(if material {
            tr().msg_output_serial_line_settings()
        } else {
            tr().msg_output_serial_advanced_settings()
        });
        #[cfg(target_os = "linux")]
        if crate::app::x11::window_id(_window).is_some() {
            return native::trigger(trigger, owner, instance);
        }
        let baud = output.baud.clone();
        let line = output.line.clone();
        Popover::new(("serial-line-settings", index))
            .anchor(gpui::Anchor::BottomRight)
            .appearance(false)
            .trigger(trigger)
            .content(move |_, _, cx| serial_line_panel(&owner, instance, &baud, &line, cx))
            .into_any_element()
    }
}

fn panel_width(material: bool) -> gpui::Pixels {
    px(if material { 320.0 } else { 175.0 })
}

fn serial_line_panel(
    owner: &WeakEntity<Player>,
    instance: SerialInstance,
    baud: &Entity<InputState>,
    inputs: &SerialLineInputs,
    cx: &gpui::App,
) -> gpui::Div {
    let palette = Palette::get(cx);
    let skin = Skin::get(cx);
    let panel = div()
        .w(panel_width(skin.material))
        .pt(px(8.0))
        .pb(px(8.0))
        .px(px(3.0))
        .bg(palette.panel())
        .shadow_md()
        .flex()
        .flex_col()
        .text_size(px(if skin.material { 14.0 } else { 13.0 }))
        .when(skin.material, |panel| panel.h_full());
    let Some(view) = owner.upgrade() else {
        return panel;
    };
    let Some(output) = view.read(cx).serial_instance(instance.0, instance.1) else {
        return panel;
    };
    let locked = output.live.connection != Connection::Disconnected;
    let (line, preserve_pins) = output
        .state
        .with_settings(|settings| (settings.line, settings.preserve_pins));
    let underline = if skin.material {
        gpui::rgba(0)
    } else {
        palette.tone(0x868686, 0x9d9d9d)
    };
    let editor = LineEditor {
        owner: owner.clone(),
        instance,
        locked,
        underline,
    };
    let text = tr();
    panel
        .child(option_row(
            skin,
            text.msg_output_serial_baud_rate_label(),
            true,
            baud_field(owner, instance, baud, locked, underline),
        ))
        .child(option_row(
            skin,
            text.msg_output_serial_parity_label(),
            true,
            editor.choice(
                "serial-parity",
                line.parity,
                SerialParity::ALL
                    .into_iter()
                    .filter(|choice| choice.supported()),
                SerialParity::display_name,
                |line, choice| line.parity = choice,
            ),
        ))
        .child(option_row(
            skin,
            text.msg_output_serial_stop_bits_label(),
            true,
            editor.choice(
                "serial-stop-bits",
                line.stop_bits,
                SerialStopBits::ALL
                    .into_iter()
                    .filter(|choice| choice.supported(line.data_bits)),
                SerialStopBits::display_name,
                |line, choice| line.stop_bits = choice,
            ),
        ))
        .child(option_row(
            skin,
            text.msg_output_serial_data_bits_label(),
            true,
            div()
                .w(px(62.0))
                .border_b_1()
                .border_color(underline)
                .child(
                    Input::new(&inputs.data_bits)
                        .small()
                        .appearance(false)
                        .text_align(TextAlign::Right)
                        .aria_label(text.msg_output_serial_data_bits())
                        .disabled(locked),
                ),
        ))
        .child(option_row(
            skin,
            text.msg_output_serial_handshake_label(),
            true,
            editor.choice(
                "serial-handshake",
                line.handshake,
                SerialHandshake::ALL
                    .into_iter()
                    .filter(|choice| choice.supported()),
                SerialHandshake::display_name,
                |line, choice| line.handshake = choice,
            ),
        ))
        .child(option_row(
            skin,
            text.msg_output_serial_enable_dtr_label(),
            false,
            editor.pin(
                cx,
                ("Enable DTR", text.msg_output_serial_enable_dtr()),
                line.enable_dtr,
                preserve_pins,
                |line, checked| line.enable_dtr = checked,
            ),
        ))
        .child(option_row(
            skin,
            text.msg_output_serial_enable_rts_label(),
            false,
            editor.pin(
                cx,
                ("Enable RTS", text.msg_output_serial_enable_rts()),
                line.enable_rts,
                preserve_pins || line.handshake.automatic_rts(),
                |line, checked| line.enable_rts = checked,
            ),
        ))
        .child(option_row(
            skin,
            text.msg_output_serial_read_timeout_label(),
            true,
            timeout_field(
                &inputs.read_timeout,
                text.msg_output_serial_read_timeout(),
                locked,
                underline,
            ),
        ))
        .child(option_row(
            skin,
            text.msg_output_serial_write_timeout_label(),
            true,
            timeout_field(
                &inputs.write_timeout,
                text.msg_output_serial_write_timeout(),
                locked,
                underline,
            ),
        ))
        .child(preserve_pins_checkbox(
            skin,
            owner.clone(),
            instance,
            preserve_pins,
            locked,
        ))
}

/// The baud rate field with its standard-rate menu.
fn baud_field(
    owner: &WeakEntity<Player>,
    instance: SerialInstance,
    baud: &Entity<InputState>,
    locked: bool,
    underline: gpui::Rgba,
) -> impl IntoElement {
    let baud_owner = owner.clone();
    let baud_field = baud.clone();
    div()
        .flex()
        .items_center()
        .border_b_1()
        .border_color(underline)
        .child(
            div().w(px(44.0)).child(
                Input::new(baud)
                    .small()
                    .appearance(false)
                    .px_0()
                    .text_align(TextAlign::Right)
                    .aria_label(tr().msg_output_serial_baud_rate())
                    .disabled(locked),
            ),
        )
        .child(
            Button::new("serial-baud-choices")
                .ghost()
                .child(choice_arrow())
                .w(px(14.0))
                .h(px(23.0))
                .p_0()
                .disabled(locked)
                .accessibility_label(tr().msg_output_serial_standard_baud_rates())
                .dropdown_menu(move |menu, _, _| {
                    let owner = baud_owner.clone();
                    let baud_field = baud_field.clone();
                    choice_items(
                        menu,
                        BAUD_RATES.map(|baud| (baud, baud.to_string())),
                        |_| false,
                        move |baud, window, cx| {
                            let _ = owner.update(cx, |player, cx| {
                                let Some(output) =
                                    player.serial_instance(instance.0, instance.1).filter(
                                        |output| output.live.connection == Connection::Disconnected,
                                    )
                                else {
                                    return;
                                };
                                let value = baud.to_string();
                                output.baud.update(cx, |input, cx| {
                                    input.set_value(value.clone(), window, cx)
                                });
                                if baud_field.entity_id() != output.baud.entity_id() {
                                    baud_field
                                        .update(cx, |input, cx| input.set_value(value, window, cx));
                                }
                                player.update_serial_settings(
                                    instance.0,
                                    instance.1,
                                    cx,
                                    |settings| {
                                        settings.baud_rate = baud;
                                    },
                                );
                            });
                        },
                    )
                }),
        )
}

fn timeout_field(
    input: &Entity<InputState>,
    label: String,
    locked: bool,
    underline: gpui::Rgba,
) -> impl IntoElement {
    div()
        .w(px(62.0))
        .border_b_1()
        .border_color(underline)
        .child(
            Input::new(input)
                .small()
                .appearance(false)
                .text_align(TextAlign::Right)
                .suffix("ms")
                .aria_label(label)
                .disabled(locked),
        )
}

fn preserve_pins_checkbox(
    skin: Skin,
    pin_owner: WeakEntity<Player>,
    instance: SerialInstance,
    preserve_pins: bool,
    locked: bool,
) -> impl IntoElement {
    Checkbox::new("serial-preserve-pins")
        .label(tr().msg_output_serial_preserve_pins())
        .when(skin.material, |checkbox| checkbox.mx(px(16.0)).my(px(8.0)))
        .checked(preserve_pins)
        .disabled(locked)
        .on_click(move |checked, _, cx| {
            let _ = pin_owner.update(cx, |player, cx| {
                if player
                    .serial_instance(instance.0, instance.1)
                    .is_some_and(|output| output.live.connection == Connection::Disconnected)
                {
                    player.update_serial_settings(instance.0, instance.1, cx, |settings| {
                        settings.preserve_pins = *checked;
                    });
                }
            });
        })
}

#[cfg(target_os = "linux")]
mod native {
    use std::{cell::Cell, rc::Rc};

    use gpui::{
        AnyElement, AnyWindowHandle, App, Bounds, Context, Entity, FocusHandle, Pixels, Render,
        Subscription, Window, WindowBounds, WindowKind, WindowOptions, canvas, point, size,
    };
    use gpui_component::Root;

    use super::*;
    use crate::app::x11;

    const HEIGHT: Pixels = px(276.0);

    fn height(material: bool) -> Pixels {
        // Nine 48 px rows, the pin checkbox and padding.
        if material {
            px(9.0 * 48.0 + 56.0)
        } else {
            HEIGHT
        }
    }

    pub(super) fn trigger(
        trigger: Button,
        owner: WeakEntity<Player>,
        instance: SerialInstance,
    ) -> AnyElement {
        let position = Rc::new(Cell::new(None));
        let measured = position.clone();
        div()
            .relative()
            .child(
                canvas(
                    move |bounds, _, _| measured.set(Some(bounds)),
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            )
            .child(trigger.on_click(move |_, window, cx| {
                let (Some(anchor), Some(player)) = (position.get(), owner.upgrade()) else {
                    return;
                };
                if player.update(cx, |player, cx| player.close_serial_popup(cx)) {
                    return;
                }
                match open(player.clone(), instance, anchor, window, cx) {
                    Ok(Some(popup)) => player.update(cx, |player, _| {
                        player.serial_popup = Some((popup, anchor));
                    }),
                    Ok(None) => {}
                    Err(error) => player.update(cx, |player, cx| {
                        player.errors.report(error.into());
                        cx.notify();
                    }),
                }
            }))
            .into_any_element()
    }

    fn open(
        owner: Entity<Player>,
        instance: SerialInstance,
        anchor: Bounds<Pixels>,
        parent: &Window,
        cx: &mut App,
    ) -> Result<Option<AnyWindowHandle>, String> {
        let Some(output) = owner.read(cx).serial_instance(instance.0, instance.1) else {
            return Ok(None);
        };
        let settings = output.state.settings();
        let material = crate::app::ui::Interface::modern(cx);
        let (width, height) = (panel_width(material), height(material));
        let parent_bounds = parent.window_bounds().get_bounds();
        let parent_handle = parent.window_handle();
        let mut origin =
            parent_bounds.origin + point(anchor.right() - width, anchor.top() - height - px(4.0));
        // Open below the gear when there is no room above it.
        if let Some(display) = &parent.display(cx)
            && origin.y < display.bounds().top()
        {
            origin.y = parent_bounds.origin.y + anchor.bottom() + px(4.0);
        }
        let window_size = size(width, height);
        let display = parent.display(cx);
        if let Some(display) = &display {
            let screen = display.bounds();
            origin.x = origin
                .x
                .max(screen.left())
                .min((screen.right() - width).max(screen.left()));
            origin.y = origin
                .y
                .max(screen.top())
                .min((screen.bottom() - height).max(screen.top()));
        }
        let popup = cx
            .open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(Bounds::new(origin, window_size))),
                    kind: WindowKind::PopUp,
                    titlebar: None,
                    is_movable: false,
                    is_resizable: false,
                    is_minimizable: false,
                    display_id: display.map(|display| display.id()),
                    ..WindowOptions::default()
                },
                move |window, cx| {
                    let fields = cx.new(|cx| {
                        Panel::new(owner, parent_handle, anchor, instance, settings, window, cx)
                    });
                    window.on_next_frame(|window, _| {
                        if let Some(id) = x11::window_id(window)
                            && let Err(error) = x11::focus_popup(id)
                        {
                            eprintln!("Cannot focus Serial settings popup: {error}");
                        }
                    });
                    cx.new(|cx| Root::new(fields, window, cx))
                },
            )
            .map_err(|error| error.to_string())?;
        Ok(Some(popup.into()))
    }

    struct Panel {
        owner: WeakEntity<Player>,
        parent: AnyWindowHandle,
        anchor: Bounds<Pixels>,
        instance: SerialInstance,
        baud: Entity<InputState>,
        inputs: SerialLineInputs,
        focus: FocusHandle,
        was_active: bool,
        _subscriptions: Vec<Subscription>,
    }

    impl Panel {
        fn new(
            owner: Entity<Player>,
            parent: AnyWindowHandle,
            anchor: Bounds<Pixels>,
            instance: SerialInstance,
            settings: crate::app::settings::SerialSettings,
            window: &mut Window,
            cx: &mut Context<Self>,
        ) -> Self {
            let (inputs, mut subscriptions) = owner.update(cx, |_, cx| {
                let mut subscriptions = Vec::new();
                let inputs =
                    SerialLineInputs::new(settings.line, instance, window, cx, &mut subscriptions);
                (inputs, subscriptions)
            });
            let baud = cx.new(|cx| {
                InputState::new(window, cx).default_value(settings.baud_rate.to_string())
            });
            subscriptions.push(cx.subscribe_in(
                &baud,
                window,
                |panel, input, event, window, cx| {
                    if matches!(event, InputEvent::Blur | InputEvent::PressEnter { .. }) {
                        panel.commit_baud(input, window, cx);
                    }
                },
            ));
            subscriptions.push(cx.observe_window_activation(window, |panel, window, cx| {
                if window.is_window_active() {
                    panel.was_active = true;
                } else if panel.was_active && !panel.releasing_back_to_trigger(cx) {
                    window.blur(cx);
                    window.remove_window();
                }
            }));
            let focus = cx.focus_handle();
            focus.focus(window, cx);
            Self {
                owner: owner.downgrade(),
                parent,
                anchor,
                instance,
                baud,
                inputs,
                focus,
                was_active: false,
                _subscriptions: subscriptions,
            }
        }

        fn releasing_back_to_trigger(&self, cx: &mut App) -> bool {
            // X11 transfers focus before dispatching the click on the gear.
            // Keep the existing popup alive for that click to toggle closed.
            self.parent
                .update(cx, |_, parent, _| {
                    x11::window_id(parent)
                        .and_then(|id| x11::focused_pointer(id).ok().flatten())
                        .is_some_and(|(x, y)| {
                            let scale = parent.scale_factor();
                            self.anchor.contains(&point(
                                px(f32::from(x) / scale),
                                px(f32::from(y) / scale),
                            ))
                        })
                })
                .unwrap_or(false)
        }

        fn commit_baud(
            &self,
            input: &Entity<InputState>,
            window: &mut Window,
            cx: &mut Context<Self>,
        ) {
            let entered = input.read(cx).value();
            let (index, token) = self.instance;
            let _ = self.owner.update(cx, |player, cx| {
                let Some(output) = player
                    .serial_instance(index, token)
                    .filter(|output| output.live.connection == Connection::Disconnected)
                else {
                    return;
                };
                let value = entered
                    .trim()
                    .parse::<u32>()
                    .ok()
                    .filter(|value| *value > 0);
                if let Some(value) = value {
                    output
                        .baud
                        .update(cx, |baud, cx| baud.set_value(value.to_string(), window, cx));
                    player.update_serial_settings(index, token, cx, |settings| {
                        settings.baud_rate = value
                    });
                } else {
                    let current = output.state.settings().baud_rate.to_string();
                    input.update(cx, |input, cx| input.set_value(current, window, cx));
                }
            });
        }
    }

    impl Render for Panel {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            serial_line_panel(&self.owner, self.instance, &self.baud, &self.inputs, cx)
                .id("serial-line-popup")
                .track_focus(&self.focus)
                .on_key_down(
                    cx.listener(|panel, event: &gpui::KeyDownEvent, window, cx| {
                        if event.keystroke.key == "escape" {
                            window.blur(cx);
                            window.remove_window();
                            let _ = panel
                                .parent
                                .update(cx, |_, window, _| window.activate_window());
                            cx.stop_propagation();
                        }
                    }),
                )
        }
    }
}
