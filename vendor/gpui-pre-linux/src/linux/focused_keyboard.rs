//! Observation of the app's focused Wayland keyboard stream.

use std::{
    cell::RefCell,
    rc::{Rc, Weak},
};

/// Focused keyboard observations are separate from text input and composition.
#[derive(Debug)]
pub enum FocusedKeyboardEvent {
    Enter(Vec<(u32, u32)>),
    Leave,
    Key {
        code: u32,
        symbol: u32,
        pressed: bool,
        repeated: bool,
    },
}

type Listener = dyn Fn(FocusedKeyboardEvent);

thread_local! {
    static LISTENER: RefCell<Option<Weak<Listener>>> = const { RefCell::new(None) };
}

/// Retain this handle on the GPUI event thread while observing focused keys.
pub struct FocusedKeyboardObserver {
    _listener: Rc<Listener>,
}

pub fn observe_focused_wayland_keyboard(
    listener: impl Fn(FocusedKeyboardEvent) + 'static,
) -> FocusedKeyboardObserver {
    let listener: Rc<Listener> = Rc::new(listener);
    LISTENER.with_borrow_mut(|slot| *slot = Some(Rc::downgrade(&listener)));
    FocusedKeyboardObserver {
        _listener: listener,
    }
}

pub(super) fn publish(event: impl FnOnce() -> FocusedKeyboardEvent) {
    let listener = LISTENER.with_borrow(|slot| slot.as_ref().and_then(Weak::upgrade));
    if let Some(listener) = listener {
        listener(event());
    }
}
