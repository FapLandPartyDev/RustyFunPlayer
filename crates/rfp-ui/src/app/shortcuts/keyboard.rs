#[cfg(target_os = "linux")]
use std::cell::RefCell;
use std::{
    collections::{BTreeMap, BTreeSet},
    future::pending,
    io,
    time::{Duration, Instant},
};

#[cfg(target_os = "linux")]
use gpui::Window;
#[cfg(target_os = "linux")]
use gpui_linux::{FocusedKeyboardEvent, FocusedKeyboardObserver, observe_focused_wayland_keyboard};
#[cfg(target_os = "linux")]
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use tokio::{runtime::Handle, sync::watch};
use tokio_util::task::AbortOnDropHandle;

#[cfg(target_os = "macos")]
use super::super::macos::input::{KeyEvent, Keyboard, KeyboardEvent};
#[cfg(target_os = "linux")]
use super::super::x11::keyboard::{KeyEvent, Keyboard, KeyboardEvent};
use super::{GestureValue, InputGesture, InputOwner, ShortcutInput};

type Chord = BTreeSet<u32>;
const UNKNOWN_DEVICE: u16 = 0;

#[derive(Debug, Default)]
pub(super) struct Chords {
    pressed: BTreeMap<(u16, u32), u32>,
    active: BTreeSet<Chord>,
}

impl Chords {
    fn with_held_keys(keys: impl Iterator<Item = (u32, u32)>) -> Self {
        Self {
            pressed: keys
                .map(|(code, symbol)| ((UNKNOWN_DEVICE, code), symbol))
                .collect(),
            active: BTreeSet::new(),
        }
    }

    fn receive(&mut self, event: impl Into<ChordKey>, mut emit: impl FnMut(&Chord, bool)) {
        let event = event.into();
        if event.pressed && event.symbol == 0 {
            return;
        }
        let key = (event.device, event.code);
        // QueryKeymap reports the held keys without their device IDs. Transfer
        // that state to the originating device on the next event for the key.
        let inherited = self.pressed.remove(&(UNKNOWN_DEVICE, event.code));
        if event.pressed {
            let symbol = self.pressed.entry(key).or_insert(event.symbol);
            if *symbol != event.symbol {
                return;
            }
            let chord = self.pressed.values().copied().collect::<Chord>();
            let invoke = if event.repeated {
                self.active.contains(&chord)
            } else {
                self.active.insert(chord.clone())
            };
            if invoke {
                emit(&chord, true);
            }
        } else if let Some(symbol) = self.pressed.remove(&key).or(inherited)
            && !self.pressed.values().any(|&held| held == symbol)
        {
            // Releasing a member ends each active chord it participated in.
            // Keys still physically held can participate in the next chord.
            self.active.retain(|chord| {
                if chord.contains(&symbol) {
                    emit(chord, false);
                    false
                } else {
                    true
                }
            });
        }
    }
}

#[derive(Clone, Copy)]
struct ChordKey {
    device: u16,
    code: u32,
    symbol: u32,
    pressed: bool,
    repeated: bool,
}

impl From<KeyEvent> for ChordKey {
    fn from(event: KeyEvent) -> Self {
        Self {
            device: event.device,
            code: u32::from(event.code),
            symbol: event.symbol,
            pressed: event.pressed,
            repeated: event.repeated,
        }
    }
}

fn chord_name(chord: &Chord) -> String {
    chord
        .iter()
        .map(u32::to_string)
        .collect::<Vec<_>>()
        .join(",")
}

#[cfg(target_os = "linux")]
pub(super) fn observe_wayland(
    input: &ShortcutInput,
    window: &Window,
) -> Option<FocusedKeyboardObserver> {
    let native = HasWindowHandle::window_handle(window).ok()?;
    if !matches!(native.as_raw(), RawWindowHandle::Wayland(_)) {
        return None;
    }
    let state = RefCell::new(FocusedKeyboard {
        input: input.clone(),
        epoch: None,
        held: BTreeMap::new(),
        chords: Chords::default(),
    });
    Some(observe_focused_wayland_keyboard(move |event| {
        state.borrow_mut().receive(event)
    }))
}

#[cfg(target_os = "linux")]
struct FocusedKeyboard {
    input: ShortcutInput,
    epoch: Option<u64>,
    held: BTreeMap<u32, u32>,
    chords: Chords,
}

#[cfg(target_os = "linux")]
impl FocusedKeyboard {
    fn receive(&mut self, event: FocusedKeyboardEvent) {
        let epoch = *self.input.keyboard_activity.borrow();
        if self.epoch != epoch {
            self.epoch = epoch;
            self.chords =
                Chords::with_held_keys(self.held.iter().map(|(&code, &symbol)| (code, symbol)));
        }
        let publish = |name, value| {
            if let Some(editor_generation) = epoch {
                let _ = self.input.events.send(InputGesture {
                    owner: InputOwner::Keyboard,
                    name,
                    value,
                    received_at: Instant::now(),
                    editor_generation,
                });
            }
        };
        match event {
            FocusedKeyboardEvent::Enter(keys) => {
                self.held = keys
                    .into_iter()
                    .filter(|(_, symbol)| *symbol != 0)
                    .collect();
                self.chords =
                    Chords::with_held_keys(self.held.iter().map(|(&code, &symbol)| (code, symbol)));
            }
            FocusedKeyboardEvent::Leave => {
                self.held.clear();
                self.chords = Chords::default();
                publish(String::new(), GestureValue::SourceDisconnected);
            }
            FocusedKeyboardEvent::Key {
                code,
                symbol,
                pressed,
                repeated,
            } => {
                if !repeated {
                    if pressed && symbol != 0 {
                        self.held.insert(code, symbol);
                    } else if !pressed {
                        self.held.remove(&code);
                    }
                }
                if epoch.is_some() {
                    self.chords.receive(
                        ChordKey {
                            device: 1,
                            code,
                            symbol,
                            pressed,
                            repeated,
                        },
                        |chord, pressed| {
                            publish(chord_name(chord), GestureValue::Button(pressed));
                        },
                    );
                }
            }
        }
    }
}

pub(super) fn monitor(input: &ShortcutInput, runtime: &Handle) -> AbortOnDropHandle<()> {
    let mut activity = input.keyboard_activity.subscribe();
    let events = input.events.clone();
    AbortOnDropHandle::new(runtime.spawn(async move {
        loop {
            let epoch = match activity.wait_for(Option::is_some).await {
                Ok(active) => active.expect("watch condition selected an active epoch"),
                Err(_) => return,
            };
            let publish = |name, value| {
                let _ = events.send(InputGesture {
                    owner: InputOwner::Keyboard,
                    name,
                    value,
                    received_at: Instant::now(),
                    editor_generation: epoch,
                });
            };
            if let Err(error) = observe(&mut activity, |chord, pressed| {
                publish(chord_name(chord), GestureValue::Button(pressed));
            })
            .await
            {
                publish(String::new(), GestureValue::SourceDisconnected);
                eprintln!("Cannot read desktop keyboard shortcuts: {error}");
                if activity.changed().await.is_err() {
                    return;
                }
            }
        }
    }))
}

struct Repeat {
    key: KeyEvent,
    interval: Duration,
    next: Instant,
}

impl Repeat {
    fn start(keyboard: &Keyboard, key: KeyEvent) -> Option<Self> {
        let (delay, interval) = keyboard.repeat_timing(key.code)?;
        Some(Self {
            key: KeyEvent {
                repeated: true,
                ..key
            },
            interval,
            next: Instant::now() + delay,
        })
    }
}

async fn repeat_deadline(repeat: Option<&Repeat>) {
    match repeat {
        Some(repeat) => tokio::time::sleep_until(repeat.next.into()).await,
        None => pending().await,
    }
}

async fn observe(
    activity: &mut watch::Receiver<Option<u64>>,
    mut publish: impl FnMut(&Chord, bool),
) -> io::Result<()> {
    let mut keyboard = Keyboard::connect()?;
    let mut chords = Chords::with_held_keys(
        keyboard
            .held_keys()?
            .map(|(code, symbol)| (u32::from(code), symbol)),
    );
    let mut repeat: Option<Repeat> = None;
    loop {
        tokio::select! {
            biased;
            _ = activity.changed() => return Ok(()),
            event = keyboard.next() => match event? {
                KeyboardEvent::Key(key) if key.repeated => {}
                KeyboardEvent::Key(key) => {
                    if key.pressed {
                        if let Some(next) = Repeat::start(&keyboard, key) {
                            repeat = Some(next);
                        }
                    } else if repeat.as_ref().is_some_and(|active| {
                        (active.key.device, active.key.code) == (key.device, key.code)
                    }) {
                        repeat = None;
                    }
                    chords.receive(key, &mut publish);
                }
                KeyboardEvent::RepeatChanged => {
                    repeat = repeat.and_then(|active| Repeat::start(&keyboard, active.key));
                }
            },
            _ = repeat_deadline(repeat.as_ref()) => {
                if let Some(active) = repeat.as_mut() {
                    // Raw XI2 events omit the server's synthesized repeats.
                    chords.receive(active.key, &mut publish);
                    active.next = Instant::now() + active.interval;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn held_modifier_can_activate_successive_chords() {
        let mut chords = Chords::default();
        let mut changes = Vec::new();
        for (code, symbol, pressed) in [
            (37, 0xffe3, true),
            (38, u32::from(b'a'), true),
            (38, u32::from(b'a'), false),
            (56, u32::from(b'b'), true),
            (37, 0xffe3, false),
            (56, u32::from(b'b'), false),
        ] {
            chords.receive(
                KeyEvent {
                    device: 1,
                    code,
                    symbol,
                    pressed,
                    repeated: false,
                },
                |chord, pressed| changes.push((chord.clone(), pressed)),
            );
        }
        let control: Chord = [0xffe3].into();
        let control_a: Chord = [u32::from(b'a'), 0xffe3].into();
        let control_b: Chord = [u32::from(b'b'), 0xffe3].into();
        assert_eq!(
            changes,
            [
                (control.clone(), true),
                (control_a.clone(), true),
                (control_a, false),
                (control_b.clone(), true),
                (control_b, false),
                (control, false),
            ]
        );
    }

    #[test]
    fn seeded_modifiers_contribute_without_firing_a_bare_chord() {
        let control = 0xffe3;
        let letter = u32::from(b'a');
        let mut chords = Chords::with_held_keys([(37, control)].into_iter());
        let mut changes = Vec::new();
        for (code, symbol, pressed, repeated) in [
            (37, control, true, true),
            (38, letter, true, false),
            (37, control, false, false),
            (38, letter, false, false),
            (38, letter, true, false),
        ] {
            chords.receive(
                KeyEvent {
                    device: 4,
                    code,
                    symbol,
                    pressed,
                    repeated,
                },
                |chord, pressed| changes.push((chord.clone(), pressed)),
            );
        }
        let modified: Chord = [letter, control].into();
        let bare: Chord = [letter].into();
        assert_eq!(
            changes,
            [(modified.clone(), true), (modified, false), (bare, true)]
        );
    }
}
