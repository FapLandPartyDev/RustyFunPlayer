use gpui::{AppContext, Context, Entity, IntoElement, ParentElement, Render, Window, div};
use gpui_component::input::{InputEvent, InputState, NumberInputEvent, StepAction};

use super::Preferences;
use crate::app::shortcuts::Shortcuts;

#[derive(Clone, Copy)]
enum Field {
    Width,
    Height,
    WheelWidth,
    WheelHeight,
    UpdateRate,
}

impl Field {
    const ALL: [Self; 5] = [
        Self::Width,
        Self::Height,
        Self::WheelWidth,
        Self::WheelHeight,
        Self::UpdateRate,
    ];

    fn label(self) -> String {
        let tr = crate::i18n::tr();
        match self {
            Self::Width => tr.msg_shortcut_mouse_zone_width(),
            Self::Height => tr.msg_shortcut_mouse_zone_height(),
            Self::WheelWidth => tr.msg_shortcut_mouse_wheel_width(),
            Self::WheelHeight => tr.msg_shortcut_mouse_wheel_height(),
            Self::UpdateRate => tr.msg_shortcut_mouse_update_rate(),
        }
    }

    fn unit(self) -> String {
        match self {
            Self::Width | Self::Height => "px".into(),
            Self::WheelWidth | Self::WheelHeight => crate::i18n::tr().msg_shortcut_unit_steps(),
            Self::UpdateRate => "Hz".into(),
        }
    }

    fn range(self) -> std::ops::RangeInclusive<u32> {
        match self {
            Self::UpdateRate => 30..=1000,
            _ => 1..=i32::MAX as u32,
        }
    }

    fn get(self, settings: Preferences) -> u32 {
        match self {
            Self::Width => settings.width,
            Self::Height => settings.height,
            Self::WheelWidth => settings.wheel_width,
            Self::WheelHeight => settings.wheel_height,
            Self::UpdateRate => u32::from(settings.update_rate),
        }
    }

    fn set(self, settings: &mut Preferences, value: u32) {
        match self {
            Self::Width => settings.width = value,
            Self::Height => settings.height = value,
            Self::WheelWidth => settings.wheel_width = value,
            Self::WheelHeight => settings.wheel_height = value,
            Self::UpdateRate => settings.update_rate = value as u16,
        }
    }

    fn committed(self, text: &str, current: u32) -> u32 {
        let range = self.range();
        text.trim().parse::<i64>().map_or(current, |parsed| {
            parsed.clamp(i64::from(*range.start()), i64::from(*range.end())) as u32
        })
    }

    fn bind(
        self,
        shortcuts: &Entity<Shortcuts>,
        window: &mut Window,
        cx: &mut Context<MouseEditor>,
    ) -> Entity<InputState> {
        let initial = self.get(shortcuts.read(cx).settings.mouse);
        let value = cx.new(|cx| InputState::new(window, cx).default_value(initial.to_string()));
        // NumberInput can change its text without an input event, so observe
        // the entity. Focus and cursor blinks also notify; skip unchanged text.
        let mut observed = value.read(cx).value();
        cx.observe(&value, move |editor, value, cx| {
            let text = value.read(cx).value();
            if text == observed {
                return;
            }
            observed = text;
            let parsed = observed.trim().parse::<u32>();
            if let Ok(parsed) = parsed
                && self.range().contains(&parsed)
            {
                editor.shortcuts.update(cx, |shortcuts, _| {
                    self.set(&mut shortcuts.settings.mouse, parsed);
                    shortcuts.refresh_mouse_preferences();
                });
            }
        })
        .detach();
        cx.subscribe_in(
            &value,
            window,
            move |editor, value, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::Blur | InputEvent::PressEnter { .. }) {
                    let current = self.get(editor.shortcuts.read(cx).settings.mouse);
                    let text = value.read(cx).value();
                    if text == current.to_string() {
                        return;
                    }
                    let committed = self.committed(text.as_str(), current);
                    value.update(cx, |value, cx| {
                        value.set_value(committed.to_string(), window, cx)
                    });
                }
            },
        )
        .detach();
        cx.subscribe_in(
            &value,
            window,
            move |editor, value, event: &NumberInputEvent, window, cx| {
                let saved = self.get(editor.shortcuts.read(cx).settings.mouse);
                let current = self.committed(value.read(cx).value().as_str(), saved);
                let next = match event {
                    NumberInputEvent::Step(StepAction::Increment) => current.saturating_add(1),
                    NumberInputEvent::Step(StepAction::Decrement) => current.saturating_sub(1),
                };
                let range = self.range();
                let next = next.clamp(*range.start(), *range.end());
                if next != saved || value.read(cx).value() != next.to_string() {
                    value.update(cx, |value, cx| {
                        value.set_value(next.to_string(), window, cx)
                    });
                }
            },
        )
        .detach();
        value
    }
}

pub(in crate::app::shortcuts) struct MouseEditor {
    shortcuts: Entity<Shortcuts>,
    values: [Entity<InputState>; Field::ALL.len()],
}

impl MouseEditor {
    pub fn new(shortcuts: Entity<Shortcuts>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let values = Field::ALL.map(|field| field.bind(&shortcuts, window, cx));
        Self { shortcuts, values }
    }
}

impl Render for MouseEditor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div().children(
            Field::ALL
                .into_iter()
                .zip(&self.values)
                .map(|(field, value)| {
                    super::super::input_editor::field(
                        field.label(),
                        field.unit(),
                        value,
                        window,
                        cx,
                    )
                }),
        )
    }
}
