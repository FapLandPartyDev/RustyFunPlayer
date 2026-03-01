#![cfg(any(target_os = "linux", target_os = "freebsd"))]
mod linux;

pub use linux::{current_platform, linux_platform};

#[cfg(feature = "wayland")]
pub use linux::{FocusedKeyboardEvent, FocusedKeyboardObserver, observe_focused_wayland_keyboard};
