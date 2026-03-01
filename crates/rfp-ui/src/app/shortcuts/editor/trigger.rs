//! Trigger settings: mode menus, timing fields and axis inversion.

use super::*;

impl ShortcutEditor {
    fn axis_invert(&self, index: usize, checked: bool, cx: &Context<Self>) -> gpui::Div {
        let shortcuts = self.shortcuts.clone();
        form_row(tr().msg_settings_row_label(tr().msg_shortcut_invert())).child(
            material_checkbox(cx, "axis-shortcut-invert", checked)
                .accessibility_label(tr().msg_shortcut_invert())
                .on_change(move |checked, _, _, cx| {
                    shortcuts.update(cx, |state, cx| {
                        if let Some(binding) = state.settings.buttons.get_mut(index)
                            && let Trigger::AxisDrive { invert, .. }
                            | Trigger::AxisOffset { invert, .. } = &mut binding.trigger
                        {
                            *invert = checked == CheckboxState::Checked;
                            cx.notify();
                        }
                    });
                }),
        )
    }

    fn trigger_mode_menu<M: Copy + Eq + 'static, const N: usize>(
        &self,
        button: Button,
        index: usize,
        selected: M,
        options: [M; N],
        label: fn(M) -> String,
        mode: fn(&mut Trigger) -> Option<&mut M>,
    ) -> impl IntoElement {
        let shortcuts = self.shortcuts.clone();
        button.dropdown_menu(move |menu, _, _| {
            let shortcuts = shortcuts.clone();
            choice_items(
                menu,
                options.map(|option| (option, label(option))),
                |&option| option == selected,
                move |option, _, cx| {
                    shortcuts.update(cx, |shortcuts, cx| {
                        if let Some(binding) = shortcuts.settings.buttons.get_mut(index)
                            && let Some(current) = mode(&mut binding.trigger)
                        {
                            *current = option;
                            cx.notify();
                        }
                    });
                },
            )
        })
    }

    pub(super) fn trigger_settings(&self, index: usize, cx: &Context<Self>) -> impl IntoElement {
        let binding = &self.shortcuts.read(cx).settings.buttons[index];
        let mut fields = div().flex().flex_col();
        if let Trigger::AxisThreshold { mode, .. } = binding.trigger {
            fields =
                fields
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .h(px(35.0))
                            .gap(px(8.0))
                            .px(px(5.0))
                            .child(div().w(px(85.0)).child(
                                tr().msg_settings_row_label(tr().msg_shortcut_trigger_value()),
                            ))
                            .child(
                                div().w(px(100.0)).child(
                                    NumberInput::new(&self.axis_percentage)
                                        .small()
                                        .suffix("%")
                                        .accessibility_label(tr().msg_shortcut_trigger_value()),
                                ),
                            ),
                    )
                    .child(
                        form_row(mode_caption()).child(
                            self.trigger_mode_menu(
                                selector("threshold-mode", mode.label(), false)
                                    .accessibility_label(tr().msg_shortcut_mode())
                                    .w(px(150.0)),
                                index,
                                mode,
                                ThresholdMode::ALL,
                                ThresholdMode::label,
                                |trigger| match trigger {
                                    Trigger::AxisThreshold { mode, .. } => Some(mode),
                                    _ => None,
                                },
                            ),
                        ),
                    );
        } else if let Trigger::AxisDrive { mode, invert } = binding.trigger {
            fields = fields
                .child(
                    form_row(mode_caption()).child(
                        self.trigger_mode_menu(
                            selector("axis-drive-mode", mode.label(), false)
                                .accessibility_label(tr().msg_shortcut_mode())
                                .w(px(150.0)),
                            index,
                            mode,
                            DriveMode::ALL,
                            DriveMode::label,
                            |trigger| match trigger {
                                Trigger::AxisDrive { mode, .. } => Some(mode),
                                _ => None,
                            },
                        ),
                    ),
                )
                .child(self.axis_invert(index, invert, cx));
        } else if let Trigger::AxisOffset { mode, invert, .. } = binding.trigger {
            fields = fields
                .child(
                    form_row(mode_caption()).h(px(28.0)).child(
                        self.trigger_mode_menu(
                            selector("axis-offset-mode", mode.label(), false)
                                .accessibility_label(tr().msg_shortcut_mode())
                                .w(px(130.0)),
                            index,
                            mode,
                            OffsetMode::ALL,
                            OffsetMode::label,
                            |trigger| match trigger {
                                Trigger::AxisOffset { mode, .. } => Some(mode),
                                _ => None,
                            },
                        ),
                    ),
                )
                .child(
                    form_row(tr().msg_settings_row_label(tr().msg_shortcut_speed()))
                        .h(px(28.0))
                        .child(
                            div().w(px(100.0)).child(
                                NumberInput::new(&self.axis_percentage)
                                    .small()
                                    .suffix("%")
                                    .accessibility_label(tr().msg_shortcut_speed()),
                            ),
                        ),
                )
                .child(self.axis_invert(index, invert, cx).h(px(28.0)));
        } else if let Trigger::ButtonHold { mode, .. } = binding.trigger {
            fields = fields.children(
                TimingField::ALL
                    .into_iter()
                    .zip(&self.timing_fields)
                    .filter(|(field, _)| field.value(binding.trigger).is_some())
                    .map(|(field, input)| {
                        field.row(
                            input,
                            mode == HoldMode::WhileHolding
                                && matches!(field, TimingField::MaximumHoldDuration),
                        )
                    }),
            );
            fields = fields.child(
                div()
                    .flex()
                    .items_center()
                    .h(px(35.0))
                    .gap(px(10.0))
                    .px(px(5.0))
                    .child(tr().msg_settings_row_label(tr().msg_shortcut_invoke_type()))
                    .child(
                        self.trigger_mode_menu(
                            selector("hold-invoke-type", mode.label(), false)
                                .accessibility_label(tr().msg_shortcut_invoke_type())
                                .w(px(150.0)),
                            index,
                            mode,
                            HoldMode::ALL,
                            HoldMode::label,
                            |trigger| match trigger {
                                Trigger::ButtonHold { mode, .. } => Some(mode),
                                _ => None,
                            },
                        ),
                    ),
            );
        } else if matches!(binding.trigger, Trigger::ButtonClick { .. }) {
            fields = fields.children(
                TimingField::ALL
                    .into_iter()
                    .zip(&self.timing_fields)
                    .filter(|(field, _)| field.value(binding.trigger).is_some())
                    .map(|(field, input)| field.row(input, false)),
            );
        }
        fields
    }
}

fn mode_caption() -> String {
    tr().msg_settings_row_label(tr().msg_shortcut_mode())
}
