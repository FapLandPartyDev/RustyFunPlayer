use gpui::{AppContext, Context, Entity, IntoElement, ParentElement, Render, Window, div};
use gpui_component::input::{InputEvent, InputState, NumberInputEvent, StepAction};

use super::Preferences;
use crate::app::shortcuts::Shortcuts;

#[derive(Clone, Copy)]
enum Field {
    Right,
    Left,
    Trigger,
}

impl Field {
    const ALL: [Self; 3] = [Self::Right, Self::Left, Self::Trigger];

    fn label(self) -> String {
        let tr = crate::i18n::tr();
        match self {
            Self::Right => tr.msg_shortcut_gamepad_right_dead_zone(),
            Self::Left => tr.msg_shortcut_gamepad_left_dead_zone(),
            Self::Trigger => tr.msg_shortcut_gamepad_trigger_dead_zone(),
        }
    }

    fn value(self, preferences: &mut Preferences) -> &mut f64 {
        match self {
            Self::Right => &mut preferences.right_dead_zone,
            Self::Left => &mut preferences.left_dead_zone,
            Self::Trigger => &mut preferences.trigger_dead_zone,
        }
    }

    fn get(self, mut preferences: Preferences) -> f64 {
        *self.value(&mut preferences)
    }

    fn display(self, preferences: Preferences) -> String {
        format!("{:.2}", self.get(preferences) * 100.0)
    }

    fn committed(self, text: &str, preferences: Preferences) -> f64 {
        let current = self.get(preferences);
        if text == self.display(preferences) {
            return current;
        }
        text.trim()
            .parse::<f64>()
            .ok()
            .filter(|percent| percent.is_finite())
            .map_or(current, |percent| percent.clamp(0.0, 100.0) / 100.0)
    }

    fn set(self, shortcuts: &mut Shortcuts, value: f64) {
        *self.value(&mut shortcuts.settings.gamepad) = value;
        shortcuts.refresh_gamepad_preferences();
    }

    fn bind(
        self,
        shortcuts: &Entity<Shortcuts>,
        window: &mut Window,
        cx: &mut Context<GamepadEditor>,
    ) -> Entity<InputState> {
        let initial = self.display(shortcuts.read(cx).settings.gamepad);
        let input = cx.new(|cx| InputState::new(window, cx).default_value(initial));
        cx.subscribe_in(
            &input,
            window,
            move |editor, input, event: &InputEvent, window, cx| match event {
                InputEvent::Change => {
                    if let Ok(percent) = input.read(cx).value().trim().parse::<f64>()
                        && (0.0..=100.0).contains(&percent)
                    {
                        editor
                            .shortcuts
                            .update(cx, |shortcuts, _| self.set(shortcuts, percent / 100.0));
                    }
                }
                InputEvent::Blur | InputEvent::PressEnter { .. } => {
                    let text = input.read(cx).value();
                    let preferences = editor.shortcuts.read(cx).settings.gamepad;
                    if text == self.display(preferences) {
                        return;
                    }
                    let value = self.committed(text.as_str(), preferences);
                    editor
                        .shortcuts
                        .update(cx, |shortcuts, _| self.set(shortcuts, value));
                    input.update(cx, |input, cx| {
                        input.set_value(format!("{:.2}", value * 100.0), window, cx);
                    });
                }
                InputEvent::Focus => {}
            },
        )
        .detach();
        cx.subscribe_in(
            &input,
            window,
            move |editor, input, event: &NumberInputEvent, window, cx| {
                let preferences = editor.shortcuts.read(cx).settings.gamepad;
                let old = self.committed(input.read(cx).value().as_str(), preferences);
                let step = match event {
                    NumberInputEvent::Step(StepAction::Increment) => 0.01,
                    NumberInputEvent::Step(StepAction::Decrement) => -0.01,
                };
                let next = (old + step).clamp(0.0, 1.0);
                editor
                    .shortcuts
                    .update(cx, |shortcuts, _| self.set(shortcuts, next));
                input.update(cx, |input, cx| {
                    input.set_value(format!("{:.2}", next * 100.0), window, cx)
                });
            },
        )
        .detach();
        input
    }
}

pub(in crate::app::shortcuts) struct GamepadEditor {
    shortcuts: Entity<Shortcuts>,
    values: [Entity<InputState>; Field::ALL.len()],
}

impl GamepadEditor {
    pub fn new(shortcuts: Entity<Shortcuts>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let values = Field::ALL.map(|field| field.bind(&shortcuts, window, cx));
        Self { shortcuts, values }
    }
}

impl Render for GamepadEditor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div().children(
            Field::ALL
                .into_iter()
                .zip(&self.values)
                .map(|(field, input)| {
                    super::super::input_editor::field(field.label(), "%".into(), input, window, cx)
                }),
        )
    }
}
