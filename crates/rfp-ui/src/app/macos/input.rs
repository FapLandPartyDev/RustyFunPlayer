//! Desktop keyboard and mouse input on macOS through a listen-only Quartz
//! event tap: the counterpart of the X11 raw XInput2 readers. Key events
//! carry X keysyms, so saved shortcuts read the same on both systems.

use std::{ffi::c_void, io, ptr::NonNull, sync::mpsc as std_mpsc, thread, time::Duration};

use objc2_core_foundation::{CFMachPort, CFRetained, CFRunLoop, kCFRunLoopCommonModes};
use objc2_core_graphics::{
    CGEvent, CGEventField, CGEventMask, CGEventSource, CGEventSourceStateID, CGEventTapLocation,
    CGEventTapOptions, CGEventTapPlacement, CGEventTapProxy, CGEventType,
    CGPreflightListenEventAccess, CGRequestListenEventAccess,
};
use tokio::sync::mpsc;

/// One key, with the X keysym of its unshifted US layout symbol.
#[derive(Clone, Copy, Debug)]
pub(in crate::app) struct KeyEvent {
    pub device: u16,
    pub code: u8,
    pub symbol: u32,
    pub pressed: bool,
    pub repeated: bool,
}

pub(in crate::app) enum KeyboardEvent {
    Key(KeyEvent),
    #[allow(dead_code, reason = "macOS reads the repeat timing on every key")]
    RepeatChanged,
}

#[derive(Clone, Copy, Debug)]
pub(in crate::app) enum PointerEvent {
    Button(&'static str, bool),
    Motion {
        delta: [f64; 2],
        wheel: [f64; 2],
    },
    #[allow(dead_code, reason = "Quartz merges every pointing device")]
    TopologyChanged,
}

/// The keyboard device ID; Quartz merges every keyboard into one stream.
const KEYBOARD: u16 = 1;

/// The tap thread's run loop, which other threads may only stop.
struct RunLoop(CFRetained<CFRunLoop>);

// SAFETY: CFRunLoopStop is documented as safe to call from any thread, and
// nothing else is done with the run loop outside its own thread.
unsafe impl Send for RunLoop {}

/// Events from a running tap, which stops when this is dropped.
struct Tap<T> {
    events: mpsc::UnboundedReceiver<T>,
    run_loop: RunLoop,
}

impl<T> Drop for Tap<T> {
    fn drop(&mut self) {
        self.run_loop.0.stop();
    }
}

struct Context<T> {
    sender: mpsc::UnboundedSender<T>,
    translate: fn(CGEventType, &CGEvent) -> Option<T>,
    port: *const CFMachPort,
}

extern "C-unwind" fn callback<T>(
    _: CGEventTapProxy,
    kind: CGEventType,
    event: NonNull<CGEvent>,
    user_info: *mut c_void,
) -> *mut CGEvent {
    // SAFETY: the tap thread owns the context for the tap's whole life.
    let context = unsafe { &*user_info.cast::<Context<T>>() };
    if kind == CGEventType::TapDisabledByTimeout || kind == CGEventType::TapDisabledByUserInput {
        if !context.port.is_null() {
            // SAFETY: the port lives until the run loop below has stopped.
            CGEvent::tap_enable(unsafe { &*context.port }, true);
        }
    } else if let Some(translated) = (context.translate)(kind, unsafe { event.as_ref() }) {
        let _ = context.sender.send(translated);
    }
    event.as_ptr()
}

impl<T: Send + 'static> Tap<T> {
    fn start(
        mask: CGEventMask,
        translate: fn(CGEventType, &CGEvent) -> Option<T>,
    ) -> io::Result<Self> {
        let (sender, events) = mpsc::unbounded_channel();
        let (started, start) = std_mpsc::sync_channel(1);
        thread::Builder::new()
            .name("rfp-event-tap".into())
            .spawn(move || {
                let mut context = Box::new(Context {
                    sender,
                    translate,
                    port: std::ptr::null(),
                });
                // SAFETY: the callback matches the tap's signature, and the
                // context outlives the tap, which is invalidated below.
                let port = unsafe {
                    CGEvent::tap_create(
                        CGEventTapLocation::HIDEventTap,
                        CGEventTapPlacement::TailAppendEventTap,
                        CGEventTapOptions::ListenOnly,
                        mask,
                        Some(callback::<T>),
                        (&raw mut *context).cast(),
                    )
                };
                let Some(port) = port else {
                    let _ = started.send(Err(io::Error::new(
                        io::ErrorKind::PermissionDenied,
                        crate::i18n::tr().msg_macos_input_monitoring(),
                    )));
                    return;
                };
                context.port = &raw const *port;
                let (Some(source), Some(run_loop)) = (
                    CFMachPort::new_run_loop_source(None, Some(&port), 0),
                    CFRunLoop::current(),
                ) else {
                    let _ = started.send(Err(io::Error::other("cannot schedule the event tap")));
                    return;
                };
                // SAFETY: the common modes constant is a static CFString.
                run_loop.add_source(Some(&source), unsafe { kCFRunLoopCommonModes });
                CGEvent::tap_enable(&port, true);
                if started.send(Ok(RunLoop(run_loop.clone()))).is_err() {
                    return;
                }
                CFRunLoop::run();
                CGEvent::tap_enable(&port, false);
                CFMachPort::invalidate(&port);
                drop(context);
            })?;
        let run_loop = start
            .recv_timeout(Duration::from_secs(5))
            .map_err(|_| io::Error::other("the event tap did not start"))??;
        Ok(Self { events, run_loop })
    }

    async fn next(&mut self) -> io::Result<T> {
        self.events
            .recv()
            .await
            .ok_or_else(|| io::Error::other("the event tap stopped"))
    }
}

/// Asks once for Input Monitoring, which reading other apps' keys needs.
fn request_access() -> io::Result<()> {
    if CGPreflightListenEventAccess() || CGRequestListenEventAccess() {
        Ok(())
    } else {
        Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            crate::i18n::tr().msg_macos_input_monitoring(),
        ))
    }
}

fn mask(kinds: &[CGEventType]) -> CGEventMask {
    kinds.iter().fold(0, |mask, kind| mask | (1 << kind.0))
}

pub(in crate::app) struct Keyboard {
    tap: Tap<KeyEvent>,
}

impl Keyboard {
    pub fn connect() -> io::Result<Self> {
        request_access()?;
        let tap = Tap::start(
            mask(&[
                CGEventType::KeyDown,
                CGEventType::KeyUp,
                CGEventType::FlagsChanged,
            ]),
            key_event,
        )?;
        Ok(Self { tap })
    }

    pub async fn next(&mut self) -> io::Result<KeyboardEvent> {
        self.tap.next().await.map(KeyboardEvent::Key)
    }

    pub fn held_keys(&self) -> io::Result<impl Iterator<Item = (u8, u32)> + '_> {
        Ok((0_u8..128).filter_map(|code| {
            let symbol = keysym(code);
            (symbol != 0
                && CGEventSource::key_state(CGEventSourceStateID::HIDSystemState, code.into()))
            .then_some((code, symbol))
        }))
    }

    /// The system's key repeat, which the shortcut reader synthesizes the
    /// same way as on X11.
    pub fn repeat_timing(&self, code: u8) -> Option<(Duration, Duration)> {
        if is_modifier(code) {
            return None;
        }
        let delay = objc2_app_kit::NSEvent::keyRepeatDelay();
        let interval = objc2_app_kit::NSEvent::keyRepeatInterval();
        (delay.is_finite() && interval.is_finite() && interval > 0.0).then(|| {
            (
                Duration::from_secs_f64(delay.max(0.0)),
                Duration::from_secs_f64(interval),
            )
        })
    }
}

fn key_event(kind: CGEventType, event: &CGEvent) -> Option<KeyEvent> {
    let code = u8::try_from(CGEvent::integer_value_field(
        Some(event),
        CGEventField::KeyboardEventKeycode,
    ))
    .ok()?;
    let symbol = keysym(code);
    let pressed = match kind {
        CGEventType::KeyDown => true,
        CGEventType::KeyUp => false,
        // A modifier reports its new state only through the flags.
        CGEventType::FlagsChanged if is_modifier(code) => {
            CGEventSource::key_state(CGEventSourceStateID::HIDSystemState, code.into())
        }
        _ => return None,
    };
    Some(KeyEvent {
        device: KEYBOARD,
        code,
        symbol,
        pressed,
        repeated: kind == CGEventType::KeyDown
            && CGEvent::integer_value_field(Some(event), CGEventField::KeyboardEventAutorepeat)
                != 0,
    })
}

pub(in crate::app) struct Pointer {
    tap: Tap<PointerEvent>,
}

impl Pointer {
    pub fn connect() -> io::Result<Self> {
        request_access()?;
        let tap = Tap::start(
            mask(&[
                CGEventType::MouseMoved,
                CGEventType::LeftMouseDown,
                CGEventType::LeftMouseUp,
                CGEventType::LeftMouseDragged,
                CGEventType::RightMouseDown,
                CGEventType::RightMouseUp,
                CGEventType::RightMouseDragged,
                CGEventType::OtherMouseDown,
                CGEventType::OtherMouseUp,
                CGEventType::OtherMouseDragged,
                CGEventType::ScrollWheel,
            ]),
            pointer_event,
        )?;
        Ok(Self { tap })
    }

    pub async fn next(&mut self) -> io::Result<PointerEvent> {
        self.tap.next().await
    }
}

fn pointer_event(kind: CGEventType, event: &CGEvent) -> Option<PointerEvent> {
    let integer = |field| CGEvent::integer_value_field(Some(event), field);
    let double = |field| CGEvent::double_value_field(Some(event), field);
    let button = |pressed| {
        let name = match integer(CGEventField::MouseEventButtonNumber) {
            0 => "Left",
            1 => "Right",
            2 => "Middle",
            3 => "XButton1",
            4 => "XButton2",
            _ => return None,
        };
        Some(PointerEvent::Button(name, pressed))
    };
    match kind {
        CGEventType::LeftMouseDown | CGEventType::RightMouseDown | CGEventType::OtherMouseDown => {
            button(true)
        }
        CGEventType::LeftMouseUp | CGEventType::RightMouseUp | CGEventType::OtherMouseUp => {
            button(false)
        }
        CGEventType::ScrollWheel => {
            // Lines, positive away from the user and to the left, as X11
            // reports one wheel notch per line.
            let vertical = double(CGEventField::ScrollWheelEventFixedPtDeltaAxis1);
            let horizontal = double(CGEventField::ScrollWheelEventFixedPtDeltaAxis2);
            Some(PointerEvent::Motion {
                delta: [0.0; 2],
                wheel: [vertical, -horizontal],
            })
        }
        _ => Some(PointerEvent::Motion {
            delta: [
                double(CGEventField::MouseEventDeltaX),
                double(CGEventField::MouseEventDeltaY),
            ],
            wheel: [0.0; 2],
        }),
    }
}

fn is_modifier(code: u8) -> bool {
    matches!(code, 0x36..=0x3E)
}

/// The X keysym of a macOS virtual key code, after the US ANSI layout.
pub(in crate::app) fn keysym(code: u8) -> u32 {
    const LETTERS: [(u8, u8); 26] = [
        (0x00, b'a'),
        (0x0B, b'b'),
        (0x08, b'c'),
        (0x02, b'd'),
        (0x0E, b'e'),
        (0x03, b'f'),
        (0x05, b'g'),
        (0x04, b'h'),
        (0x22, b'i'),
        (0x26, b'j'),
        (0x28, b'k'),
        (0x25, b'l'),
        (0x2E, b'm'),
        (0x2D, b'n'),
        (0x1F, b'o'),
        (0x23, b'p'),
        (0x0C, b'q'),
        (0x0F, b'r'),
        (0x01, b's'),
        (0x11, b't'),
        (0x20, b'u'),
        (0x09, b'v'),
        (0x0D, b'w'),
        (0x07, b'x'),
        (0x10, b'y'),
        (0x06, b'z'),
    ];
    if let Some((_, letter)) = LETTERS.iter().find(|(key, _)| *key == code) {
        return u32::from(*letter);
    }
    match code {
        0x1D => u32::from(b'0'),
        0x12 => u32::from(b'1'),
        0x13 => u32::from(b'2'),
        0x14 => u32::from(b'3'),
        0x15 => u32::from(b'4'),
        0x17 => u32::from(b'5'),
        0x16 => u32::from(b'6'),
        0x1A => u32::from(b'7'),
        0x1C => u32::from(b'8'),
        0x19 => u32::from(b'9'),
        0x1B => u32::from(b'-'),
        0x18 => u32::from(b'='),
        0x21 => u32::from(b'['),
        0x1E => u32::from(b']'),
        0x2A => u32::from(b'\\'),
        0x29 => u32::from(b';'),
        0x27 => u32::from(b'\''),
        0x32 => u32::from(b'`'),
        0x2B => u32::from(b','),
        0x2F => u32::from(b'.'),
        0x2C => u32::from(b'/'),
        0x31 => u32::from(b' '),
        0x0A => 0x00a7, // section, the ISO key beside 1
        0x24 => 0xff0d, // Return
        0x30 => 0xff09, // Tab
        0x33 => 0xff08, // BackSpace
        0x35 => 0xff1b, // Escape
        0x75 => 0xffff, // Delete
        0x72 => 0xff63, // Insert, labelled Help
        0x73 => 0xff50, // Home
        0x77 => 0xff57, // End
        0x74 => 0xff55, // Prior
        0x79 => 0xff56, // Next
        0x7B => 0xff51, // Left
        0x7E => 0xff52, // Up
        0x7C => 0xff53, // Right
        0x7D => 0xff54, // Down
        0x38 => 0xffe1, // Shift_L
        0x3C => 0xffe2, // Shift_R
        0x3B => 0xffe3, // Control_L
        0x3E => 0xffe4, // Control_R
        0x39 => 0xffe5, // Caps_Lock
        0x3A => 0xffe9, // Alt_L, Option
        0x3D => 0xffea, // Alt_R
        0x37 => 0xffeb, // Super_L, Command
        0x36 => 0xffec, // Super_R
        0x7A => 0xffbe, // F1
        0x78 => 0xffbf,
        0x63 => 0xffc0,
        0x76 => 0xffc1,
        0x60 => 0xffc2,
        0x61 => 0xffc3,
        0x62 => 0xffc4,
        0x64 => 0xffc5,
        0x65 => 0xffc6,
        0x6D => 0xffc7,
        0x67 => 0xffc8,
        0x6F => 0xffc9, // F12
        0x69 => 0xffca,
        0x6B => 0xffcb,
        0x71 => 0xffcc,
        0x6A => 0xffcd,
        0x40 => 0xffce,
        0x4F => 0xffcf,
        0x50 => 0xffd0,
        0x5A => 0xffd1, // F20
        0x52 => 0xffb0, // KP_0
        0x53 => 0xffb1,
        0x54 => 0xffb2,
        0x55 => 0xffb3,
        0x56 => 0xffb4,
        0x57 => 0xffb5,
        0x58 => 0xffb6,
        0x59 => 0xffb7,
        0x5B => 0xffb8,
        0x5C => 0xffb9,     // KP_9
        0x41 => 0xffae,     // KP_Decimal
        0x43 => 0xffaa,     // KP_Multiply
        0x45 => 0xffab,     // KP_Add
        0x4E => 0xffad,     // KP_Subtract
        0x4B => 0xffaf,     // KP_Divide
        0x4C => 0xff8d,     // KP_Enter
        0x51 => 0xffbd,     // KP_Equal
        0x47 => 0xff7f,     // Num_Lock, labelled Clear
        0x48 => 0x1008ff13, // XF86AudioRaiseVolume
        0x49 => 0x1008ff11, // XF86AudioLowerVolume
        0x4A => 0x1008ff12, // XF86AudioMute
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_code_has_one_symbol() {
        let mut seen = std::collections::BTreeMap::new();
        for code in 0..128 {
            let symbol = keysym(code);
            if symbol != 0 {
                assert_eq!(seen.insert(symbol, code), None, "{symbol:#x}");
            }
        }
        assert_eq!(keysym(0x00), u32::from(b'a'));
        assert_eq!(keysym(0x37), 0xffeb);
    }
}
