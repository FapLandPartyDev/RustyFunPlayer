//! The output tabs, the add-output menu and the selected output's panel.

use gpui::{Context, IntoElement, Window, div, prelude::*, px, rgb};
use gpui_base::FocusTrapElement;
use gpui_component::{
    ActiveTheme, Disableable, Icon, Selectable,
    button::{Button, ButtonVariants},
    popover::Popover,
};

use crate::{
    app::{
        Player,
        settings::{OutputId, OutputKind},
        theme::Palette,
        widgets::{popup_toolbar_button, toolbar_button},
    },
    i18n::tr,
};

impl Player {
    fn output_tab(&self, id: OutputId, cx: &Context<Self>) -> impl IntoElement {
        let connection = self.output_connection(id);
        let selected = id == self.selected_output;
        let name = id.kind.label();
        let shown_name = id.kind.display_name();
        let index = tr().integer(i64::try_from(id.index).unwrap_or(i64::MAX));
        let accessible_name = tr().msg_output_tab(shown_name.clone(), index.clone());
        let tab = Button::new(format!("output-tab-{name}-{}", id.index))
            .ghost()
            .when(selected, ButtonVariants::text)
            .role(gpui::Role::Tab)
            .selected(selected)
            .accessibility_label(accessible_name.clone())
            .flex_shrink_0()
            .w(px(100.0))
            .h(px(36.0))
            .rounded_none()
            .p_0()
            .child(
                crate::app::widgets::connection_tab::face(
                    shown_name,
                    connection,
                    selected,
                    Palette::get(cx),
                )
                .when(selected, |tab| {
                    tab.child(
                        div()
                            .absolute()
                            .top(px(2.0))
                            .left(px(4.0))
                            .text_size(px(9.0))
                            .text_color(rgb(0x7c7c7c))
                            .child(index),
                    )
                }),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(position) = this
                    .output_order
                    .iter()
                    .position(|candidate| *candidate == id)
                {
                    this.selected_output = id;
                    this.output_tabs_scroll.scroll_to_item(position);
                    cx.notify();
                }
            }));
        div()
            .relative()
            .flex_shrink_0()
            .child(tab)
            .when(selected, |wrapper| {
                wrapper.child(
                    div().absolute().top(px(1.0)).right(px(1.0)).child(
                        toolbar_button(
                            format!("remove-output-{name}-{}", id.index),
                            Icon::default().path("rfp/close.svg"),
                            12.0,
                        )
                        .size(px(16.0))
                        .tooltip(tr().msg_output_remove())
                        .accessibility_label(tr().msg_output_remove_accessible(accessible_name))
                        .on_click(cx.listener(move |this, _, _, cx| this.remove_output(id, cx))),
                    ),
                )
            })
    }

    fn add_output_menu(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let owner = cx.entity().downgrade();
        let focus = window
            .use_keyed_state("output-chooser-focus", cx, |_, cx| cx.focus_handle())
            .read(cx)
            .clone();
        let options = OutputKind::MENU;
        Popover::new("output-chooser")
            .anchor(gpui::Anchor::LeftCenter)
            .offset(px(8.0))
            .appearance(false)
            .track_focus(&focus)
            .trigger(
                popup_toolbar_button("add-output", Icon::default().path("rfp/plus.svg"), 22.0)
                    .tooltip(tr().msg_output_add())
                    .accessibility_label(tr().msg_output_add()),
            )
            .content(move |_, _, cx| {
                let panel = div()
                    .id("output-chooser-list")
                    .track_focus(&focus)
                    .focus_trap("output-chooser-trap", &focus);
                let Some(player) = owner.upgrade() else {
                    return panel;
                };
                let player = player.read(cx);
                let palette = Palette::get(cx);
                let popup = cx.entity().downgrade();
                let menu_focus = focus.clone();
                panel
                    .role(gpui::Role::List)
                    .flex()
                    .flex_col()
                    .w(px(87.0))
                    .px(px(3.0))
                    .py(px(8.0))
                    .gap(px(5.0))
                    .bg(palette.panel())
                    .rounded(px(2.0))
                    .shadow_md()
                    .on_key_down(move |event, window, cx| {
                        let previous = window.focused(cx);
                        match event.keystroke.key.as_str() {
                            "up" => window.focus_prev(cx),
                            "down" => window.focus_next(cx),
                            _ => return,
                        }
                        if !menu_focus.contains_focused(window, cx) {
                            previous.as_ref().unwrap_or(&menu_focus).focus(window, cx);
                        }
                        cx.stop_propagation();
                    })
                    .children(options.into_iter().map(|kind| {
                        let disabled = kind != OutputKind::Serial
                            && !player.output_visible(kind.into())
                            && player.output_connection(kind.into()).busy();
                        let owner = owner.clone();
                        let popup = popup.clone();
                        Button::new(kind.label())
                            .outline()
                            .w(px(81.0))
                            .h(px(32.0))
                            .rounded(px(2.0))
                            .border_color(palette.mid)
                            .shadow_sm()
                            .p_0()
                            .text_size(px(12.0))
                            .label(kind.display_name())
                            .disabled(disabled)
                            .tooltip(tr().msg_output_add_new())
                            .on_click(move |_, window, cx| {
                                let _ = owner.update(cx, |player, cx| {
                                    player.add_output(kind, window, cx);
                                });
                                let _ = popup.update(cx, |popup, cx| popup.dismiss(window, cx));
                            })
                    }))
            })
    }

    pub(in crate::app) fn outputs(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let restore_selection = (self.output_tabs_scroll.bounds().size.width == px(0.0))
            .then(|| {
                self.output_order
                    .iter()
                    .position(|id| *id == self.selected_output)
            })
            .flatten()
            .map(|position| (position, self.selected_output, cx.entity().downgrade()));
        div()
            .id("outputs")
            .flex_shrink_0()
            .rounded(px(2.0))
            .shadow_sm()
            .bg(cx.theme().background)
            .child(
                div()
                    .flex()
                    .h(px(36.0))
                    .items_center()
                    .bg(Palette::get(cx).toolbar())
                    .child(
                        div()
                            .when_some(restore_selection, |tabs, (position, id, player)| {
                                // The scroll handle learns its overflow axis during the first
                                // prepaint. Request the saved tab once that layout is ready.
                                tabs.on_children_prepainted(move |_, window, _| {
                                    let player = player.clone();
                                    window.on_next_frame(move |_, cx| {
                                        let _ = player.update(cx, |this, cx| {
                                            if this.selected_output == id
                                                && this.output_order.get(position) == Some(&id)
                                            {
                                                this.output_tabs_scroll.scroll_to_item(position);
                                                cx.notify();
                                            }
                                        });
                                    });
                                })
                            })
                            .id("output-tabs")
                            .flex()
                            .flex_1()
                            .min_w_0()
                            .overflow_x_scroll()
                            .track_scroll(&self.output_tabs_scroll)
                            .children(self.output_order.iter().map(|&id| self.output_tab(id, cx))),
                    )
                    .child(self.add_output_menu(window, cx))
                    .child(
                        toolbar_button(
                            "output-common-settings-trigger",
                            Icon::default().path("rfp/cog.svg"),
                            19.0,
                        )
                        .tooltip(tr().msg_output_common_settings())
                        .accessibility_label(tr().msg_output_target_settings())
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.output_scan
                                .open(tr().msg_output_target_settings(), window, cx)
                        })),
                    ),
            )
            .children(self.output_panel(self.selected_output, window, cx))
    }

    /// Settings of one output. Each [`OutputKind`] names its panel here, and
    /// every interface shows the panel from this one place.
    pub(in crate::app) fn output_panel(
        &self,
        id: OutputId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<gpui::AnyElement> {
        Some(match id.kind {
            OutputKind::Udp | OutputKind::Tcp | OutputKind::WebSocket | OutputKind::Pipe => {
                self.networks.get(&id).filter(|output| output.visible)?;
                self.network_controls(id, window, cx).into_any_element()
            }
            OutputKind::File => {
                let output = self
                    .recordings
                    .get(&id.index)
                    .filter(|output| output.visible)?;
                self.recording_controls(id, output, window, cx)
                    .into_any_element()
            }
            OutputKind::Buttplug => {
                let output = self
                    .buttplugs
                    .get(&id.index)
                    .filter(|output| output.visible)?;
                self.buttplug_controls(id.index, output, window, cx)
                    .into_any_element()
            }
            OutputKind::Handy => {
                let output = self
                    .handy_outputs
                    .get(&id.index)
                    .filter(|output| output.visible)?;
                self.handy_controls(id.index, output, window, cx)
                    .into_any_element()
            }
            OutputKind::Serial => {
                let output = self.serial.get(&id.index).filter(|output| output.visible)?;
                self.serial_controls(id.index, output, window, cx)
                    .into_any_element()
            }
        })
    }
}
