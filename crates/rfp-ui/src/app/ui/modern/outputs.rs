//! The Outputs page of the mixer: every output as a wide device card in one
//! column. Where the Source page arranges apps as square tiles with letter
//! icons, outputs are rows with a round glyph, a switch that connects them
//! and their settings inline, and an Add row closes the list.

use std::{
    cell::RefCell,
    hash::{DefaultHasher, Hash, Hasher},
    rc::Rc,
    time::Instant,
};

use gpui::{
    AnyElement, AppContext, Bounds, Context, DragMoveEvent, ElementId, InteractiveElement,
    IntoElement, ParentElement, Pixels, Render, SharedString, StatefulInteractiveElement, Styled,
    Window, div, prelude::FluentBuilder, px,
};
use gpui_component::{
    Icon, IconName, WindowExt,
    button::{Button, ButtonCustomVariant, ButtonVariants},
    menu::{ContextMenuExt, DropdownMenu, PopupMenu, PopupMenuItem},
};

use super::{connection_color, output_label, page_header};
use crate::app::{
    Connection, ConnectionCommand, Player,
    settings::{OutputId, OutputKind},
    ui::{
        material::{self, ButtonKind, Glide, Toggle, Type, motion, shape},
        style::Style,
    },
    widgets::modal::Modal,
};
use crate::i18n::tr;

/// The round glyph that leads an output card.
const GLYPH: f32 = 40.0;
/// How far an added card rises while it fades in.
const CARD_RISE: f32 = 12.0;
/// The width of the lifted card that follows the pointer.
const PREVIEW_WIDTH: f32 = 320.0;

type MenuBuilder = Rc<dyn Fn(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu>;

/// Each card's output and where it was last laid out. Cards differ in
/// height, so a dragged one finds its place from these rather than from a
/// fixed row height.
pub(super) type Slots = Rc<RefCell<Vec<(OutputId, Bounds<Pixels>)>>>;

/// An output card being dragged to a new place.
#[derive(Debug)]
struct OutputDrag(OutputId);

/// The lifted card that follows the pointer while it is dragged: its glyph
/// and name on a raised card, without its settings.
#[derive(Clone, Debug)]
struct OutputPreview {
    kind: OutputKind,
    label: SharedString,
}

impl Render for OutputPreview {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let style = Style::get(cx);
        let scheme = style.scheme;
        div()
            .w(px(PREVIEW_WIDTH))
            .flex()
            .items_center()
            .gap(px(12.0))
            .px(px(12.0))
            .py(px(10.0))
            .rounded(shape::MEDIUM)
            .bg(style.container(3))
            .border_2()
            .border_color(scheme.primary.hsla())
            .shadow_lg()
            .cursor_grabbing()
            .child(
                div()
                    .size(px(GLYPH))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .bg(scheme.surface_container_highest.hsla())
                    .child(
                        Icon::default()
                            .path(kind_glyph(self.kind))
                            .size(px(20.0))
                            .text_color(scheme.on_surface_variant.hsla()),
                    ),
            )
            .child(
                Type::TitleSmall
                    .apply(div())
                    .min_w_0()
                    .truncate()
                    .text_color(scheme.on_surface.hsla())
                    .child(self.label.clone()),
            )
    }
}

/// The glyph of an output of `kind`.
const fn kind_glyph(kind: OutputKind) -> &'static str {
    match kind {
        OutputKind::Serial => "rfp/usb.svg",
        OutputKind::Udp => "rfp/radio-tower.svg",
        OutputKind::Tcp => "rfp/network.svg",
        OutputKind::WebSocket => "rfp/globe.svg",
        OutputKind::Pipe => "rfp/waypoints.svg",
        OutputKind::File => "rfp/file-down.svg",
        OutputKind::Buttplug => "rfp/vibrate.svg",
        OutputKind::Handy => "rfp/hand.svg",
    }
}

/// What an output of `kind` drives, shown beside its name.
fn kind_role(kind: OutputKind) -> String {
    let tr = tr();
    match kind {
        OutputKind::Serial => tr.msg_ui_output_role_serial(),
        OutputKind::Udp | OutputKind::Tcp | OutputKind::WebSocket => {
            tr.msg_ui_output_role_network()
        }
        OutputKind::Pipe => tr.msg_ui_output_role_pipe(),
        OutputKind::File => tr.msg_ui_output_role_recorder(),
        OutputKind::Buttplug => tr.msg_ui_output_role_intiface(),
        OutputKind::Handy => "Handy".to_owned(),
    }
}

/// A name for an element of the output `id`.
fn element_id(id: OutputId, name: &str) -> ElementId {
    ElementId::Name(format!("{name}-{:?}-{}", id.kind, id.index).into())
}

fn connection_status(connection: Connection) -> String {
    let tr = tr();
    match connection {
        Connection::Connected => tr.msg_common_connected(),
        Connection::Connecting => tr.msg_common_connecting(),
        Connection::Disconnecting => tr.msg_ui_tile_disconnecting(),
        Connection::Disconnected => tr.msg_ui_tile_not_connected(),
    }
}

impl Player {
    /// The output kinds the Add menus offer.
    fn output_add_menu(&self, cx: &mut Context<Self>) -> MenuBuilder {
        let owner = cx.entity().downgrade();
        Rc::new(move |mut menu, _, cx| {
            let Some(player) = owner.upgrade() else {
                return menu;
            };
            let player = player.read(cx);
            let disabled = OutputKind::MENU.map(|kind| {
                kind != OutputKind::Serial
                    && !player.output_visible(kind.into())
                    && player.output_connection(kind.into()).busy()
            });
            for (kind, disabled) in OutputKind::MENU.into_iter().zip(disabled) {
                let owner = owner.clone();
                menu = menu.item(
                    PopupMenuItem::new(format!("{} · {}", kind.display_name(), kind_role(kind)))
                        .disabled(disabled)
                        .on_click(move |_, window, cx| {
                            let _ = owner.update(cx, |this, cx| this.add_output(kind, window, cx));
                        }),
                );
            }
            menu
        })
    }

    pub(super) fn outputs_page(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let scheme = Style::get(cx).scheme;
        if !cx.has_active_drag() {
            self.modern.dragging_output = None;
        }
        let shown = self.output_order.clone();
        let now = Instant::now();
        if let Some(before) = self.modern.shown_outputs.replace(shown.clone()) {
            let added = shown.iter().filter(|id| !before.contains(id));
            self.modern
                .entering_outputs
                .extend(added.map(|&id| (id, now)));
        }
        self.modern
            .entering_outputs
            .retain(|(_, since)| now.saturating_duration_since(*since) < motion::MEDIUM4);
        // Cards move to their new places when one is added or removed.
        let layout = {
            let mut hasher = DefaultHasher::new();
            format!("{shown:?}").hash(&mut hasher);
            hasher.finish()
        };
        let tr = tr();
        let add = material::button(
            "modern-add-output",
            ButtonKind::Filled,
            tr.msg_ui_output_add(),
            Some(Icon::new(IconName::Plus)),
            cx,
        )
        .dropdown_menu_with_anchor(gpui::Anchor::TopRight, {
            let menu = self.output_add_menu(cx);
            move |popup, window, cx| menu(popup, window, cx)
        });
        let mut cards: Vec<AnyElement> = shown
            .iter()
            .map(|&id| {
                Glide::new(
                    element_id(id, "modern-output-glide"),
                    layout,
                    self.output_card(id, window, cx),
                )
                .into_any_element()
            })
            .collect();
        cards.push(
            Glide::new(
                "modern-add-output-glide",
                layout,
                self.add_output_row(shown.is_empty(), cx),
            )
            .into_any_element(),
        );
        div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(8.0))
                    .child(page_header(tr.msg_ui_page_outputs(), cx).flex_1())
                    .child(
                        material::button(
                            "modern-output-common",
                            ButtonKind::Text,
                            tr.msg_ui_output_settings(),
                            Some(Icon::new(IconName::Settings2)),
                            cx,
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            let title = crate::i18n::tr().msg_ui_output_settings();
                            this.output_scan.open(title, window, cx)
                        })),
                    )
                    .child(add),
            )
            .child(
                Type::BodyMedium
                    .apply(div())
                    .text_color(scheme.on_surface_variant.hsla())
                    .child(tr.msg_ui_output_page_help()),
            )
            .child(
                self.arrangeable_outputs(div(), shown, cx)
                    .id("modern-output-list")
                    .role(gpui::Role::List)
                    .aria_label(tr.msg_ui_page_outputs())
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .children(cards),
            )
    }

    /// Lets the cards of `list`, which shows `shown` in order, be dragged
    /// into a new order: the dragged card takes the place of the cards whose
    /// middle it passes, and the others make way for it.
    fn arrangeable_outputs(
        &self,
        list: gpui::Div,
        shown: Vec<OutputId>,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let measured = self.modern.output_slots.clone();
        let slots = measured.clone();
        // The Add row closes the list and has no slot.
        list.on_children_prepainted(move |bounds, _, _| {
            *measured.borrow_mut() = shown.iter().copied().zip(bounds).collect();
        })
        .on_drag_move::<OutputDrag>(cx.listener(
            move |this, event: &DragMoveEvent<OutputDrag>, _, cx| {
                let id = event.drag(cx).0;
                if !event.bounds.contains(&event.event.position) {
                    return;
                }
                // The places are the ones the cards were laid out in, which
                // stay put while they glide, so the count only changes once
                // the pointer passes another card's middle.
                let pointer = event.event.position.y;
                let index = slots
                    .borrow()
                    .iter()
                    .filter(|(slot, bounds)| *slot != id && bounds.center().y < pointer)
                    .count();
                this.modern.dragging_output = Some(id);
                if this.move_output(id, index) {
                    cx.notify();
                }
            },
        ))
        .on_drop(cx.listener(|this, _: &OutputDrag, _, cx| {
            this.modern.dragging_output = None;
            cx.notify();
        }))
    }

    /// Moves the output `id` to `index` in the list, and tells whether it
    /// moved.
    fn move_output(&mut self, id: OutputId, index: usize) -> bool {
        let Some(from) = self.output_order.iter().position(|&listed| listed == id) else {
            return false;
        };
        let index = index.min(self.output_order.len() - 1);
        if from == index {
            return false;
        }
        self.output_order.remove(from);
        self.output_order.insert(index, id);
        true
    }

    /// One output: its glyph, name and state, the switch that connects it,
    /// its More button and its settings below.
    fn output_card(
        &self,
        id: OutputId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let style = Style::get(cx);
        let scheme = style.scheme;
        let summary = self.output_summary(id, cx);
        let connection = summary.connection;
        let connected = connection == Connection::Connected;
        let label = output_label(id);
        let mut detail = vec![SharedString::from(kind_role(id.kind))];
        detail.extend(summary.detail.clone());
        if let Some(rate) = summary.rate {
            detail.push(tr().msg_unit_hertz(tr().integer(rate)).into());
        }
        let detail = detail.join(" · ");
        // An added card fades in and settles into the place the Add row
        // leaves.
        let entrance = self
            .modern
            .entering_outputs
            .iter()
            .find(|(entering, _)| *entering == id)
            .filter(|_| !cx.reduce_motion())
            .map(|(_, since)| {
                let progress = since.elapsed().as_secs_f32() / motion::MEDIUM4.as_secs_f32();
                motion::emphasized_decelerate()(progress.min(1.0))
            });
        if entrance.is_some() {
            window.request_animation_frame();
        }
        let ring = connection_color(connection, &style);
        let glyph = div()
            .size(px(GLYPH))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .border_2()
            .border_color(ring)
            .bg(if connected {
                scheme.primary_container.hsla()
            } else {
                scheme.surface_container_highest.hsla()
            })
            .child(
                Icon::default()
                    .path(kind_glyph(id.kind))
                    .size(px(20.0))
                    .text_color(if connected {
                        scheme.on_primary_container.hsla()
                    } else {
                        scheme.on_surface_variant.hsla()
                    }),
            );
        let owner = cx.entity().downgrade();
        let menu = self.output_menu(id, connection, cx);
        let more = menu.clone();
        let lifted = cx.has_active_drag() && self.modern.dragging_output == Some(id);
        let preview = OutputPreview {
            kind: id.kind,
            label: label.clone(),
        };
        material::card(1, cx)
            .id(element_id(id, "modern-output-card"))
            .role(gpui::Role::ListItem)
            .aria_label(tr().msg_ui_tile_aria(label.clone(), connection_status(connection)))
            .flex()
            .flex_col()
            .border_1()
            .border_color(if connected {
                scheme.primary.hsla().opacity(0.6)
            } else {
                scheme.outline_variant.hsla().opacity(0.5)
            })
            .when_some(entrance, |card, shown| {
                card.opacity(shown)
                    .relative()
                    .top(px(CARD_RISE * (1.0 - shown)))
            })
            // The dragged card leaves a faint copy where it will land.
            .when(lifted, |card| card.opacity(0.38))
            .child(
                // The header carries the card, so dragging inside its
                // settings still moves their sliders.
                div()
                    .id(element_id(id, "modern-output-header"))
                    .flex()
                    .items_center()
                    .cursor_grab()
                    .on_drag(OutputDrag(id), move |_, _, _, cx| {
                        let preview = preview.clone();
                        cx.new(|_| preview)
                    })
                    .gap(px(12.0))
                    .px(px(12.0))
                    .py(px(10.0))
                    .child(glyph)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(
                                        Type::TitleSmall
                                            .apply(div())
                                            .text_color(scheme.on_surface.hsla())
                                            .child(label.clone()),
                                    )
                                    .child(
                                        Type::LabelSmall
                                            .apply(div())
                                            .px(px(6.0))
                                            .rounded_full()
                                            .bg(ring.opacity(0.16))
                                            .text_color(if connection == Connection::Disconnected {
                                                scheme.on_surface_variant.hsla()
                                            } else {
                                                ring
                                            })
                                            .child(connection_status(connection)),
                                    ),
                            )
                            .child(
                                Type::BodySmall
                                    .apply(div())
                                    .truncate()
                                    .text_color(scheme.on_surface_variant.hsla())
                                    .child(detail),
                            ),
                    )
                    .child(
                        Toggle::new(
                            element_id(id, "modern-output-switch"),
                            tr().msg_ui_output_connect(label.clone()),
                            connected,
                        )
                        .disabled(connection.busy())
                        .on_change(move |checked, _, window, cx| {
                            let _ = owner.update(cx, |this, cx| {
                                let command = if checked {
                                    ConnectionCommand::Connect
                                } else {
                                    ConnectionCommand::Disconnect
                                };
                                this.command_output_connection(id, command, window, cx);
                            });
                        }),
                    )
                    .child(
                        material::icon_button(
                            element_id(id, "modern-output-more"),
                            IconName::Ellipsis,
                            tr().msg_ui_tile_more(label.clone()),
                            false,
                            cx,
                        )
                        .dropdown_menu_with_anchor(
                            gpui::Anchor::TopRight,
                            move |menu, window, cx| more(menu, window, cx),
                        ),
                    ),
            )
            .children(self.output_panel(id, window, cx).map(|panel| {
                div()
                    .mx(px(8.0))
                    .mb(px(8.0))
                    .rounded(shape::SMALL)
                    .overflow_hidden()
                    .child(panel)
            }))
            .context_menu(move |popup, window, cx| menu(popup, window, cx))
    }

    /// The actions of an output's context menu and More button.
    fn output_menu(
        &self,
        id: OutputId,
        connection: Connection,
        cx: &mut Context<Self>,
    ) -> MenuBuilder {
        let owner = cx.entity().downgrade();
        Rc::new(move |menu, _, _| {
            let (connect, disconnect, remove) = (owner.clone(), owner.clone(), owner.clone());
            let tr = tr();
            menu.item(
                PopupMenuItem::new(tr.msg_common_connect())
                    .disabled(connection != Connection::Disconnected)
                    .on_click(move |_, window, cx| {
                        let _ = connect.update(cx, |this, cx| {
                            this.command_output_connection(
                                id,
                                ConnectionCommand::Connect,
                                window,
                                cx,
                            );
                        });
                    }),
            )
            .item(
                PopupMenuItem::new(tr.msg_common_disconnect())
                    .disabled(connection != Connection::Connected)
                    .on_click(move |_, window, cx| {
                        let _ = disconnect.update(cx, |this, cx| {
                            this.command_output_connection(
                                id,
                                ConnectionCommand::Disconnect,
                                window,
                                cx,
                            );
                        });
                    }),
            )
            .separator()
            .item(
                PopupMenuItem::new(tr.msg_ui_tile_remove_ellipsis()).on_click(
                    move |_, window, cx| {
                        let _ = remove
                            .update(cx, |this, cx| this.confirm_remove_output(id, window, cx));
                    },
                ),
            )
        })
    }

    /// A dashed row at the end of the list that adds an output.
    fn add_output_row(&self, empty: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let scheme = Style::get(cx).scheme;
        let ink = scheme.on_surface_variant.hsla();
        let tr = tr();
        Button::new("modern-add-output-row")
            .custom(
                ButtonCustomVariant::new(cx)
                    .color(gpui::transparent_black())
                    .foreground(ink)
                    .hover(scheme.on_surface.hsla().opacity(0.06))
                    .active(scheme.on_surface.hsla().opacity(0.10)),
            )
            .w_full()
            .h(px(60.0))
            .rounded(shape::MEDIUM)
            .border_2()
            .border_dashed()
            .border_color(scheme.outline_variant.hsla())
            .accessibility_label(tr.msg_ui_output_add())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .child(
                        div()
                            .size(px(GLYPH))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .border_2()
                            .border_dashed()
                            .border_color(scheme.outline_variant.hsla())
                            .child(Icon::new(IconName::Plus).size(px(20.0)).text_color(ink)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(
                                Type::LabelLarge
                                    .apply(div())
                                    .text_color(scheme.on_surface.hsla())
                                    .child(tr.msg_ui_output_add()),
                            )
                            .child(Type::BodySmall.apply(div()).child(if empty {
                                tr.msg_ui_output_add_first()
                            } else {
                                tr.msg_ui_output_add_detail()
                            })),
                    ),
            )
            .dropdown_menu({
                let menu = self.output_add_menu(cx);
                move |popup, window, cx| menu(popup, window, cx)
            })
    }

    /// Removing an output deletes its settings, so it asks first.
    fn confirm_remove_output(&self, id: OutputId, window: &mut Window, cx: &mut Context<Self>) {
        let label = output_label(id);
        let owner = cx.entity().downgrade();
        window.open_modal(cx, move |dialog, _, cx| {
            let scheme = Style::get(cx).scheme;
            let owner = owner.clone();
            crate::app::ui::plugins::surface(
                dialog
                    .width(px(crate::app::ui::plugins::WIDTH))
                    .p(px(0.0))
                    .centered()
                    .close_button(false),
                cx,
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .p(px(16.0))
                    .child(
                        Type::HeadlineSmall
                            .apply(div())
                            .text_color(scheme.on_surface.hsla())
                            .child(tr().msg_ui_remove_title(label.clone())),
                    )
                    .child(
                        Type::BodyMedium
                            .apply(div())
                            .text_color(scheme.on_surface_variant.hsla())
                            .child(tr().msg_ui_output_remove_body()),
                    )
                    .child(
                        div()
                            .flex()
                            .justify_end()
                            .gap(px(8.0))
                            .pt(px(8.0))
                            .child(
                                material::button(
                                    "modern-remove-cancel",
                                    ButtonKind::Text,
                                    tr().msg_common_cancel(),
                                    None,
                                    cx,
                                )
                                .on_click(|_, window, cx| window.close_dialog(cx)),
                            )
                            .child(
                                material::button(
                                    "modern-remove-confirm",
                                    ButtonKind::Danger,
                                    tr().msg_common_remove(),
                                    None,
                                    cx,
                                )
                                .on_click(move |_, window, cx| {
                                    window.close_dialog(cx);
                                    let _ = owner.update(cx, |this, cx| this.remove_output(id, cx));
                                }),
                            ),
                    ),
            )
        });
    }
}
