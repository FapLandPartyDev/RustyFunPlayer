use std::{io, time::Duration};

use x11rb::{
    connection::Connection,
    protocol::{
        Event,
        xinput::{self, XIEventMask},
        xkb::{self, ConnectionExt as _},
        xproto::{ConnectionExt as _, Mapping},
    },
    rust_connection::RustConnection,
};

use super::raw_events::{ALL_MASTER_DEVICES, RawEvents};

const CORE_KEYBOARD: xkb::DeviceSpec = 256;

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
    RepeatChanged,
}

pub(in crate::app) struct Keyboard {
    events: RawEvents,
    symbols: [u32; 256],
    repeat: Option<xkb::GetControlsReply>,
}

impl Keyboard {
    pub fn connect() -> io::Result<Self> {
        let connection = RawEvents::connect(&[xinput::EventMask {
            deviceid: ALL_MASTER_DEVICES,
            mask: vec![XIEventMask::RAW_KEY_PRESS | XIEventMask::RAW_KEY_RELEASE],
        }])?;
        let symbols = key_symbols(&connection)?;
        let repeat = register_repeat_changes(&connection)?;
        Ok(Self {
            events: RawEvents::new(connection)?,
            symbols,
            repeat,
        })
    }

    pub async fn next(&mut self) -> io::Result<KeyboardEvent> {
        loop {
            let (raw, pressed) = match self.events.next().await? {
                Event::XinputRawKeyPress(event) => (event, true),
                Event::XinputRawKeyRelease(event) => (event, false),
                Event::MappingNotify(event) if event.request == Mapping::KEYBOARD => {
                    self.symbols = key_symbols(self.events.connection())?;
                    continue;
                }
                Event::XkbControlsNotify(_) => {
                    self.repeat = Some(repeat_controls(self.events.connection())?);
                    return Ok(KeyboardEvent::RepeatChanged);
                }
                _ => continue,
            };
            let Ok(code) = u8::try_from(raw.detail) else {
                continue;
            };
            return Ok(KeyboardEvent::Key(KeyEvent {
                device: raw.sourceid,
                code,
                symbol: self.symbols[usize::from(code)],
                pressed,
                repeated: raw.flags.contains(xinput::KeyEventFlags::KEY_REPEAT),
            }));
        }
    }

    pub fn held_keys(&self) -> io::Result<impl Iterator<Item = (u8, u32)> + '_> {
        let keys = self
            .events
            .connection()
            .query_keymap()
            .map_err(io::Error::other)?
            .reply()
            .map_err(io::Error::other)?
            .keys;
        Ok((0_u8..=255).filter_map(move |code| {
            let index = usize::from(code);
            let symbol = self.symbols[index];
            (symbol != 0 && keys[index / 8] & (1 << (index % 8)) != 0).then_some((code, symbol))
        }))
    }

    pub fn repeat_timing(&self, code: u8) -> Option<(Duration, Duration)> {
        let controls = self.repeat.as_ref()?;
        let index = usize::from(code);
        if !controls
            .enabled_controls
            .contains(xkb::BoolCtrl::REPEAT_KEYS)
            || controls.per_key_repeat[index / 8] & (1 << (index % 8)) == 0
            || controls.repeat_interval == 0
        {
            return None;
        }
        Some((
            Duration::from_millis(u64::from(controls.repeat_delay)),
            Duration::from_millis(u64::from(controls.repeat_interval)),
        ))
    }
}

fn register_repeat_changes(
    connection: &RustConnection,
) -> io::Result<Option<xkb::GetControlsReply>> {
    let available = connection
        .query_extension(xkb::X11_EXTENSION_NAME.as_bytes())
        .map_err(io::Error::other)?
        .reply()
        .map_err(io::Error::other)?
        .present;
    if !available
        || !connection
            .xkb_use_extension(1, 0)
            .map_err(io::Error::other)?
            .reply()
            .map_err(io::Error::other)?
            .supported
    {
        return Ok(None);
    }
    connection
        .xkb_select_events(
            CORE_KEYBOARD,
            xkb::EventType::default(),
            xkb::EventType::CONTROLS_NOTIFY,
            xkb::MapPart::default(),
            xkb::MapPart::default(),
            &xkb::SelectEventsAux::default(),
        )
        .map_err(io::Error::other)?
        .check()
        .map_err(io::Error::other)?;
    repeat_controls(connection).map(Some)
}

fn repeat_controls(connection: &RustConnection) -> io::Result<xkb::GetControlsReply> {
    connection
        .xkb_get_controls(CORE_KEYBOARD)
        .map_err(io::Error::other)?
        .reply()
        .map_err(io::Error::other)
}

fn key_symbols(connection: &RustConnection) -> io::Result<[u32; 256]> {
    let setup = connection.setup();
    let request = connection
        .get_keyboard_mapping(setup.min_keycode, setup.max_keycode - setup.min_keycode + 1)
        .map_err(io::Error::other)?;
    let reply = request.reply().map_err(io::Error::other)?;
    let columns = usize::from(reply.keysyms_per_keycode);
    if columns == 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "empty keyboard mapping",
        ));
    }
    let mut symbols = [0; 256];
    let minimum = usize::from(setup.min_keycode);
    let maximum = usize::from(setup.max_keycode);
    for (key, row) in symbols[minimum..=maximum]
        .iter_mut()
        .zip(reply.keysyms.chunks_exact(columns))
    {
        *key = row[0];
    }
    Ok(symbols)
}
