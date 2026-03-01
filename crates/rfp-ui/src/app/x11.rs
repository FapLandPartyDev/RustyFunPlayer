//! Window manager requests used by the X11 desktop.

pub(super) mod keyboard;
pub(super) mod pointer;
mod raw_events;

use gpui::Window;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use x11rb::{
    properties::WmSizeHints,
    protocol::xproto::{AtomEnum, ClientMessageEvent, ConnectionExt, EventMask, Gravity, PropMode},
    rust_connection::RustConnection,
    wrapper::ConnectionExt as _,
};

type RequestError = Box<dyn std::error::Error>;

pub(super) fn window_id(window: &Window) -> Option<u32> {
    match HasWindowHandle::window_handle(window).ok()?.as_raw() {
        RawWindowHandle::Xlib(handle) => u32::try_from(handle.window).ok(),
        RawWindowHandle::Xcb(handle) => Some(handle.window.get()),
        _ => None,
    }
}

pub(super) fn move_window(id: u32, x: i32, y: i32) -> Result<(), RequestError> {
    let window = ManagedWindow::connect(id)?;
    // Static gravity uses client coordinates. Specify x and y only, and
    // identify the request as coming from an application.
    let flags = u32::from(Gravity::STATIC) | (1 << 8) | (1 << 9) | (1 << 12);
    window.request(b"_NET_MOVERESIZE_WINDOW", [flags, x as u32, y as u32, 0, 0])
}

pub(super) fn keep_above(id: u32, enabled: bool) -> Result<(), RequestError> {
    let window = ManagedWindow::connect(id)?;
    let above = window.atom(b"_NET_WM_STATE_ABOVE")?;
    window.request(b"_NET_WM_STATE", [u32::from(enabled), above, 0, 1, 0])
}

pub(super) fn resize_policy(
    id: u32,
    width: i32,
    min_width: i32,
    enabled: bool,
) -> Result<(), RequestError> {
    const FUNCTIONS: u32 = 1 << 0;
    const ALL: u32 = 1 << 0;
    const MOVE: u32 = 1 << 2;
    const MINIMIZE: u32 = 1 << 3;
    const CLOSE: u32 = 1 << 5;

    let window = ManagedWindow::connect(id)?;
    let hint_property = window.atom(b"_MOTIF_WM_HINTS")?;
    let existing = window
        .connection
        .get_property(false, id, hint_property, hint_property, 0, 5)?
        .reply()?;
    let mut hints = [0; 5];
    if let Some(words) = existing.value32() {
        for (slot, value) in hints.iter_mut().zip(words) {
            *slot = value;
        }
    }
    hints[0] |= FUNCTIONS;
    hints[1] = if enabled {
        ALL
    } else {
        MOVE | MINIMIZE | CLOSE
    };
    window
        .connection
        .change_property32(PropMode::REPLACE, id, hint_property, hint_property, &hints)?
        .check()?;

    let mut dimensions = WmSizeHints::get_normal_hints(&window.connection, id)?
        .reply()?
        .unwrap_or_default();
    dimensions.min_size = Some((
        if enabled { min_width } else { width },
        dimensions.min_size.map_or(300, |(_, height)| height),
    ));
    dimensions.max_size = if enabled {
        dimensions
            .max_size
            .and_then(|(_, height)| (height != i32::MAX).then_some((i32::MAX, height)))
    } else {
        Some((
            width,
            dimensions.max_size.map_or(i32::MAX, |(_, height)| height),
        ))
    };
    dimensions
        .set_normal_hints(&window.connection, id)?
        .check()?;
    Ok(())
}

pub(super) fn set_transient_parent(dialog: u32, parent: u32) -> Result<(), RequestError> {
    let (connection, _) = x11rb::connect(None)?;
    connection
        .change_property32(
            PropMode::REPLACE,
            dialog,
            AtomEnum::WM_TRANSIENT_FOR,
            AtomEnum::WINDOW,
            &[parent],
        )?
        .check()?;
    Ok(())
}

pub(super) fn focus_popup(id: u32) -> Result<(), RequestError> {
    let (connection, _) = x11rb::connect(None)?;
    connection
        .set_input_focus(
            x11rb::protocol::xproto::InputFocus::PARENT,
            id,
            x11rb::CURRENT_TIME,
        )?
        .check()?;
    Ok(())
}

pub(super) fn focused_pointer(id: u32) -> Result<Option<(i16, i16)>, RequestError> {
    let (connection, _) = x11rb::connect(None)?;
    if connection.get_input_focus()?.reply()?.focus != id {
        return Ok(None);
    }
    let cursor = connection.query_pointer(id)?.reply()?;
    Ok(cursor.same_screen.then_some((cursor.win_x, cursor.win_y)))
}

struct ManagedWindow {
    connection: RustConnection,
    id: u32,
    root: u32,
}

impl ManagedWindow {
    fn connect(id: u32) -> Result<Self, RequestError> {
        let (connection, _) = x11rb::connect(None)?;
        let root = connection.get_geometry(id)?.reply()?.root;
        Ok(Self {
            connection,
            id,
            root,
        })
    }

    fn atom(&self, name: &[u8]) -> Result<u32, RequestError> {
        Ok(self.connection.intern_atom(false, name)?.reply()?.atom)
    }

    fn request(&self, name: &[u8], data: [u32; 5]) -> Result<(), RequestError> {
        let event = ClientMessageEvent::new(32, self.id, self.atom(name)?, data);
        self.connection
            .send_event(
                false,
                self.root,
                EventMask::SUBSTRUCTURE_NOTIFY | EventMask::SUBSTRUCTURE_REDIRECT,
                event,
            )?
            .check()?;
        Ok(())
    }
}
