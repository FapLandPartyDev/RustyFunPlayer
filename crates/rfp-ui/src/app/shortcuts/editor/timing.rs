//! Editable trigger timing fields.

use super::*;

#[derive(Clone, Copy)]
pub(super) enum TimingField {
    ClickCount,
    MaximumClickInterval,
    MinimumHoldDuration,
    MaximumHoldDuration,
}

impl TimingField {
    pub(super) const ALL: [Self; 4] = [
        Self::ClickCount,
        Self::MaximumClickInterval,
        Self::MinimumHoldDuration,
        Self::MaximumHoldDuration,
    ];

    fn minimum(self) -> i32 {
        match self {
            Self::MaximumHoldDuration => -1,
            _ => 1,
        }
    }

    pub(super) fn value(self, trigger: Trigger) -> Option<i32> {
        match (self, trigger) {
            (Self::ClickCount, Trigger::ButtonClick { count, .. }) => i32::try_from(count).ok(),
            (
                Self::MaximumClickInterval,
                Trigger::ButtonClick {
                    maximum_interval_ms,
                    ..
                },
            ) => i32::try_from(maximum_interval_ms).ok(),
            (
                Self::MinimumHoldDuration,
                Trigger::ButtonHold {
                    minimum_duration_ms,
                    ..
                },
            ) => i32::try_from(minimum_duration_ms).ok(),
            (
                Self::MaximumHoldDuration,
                Trigger::ButtonHold {
                    maximum_duration_ms,
                    ..
                },
            ) => Some(maximum_duration_ms),
            _ => None,
        }
    }

    fn set(self, trigger: &mut Trigger, value: i32) {
        match (self, trigger) {
            (Self::ClickCount, Trigger::ButtonClick { count, .. }) => *count = value as u32,
            (
                Self::MaximumClickInterval,
                Trigger::ButtonClick {
                    maximum_interval_ms,
                    ..
                },
            ) => {
                *maximum_interval_ms = value as u32;
            }
            (
                Self::MinimumHoldDuration,
                Trigger::ButtonHold {
                    minimum_duration_ms,
                    ..
                },
            ) => {
                *minimum_duration_ms = value as u32;
            }
            (
                Self::MaximumHoldDuration,
                Trigger::ButtonHold {
                    maximum_duration_ms,
                    ..
                },
            ) => {
                *maximum_duration_ms = value;
            }
            _ => {}
        }
    }

    pub(super) fn row(self, input: &Entity<InputState>, disabled: bool) -> impl IntoElement {
        let tr = tr();
        let (label, width, milliseconds) = match self {
            Self::ClickCount => (tr.msg_shortcut_click_count(), px(80.0), false),
            Self::MaximumClickInterval => (tr.msg_shortcut_max_click_interval(), px(150.0), true),
            Self::MinimumHoldDuration => (tr.msg_shortcut_min_duration(), px(120.0), true),
            Self::MaximumHoldDuration => (tr.msg_shortcut_max_duration(), px(120.0), true),
        };
        div()
            .flex()
            .items_center()
            .h(px(35.0))
            .gap(px(10.0))
            .px(px(5.0))
            .child(tr.msg_settings_row_label(&label))
            .child(
                div().w(width).child(
                    NumberInput::new(input)
                        .small()
                        .accessibility_label(label)
                        .disabled(disabled)
                        .when(milliseconds, |field| field.suffix("ms")),
                ),
            )
    }

    pub(super) fn bind(
        self,
        window: &mut Window,
        cx: &mut Context<ShortcutEditor>,
    ) -> Entity<InputState> {
        let field = cx.new(|cx| InputState::new(window, cx));
        // NumberInput can change its text without an input event, so observe
        // the entity. Focus and cursor blinks also notify; skip unchanged text.
        let mut observed = field.read(cx).value();
        cx.observe(&field, move |editor, field, cx| {
            let value = field.read(cx).value();
            if value == observed {
                return;
            }
            observed = value.clone();
            let Some(index) = editor.selected else {
                return;
            };
            if let Ok(number) = value.trim().parse::<i32>()
                && number >= self.minimum()
            {
                editor.shortcuts.update(cx, |shortcuts, cx| {
                    if let Some(binding) = shortcuts.settings.buttons.get_mut(index)
                        && self
                            .value(binding.trigger)
                            .is_some_and(|current| current != number)
                    {
                        self.set(&mut binding.trigger, number);
                        cx.notify();
                    }
                });
            }
        })
        .detach();
        cx.subscribe_in(
            &field,
            window,
            move |editor, field, event: &NumberInputEvent, window, cx| {
                let Some(current) = editor.selected_timing_value(self, cx) else {
                    return;
                };
                let number = match event {
                    NumberInputEvent::Step(StepAction::Increment) => current.saturating_add(1),
                    NumberInputEvent::Step(StepAction::Decrement) => {
                        current.saturating_sub(1).max(self.minimum())
                    }
                };
                field.update(cx, |field, cx| {
                    field.set_value(number.to_string(), window, cx)
                });
            },
        )
        .detach();
        cx.subscribe_in(
            &field,
            window,
            move |editor, field, event: &InputEvent, window, cx| {
                if !matches!(event, InputEvent::Blur | InputEvent::PressEnter { .. }) {
                    return;
                }
                let Some(current) = editor.selected_timing_value(self, cx) else {
                    return;
                };
                let value = field.read(cx).value();
                let number = value
                    .trim()
                    .parse::<i32>()
                    .map_or(current, |value| value.max(self.minimum()));
                let text = number.to_string();
                if value != text {
                    field.update(cx, |field, cx| field.set_value(text, window, cx));
                }
            },
        )
        .detach();
        field
    }
}
