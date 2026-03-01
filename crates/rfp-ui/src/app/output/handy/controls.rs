//! The Handy output panel: connection toolbar, source axis, mode, keys and ranges.

use gpui::{
    AnyElement, Context, Focusable, Hsla, IntoElement, ParentElement, Pixels, SharedString, Styled,
    WeakEntity, Window, div, prelude::*, px,
};
use gpui_component::{
    ActiveTheme, Disableable, Icon, IconName, Sizable,
    button::Button,
    input::{Input, InputContentType},
    menu::DropdownMenu,
    slider::Slider,
};
use rfp_adapters::outputs::handy::{Api, Mode};
use rfp_core::axis::AxisId;

use super::{CredentialOwner, HandyOutput};
use crate::{
    app::{
        output::{Connection, OutputDetail as _, OutputKind, Player, toolbar, toolbar_button},
        widgets::choice::choice_items,
        widgets::motion::Disclosure,
        widgets::range,
    },
    i18n::tr,
};

impl Player {
    pub(in crate::app::output) fn handy_controls(
        &self,
        index: usize,
        output: &HandyOutput,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let owner = CredentialOwner {
            index,
            field: output.connection.entity_id(),
        };
        let expanded = self.output_expanded;
        let disclosure = Disclosure::new(("handy-disclosure", index), expanded, window, cx);
        div()
            .id(("handy-controls", index))
            .child(self.handy_toolbar(owner, output, disclosure.icon(), cx))
            .children(disclosure.body(|| self.handy_body(owner, output, window, cx)))
    }

    fn handy_toolbar(
        &self,
        owner: CredentialOwner,
        output: &HandyOutput,
        disclosure: Icon,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let index = owner.index;
        let connected = output.live.connection == Connection::Connected;
        let expanded = self.output_expanded;
        let settings_view = cx.entity().downgrade();
        toolbar::output_toolbar(
            [
                toolbar::connect_button("handy-connect", connected)
                    .disabled(!connected && !output.ready(cx))
                    .on_click(cx.listener(move |player, _, _, cx| {
                        if let Some(output) = player.handy_at(owner) {
                            if output.live.connection == Connection::Connected {
                                player.disconnect_handy(index, cx);
                            } else {
                                player.connect_handy(index, false, cx);
                            }
                        }
                    }))
                    .into_any_element(),
                toolbar::auto_connect_button(
                    "handy-auto",
                    output.settings.auto_connect,
                    20.0,
                    toolbar::AutoConnectMark::Selected,
                )
                .on_click(cx.listener(move |player, _, _, cx| {
                    if let Some(output) = player.handy_at_mut(owner) {
                        output.set_auto_connect(None);
                        cx.notify();
                    }
                }))
                .into_any_element(),
            ],
            toolbar::update_settings_menu(
                toolbar::update_settings_button(
                    "handy-settings",
                    "rfp/timer-cog-outline.svg",
                    20.0,
                ),
                move |cx| {
                    let view = settings_view.upgrade()?;
                    let output = view.read(cx).handy_at(owner)?;
                    Some(handy_update_settings(output))
                },
            ),
            toolbar_button("handy-expand", disclosure, 18.0)
                .tooltip(if expanded {
                    tr().msg_output_collapse()
                } else {
                    tr().msg_output_expand()
                })
                .on_click(cx.listener(Self::toggle_output_expansion)),
            cx,
        )
    }

    fn handy_body(
        &self,
        owner: CredentialOwner,
        output: &HandyOutput,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let disabled = output.live.connection != Connection::Disconnected;
        let mode = output.settings.mode;
        let view = cx.entity().downgrade();
        let material = crate::app::ui::Interface::modern(cx);
        let viewport = f32::from(window.viewport_size().width);
        let compact = material && viewport < 760.0;
        let width = px(if compact {
            (viewport - 160.0).clamp(160.0, 260.0)
        } else {
            260.0
        });
        let outline = crate::app::ui::style::Style::get(cx).scheme.outline.hsla();
        let field = material.then_some((width, outline));
        let axis = handy_axis_button(owner, output.settings.axis, disabled, view.clone(), field);
        let mode_menu = handy_mode_button(owner, mode, disabled, view, field);
        let connection = Input::new(&output.connection)
            .small()
            .w(px(220.0))
            .cleanable(true)
            .content_type(InputContentType::Password)
            .aria_label(tr().msg_output_handy_connection_key_accessible())
            .disabled(disabled);
        let application = Input::new(&output.application)
            .small()
            .w(px(220.0))
            .mask_toggle()
            .cleanable(true)
            .content_type(InputContentType::Password)
            .aria_label(tr().msg_output_handy_application_id_accessible())
            .disabled(disabled);
        // Without a custom ID the field folds into a button, so a connection key
        // is not pasted into the wrong field.
        let custom_application = (!output.show_application).then(|| {
            Button::new(("handy-custom-application", owner.index))
                .outline()
                .small()
                .label(tr().msg_output_handy_custom_application())
                .tooltip(tr().msg_output_handy_custom_application_tooltip())
                .disabled(disabled)
                .on_click(cx.listener(move |player, _, window, cx| {
                    if let Some(output) = player.handy_at_mut(owner) {
                        output.show_application = true;
                        output.application.focus_handle(cx).focus(window, cx);
                        cx.notify();
                    }
                }))
        });
        let builtin_hint = (output.show_application && Api::has_builtin_application()).then(|| {
            div()
                .text_size(px(11.0))
                .child(tr().msg_output_handy_builtin_application_hint())
        });
        let options = if material {
            let row = |label: String, field: AnyElement| {
                div()
                    .flex()
                    .gap(px(10.0))
                    .items_center()
                    .when(compact, |row| row.flex_col().items_start())
                    .child(div().w(px(120.0)).child(label))
                    .child(field)
            };
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(row(
                    tr().msg_output_handy_source_axis(),
                    axis.into_any_element(),
                ))
                .child(row(
                    tr().msg_output_handy_mode(),
                    mode_menu.into_any_element(),
                ))
                .child(row(
                    tr().msg_output_handy_connection_key(),
                    handy_text_field(connection.mask_toggle(), width, outline).into_any_element(),
                ))
                .child(row(
                    tr().msg_output_handy_application_id(),
                    match custom_application {
                        Some(button) => button.into_any_element(),
                        None => div()
                            .flex()
                            .flex_col()
                            .gap(px(4.0))
                            .child(handy_text_field(application, width, outline))
                            .children(builtin_hint)
                            .into_any_element(),
                    },
                ))
        } else {
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(tr().msg_output_handy_source_axis_label())
                        .child(axis)
                        .child(tr().msg_output_handy_mode_label())
                        .child(mode_menu),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(10.0))
                        .child(connection)
                        .map(|row| match custom_application {
                            Some(button) => row.child(button),
                            None => row.child(application),
                        }),
                )
                .children(builtin_hint)
        };
        div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .px(px(20.0))
            .pt(px(8.0))
            .pb(px(18.0))
            .text_size(px(if material { 14.0 } else { 13.0 }))
            .bg(cx.theme().background)
            .child(options)
            .child(div().text_size(px(11.0)).child(match mode {
                Mode::Hdsp => tr().msg_output_handy_hdsp_hint(),
                Mode::Hsp => tr().msg_output_handy_hsp_hint(),
                Mode::Hssp => tr().msg_output_handy_hssp_upload(),
            }))
            .when(!crate::app::ui::Interface::modern(cx), |panel| {
                panel.children(range::axis_grid(
                    OutputKind::Handy.label(),
                    self.axis_columns(window),
                    &output.ranges,
                    |axis| output.settings.range(axis).enabled,
                    false,
                    move |this, axis, cx| {
                        if let Some(output) = this.handy_at_mut(owner) {
                            output.toggle_axis(axis);
                            cx.notify();
                        }
                    },
                    window,
                    cx,
                ))
            })
    }
}

/// The update settings popup for the output's current mode.
fn handy_update_settings(output: &HandyOutput) -> AnyElement {
    let text = tr();
    let requests = i64::try_from(output.feedback.commands).unwrap_or(i64::MAX);
    let title = match output.settings.mode {
        Mode::Hdsp => text.msg_output_buttplug_polled_update(),
        Mode::Hsp => text.msg_output_file_fixed_update(),
        Mode::Hssp => text.msg_output_handy_script_synchronization(),
    };
    toolbar::update_settings_panel(6.0)
        .child(div().font_weight(gpui::FontWeight::BOLD).child(title))
        .when(output.settings.mode == Mode::Hsp, |panel| {
            panel.child(Slider::new(&output.interval)).child(
                text.msg_unit_hertz(
                    text.number(1000.0 / f64::from(output.settings.interval_ms), 1),
                ),
            )
        })
        .child(
            div()
                .text_size(px(11.0))
                .child(text.msg_output_handy_requests(text.integer(requests))),
        )
        .into_any_element()
}

fn handy_axis_button(
    owner: CredentialOwner,
    axis: Option<AxisId>,
    disabled: bool,
    axis_view: WeakEntity<Player>,
    field: Option<(Pixels, Hsla)>,
) -> impl IntoElement {
    let missing = if field.is_some() {
        tr().msg_common_none()
    } else {
        tr().msg_output_handy_select()
    };
    let value = axis.map_or_else(|| missing.into(), |axis| axis.to_string().into());
    handy_menu_button("handy-axis", value, field)
        .disabled(disabled)
        .dropdown_menu(move |menu, _, cx| {
            // Read the axes when the menu opens,
            // not on every render of the panel.
            let options: Vec<_> = axis_view
                .upgrade()
                .map(|player| {
                    player
                        .read(cx)
                        .playback
                        .axes()
                        .iter()
                        .map(|(axis, _)| *axis)
                        .collect()
                })
                .unwrap_or_default();
            let view = axis_view.clone();
            choice_items(
                menu,
                options
                    .into_iter()
                    .map(Some)
                    .chain(std::iter::once(None))
                    .map(|option| {
                        let label = option.map_or_else(
                            || {
                                if field.is_some() {
                                    tr().msg_common_none()
                                } else {
                                    tr().msg_output_buttplug_clear()
                                }
                            },
                            |axis| axis.to_string(),
                        );
                        (option, label)
                    }),
                |&option| axis == option,
                move |option, window, cx| {
                    let _ = view.update(cx, |player, cx| {
                        if let Some(output) = player.handy_at_mut(owner)
                            && output.live.connection == Connection::Disconnected
                        {
                            output.select_axis(option, window, cx);
                            cx.notify();
                        }
                    });
                },
            )
        })
}

fn handy_mode_button(
    owner: CredentialOwner,
    mode: Mode,
    disabled: bool,
    mode_view: WeakEntity<Player>,
    field: Option<(Pixels, Hsla)>,
) -> impl IntoElement {
    handy_menu_button("handy-mode", mode.label().into(), field)
        .disabled(disabled)
        .dropdown_menu(move |menu, _, _| {
            let view = mode_view.clone();
            choice_items(
                menu,
                Mode::ALL.map(|option| (option, option.label())),
                |&option| mode == option,
                move |option, _, cx| {
                    let _ = view.update(cx, |player, cx| {
                        if let Some(output) = player.handy_at_mut(owner)
                            && output.live.connection == Connection::Disconnected
                        {
                            output.settings.mode = option;
                            cx.notify();
                        }
                    });
                },
            )
        })
}

fn handy_menu_button(
    id: &'static str,
    value: SharedString,
    field: Option<(Pixels, Hsla)>,
) -> Button {
    let button = Button::new(id).outline().small();
    let Some((width, outline)) = field else {
        return button.label(value);
    };
    button
        .h(px(40.0))
        .w(width)
        .px(px(12.0))
        .rounded(px(4.0))
        .border_color(outline)
        .bg(gpui::transparent_black())
        .child(
            div()
                .w_full()
                .flex()
                .items_center()
                .justify_between()
                .text_size(px(14.0))
                .child(value)
                .child(Icon::new(IconName::ChevronDown).size(px(16.0))),
        )
}

fn handy_text_field(input: Input, width: Pixels, outline: Hsla) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .h(px(40.0))
        .w(width)
        .px(px(12.0))
        .rounded(px(4.0))
        .border_1()
        .border_color(outline)
        .child(input.appearance(false).w_full().px_0().text_size(px(14.0)))
}
