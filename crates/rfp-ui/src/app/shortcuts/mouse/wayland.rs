//! Pointer shortcuts scoped to the active application window.

use std::{cell::RefCell, collections::HashSet, rc::Rc, time::Instant};

use gpui::{
    Context, IntoElement, MouseButton, MouseDownEvent, MouseExitEvent, MouseMoveEvent,
    MouseUpEvent, NavigationDirection, Pixels, Point, ScrollDelta, ScrollEvent, ScrollSource,
    Window, WindowId, canvas, prelude::*,
};
use tokio::sync::watch;

use super::{
    super::{GestureValue, InputOwner, ShortcutInput},
    Position,
};

#[derive(Clone)]
pub(in crate::app) struct FocusedMouse {
    input: ShortcutInput,
    state: Rc<RefCell<State>>,
}

struct State {
    activity: watch::Receiver<Option<u64>>,
    owner: Option<(WindowId, u64)>,
    previous: Option<Point<Pixels>>,
    pressed: HashSet<MouseButton>,
    position: Position,
}

impl State {
    fn reset(&mut self) {
        self.owner = None;
        self.previous = None;
        self.pressed.clear();
        self.position.reset_pending();
    }
}

impl FocusedMouse {
    pub(in crate::app::shortcuts) fn new(input: ShortcutInput) -> Self {
        let state = State {
            activity: input.mouse_activity.subscribe(),
            owner: None,
            previous: None,
            pressed: HashSet::new(),
            position: Position::default(),
        };
        Self {
            input,
            state: Rc::new(RefCell::new(state)),
        }
    }

    pub(in crate::app) fn observe_activation<T: 'static>(
        &self,
        window: &mut Window,
        cx: &Context<T>,
    ) {
        let mouse = self.clone();
        cx.observe_window_activation(window, move |_, window, _| {
            if !window.is_window_active() {
                mouse.cancel(window);
            }
        })
        .detach();
    }

    pub(in crate::app) fn listeners(&self) -> impl IntoElement {
        let mouse = self.clone();
        canvas(
            |_, _, _| {},
            move |_, (), window, _| {
                let source = mouse.clone();
                window.on_mouse_event(move |event: &MouseDownEvent, phase, window, _| {
                    if phase.capture() {
                        source.button(window, event.button, true);
                    }
                });
                let source = mouse.clone();
                window.on_mouse_event(move |event: &MouseUpEvent, phase, window, _| {
                    if phase.capture() {
                        source.button(window, event.button, false);
                    }
                });
                let source = mouse.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, _| {
                    if phase.capture() {
                        source.update(window, Some(event.position), [0.0; 2]);
                    }
                });
                let source = mouse.clone();
                window.on_mouse_event(move |event: &ScrollEvent, phase, window, _| {
                    if phase.capture() && event.source == ScrollSource::Pointer {
                        source.update(window, None, wheel_delta(event.delta));
                    }
                });
                let source = mouse.clone();
                window.on_mouse_event(move |_: &MouseExitEvent, phase, window, _| {
                    if phase.capture() {
                        source.cancel(window);
                    }
                });
            },
        )
        .absolute()
        .inset_0()
    }

    fn with_state(&self, window: &Window, update: impl FnOnce(&mut State, u64)) {
        if !window.is_window_active() {
            return;
        }
        let mut state = self.state.borrow_mut();
        if state.activity.has_changed().unwrap_or(false) {
            state.reset();
        }
        let Some(epoch) = *state.activity.borrow_and_update() else {
            return;
        };
        let owner = (window.window_handle().window_id(), epoch);
        if state.owner != Some(owner) {
            state.reset();
            state.owner = Some(owner);
        }
        update(&mut state, epoch);
    }

    fn button(&self, window: &Window, button: MouseButton, pressed: bool) {
        self.with_state(window, |state, epoch| {
            let changed = if pressed {
                state.pressed.insert(button)
            } else {
                state.pressed.remove(&button)
            };
            if changed {
                self.send(button_name(button), GestureValue::Button(pressed), epoch);
            }
        });
    }

    fn update(&self, window: &Window, point: Option<Point<Pixels>>, wheel: [f64; 2]) {
        self.with_state(window, |state, epoch| {
            let mut motion = [0.0; 2];
            if let Some(point) = point
                && let Some(previous) = state.previous.replace(point)
            {
                let delta = point - previous;
                motion = [f64::from(delta.x), f64::from(delta.y)];
            }
            state.position.update(
                *self.input.mouse_preferences.borrow(),
                motion,
                wheel,
                Instant::now(),
                |name, value| self.send(name, value, epoch),
            );
        });
    }

    fn cancel(&self, window: &Window) {
        let mut state = self.state.borrow_mut();
        if let Some((owner, epoch)) = state.owner
            && owner == window.window_handle().window_id()
        {
            state.reset();
            self.send("", GestureValue::SourceDisconnected, epoch);
        }
    }

    fn send(&self, name: &str, value: GestureValue, epoch: u64) {
        self.input
            .send_at_generation(InputOwner::Mouse, name.to_owned(), value, epoch);
    }
}

fn button_name(button: MouseButton) -> &'static str {
    match button {
        MouseButton::Left => "Left",
        MouseButton::Right => "Right",
        MouseButton::Middle => "Middle",
        MouseButton::Navigate(NavigationDirection::Back) => "XButton1",
        MouseButton::Navigate(NavigationDirection::Forward) => "XButton2",
    }
}

fn wheel_delta(delta: ScrollDelta) -> [f64; 2] {
    // GPUI reports three lines per wheel notch. Use 20 logical pixels per
    // line to express continuous scrolling in the same units.
    let pixels = delta.pixel_delta(gpui::px(20.0));
    [f64::from(pixels.y) / 60.0, -f64::from(pixels.x) / 60.0]
}
