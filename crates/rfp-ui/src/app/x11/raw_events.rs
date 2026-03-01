use std::{
    io,
    os::fd::{AsFd, BorrowedFd},
};

use async_io::Async;
use x11rb::{
    connection::Connection,
    protocol::{Event, xinput},
    rust_connection::RustConnection,
};

pub(super) const ALL_DEVICES: xinput::DeviceId = 0;
pub(super) const ALL_MASTER_DEVICES: xinput::DeviceId = 1;

pub(super) struct RawEvents(Async<XConnection>);

struct XConnection(RustConnection);

impl AsFd for XConnection {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.0.stream().as_fd()
    }
}

impl RawEvents {
    pub fn connect(masks: &[xinput::EventMask]) -> io::Result<RustConnection> {
        use xinput::ConnectionExt as _;

        let (connection, screen) = x11rb::connect(None).map_err(io::Error::other)?;
        let version = connection
            .xinput_xi_query_version(2, 1)
            .map_err(io::Error::other)?
            .reply()
            .map_err(io::Error::other)?;
        if (version.major_version, version.minor_version) < (2, 1) {
            return Err(io::Error::new(io::ErrorKind::Unsupported, "XInput 2.1"));
        }
        connection
            .xinput_xi_select_events(connection.setup().roots[screen].root, masks)
            .map_err(io::Error::other)?
            .check()
            .map_err(io::Error::other)?;
        Ok(connection)
    }

    pub fn new(connection: RustConnection) -> io::Result<Self> {
        Async::new_nonblocking(XConnection(connection)).map(Self)
    }

    pub fn connection(&self) -> &RustConnection {
        &self.0.get_ref().0
    }

    pub async fn next(&self) -> io::Result<Event> {
        self.0
            .read_with(|connection| {
                // Read events already buffered by x11rb before waiting for the socket.
                connection
                    .0
                    .poll_for_event()
                    .map_err(io::Error::other)?
                    .ok_or_else(|| io::ErrorKind::WouldBlock.into())
            })
            .await
    }
}
