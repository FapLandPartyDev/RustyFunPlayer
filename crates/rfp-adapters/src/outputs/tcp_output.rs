//! Native TCP output connection with bounded resolver admission.

use std::{
    io::{self, Read, Write},
    net::{SocketAddr, TcpStream},
    time::Duration,
};

use crate::{
    inputs::{OutputSocket, Protocol, refuse_own_input},
    outputs::output_resolver::OutputResolver,
};

/// Unread replies beyond this are dropped; a session reads them every tick.
const REPLY_CAPACITY: usize = 4096;

#[derive(Clone, Debug, Default)]
pub struct TcpOutputConnector {
    resolver: OutputResolver,
}

#[derive(Debug)]
pub struct TcpOutputConnection {
    stream: TcpStream,
    read_closed: bool,
    /// Device replies, such as a TCode version, kept for the session.
    replies: String,
    _own: Option<OutputSocket>,
}

impl TcpOutputConnector {
    pub async fn connect(
        &self,
        endpoint: String,
        timeout: Option<Duration>,
    ) -> io::Result<TcpOutputConnection> {
        let connect = self.connect_native(endpoint);
        let stream = if let Some(timeout) = timeout {
            tokio::time::timeout(timeout, connect).await.map_err(|_| {
                io::Error::new(io::ErrorKind::TimedOut, "TCP output connection timed out")
            })??
        } else {
            connect.await?
        };
        stream.set_nodelay(true)?;
        let own = OutputSocket::register(Protocol::Tcp, stream.local_addr());
        Ok(TcpOutputConnection {
            stream: stream.into_std()?,
            read_closed: false,
            replies: String::new(),
            _own: own,
        })
    }

    /// Connects to `endpoint`, refusing it when any of its addresses is one
    /// of this process's inputs.
    pub(crate) async fn connect_native(
        &self,
        endpoint: String,
    ) -> io::Result<tokio::net::TcpStream> {
        if let Ok(address) = endpoint.parse::<SocketAddr>() {
            refuse_own_input(Protocol::Tcp, address)?;
            return tokio::net::TcpStream::connect(address).await;
        }
        let addresses = self.resolver.resolve(endpoint, "TCP").await?;
        for address in &addresses {
            refuse_own_input(Protocol::Tcp, *address)?;
        }
        tokio::net::TcpStream::connect(addresses.as_slice()).await
    }
}

impl TcpOutputConnection {
    pub(crate) fn take_replies(&mut self, text: &mut String) {
        text.push_str(&self.replies);
        self.replies.clear();
    }

    pub(crate) fn check_peer(&mut self) -> io::Result<()> {
        // The TCP target has no input gestures. Consume one bounded batch per
        // tick until the peer shuts its write half, keeping device replies. A
        // receive-only peer may send FIN at once, so only a reset, hangup or
        // failed write ends it.
        if !self.read_closed {
            let mut incoming = [0; 256];
            match self.stream.read(&mut incoming) {
                Ok(0) => self.read_closed = true,
                Ok(count) => {
                    if self.replies.len() < REPLY_CAPACITY {
                        self.replies
                            .push_str(&String::from_utf8_lossy(&incoming[..count]));
                    }
                }
                Err(error)
                    if matches!(
                        error.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                    ) => {}
                Err(error) => return Err(error),
            }
        }
        #[cfg(unix)]
        {
            use rustix::event::{PollFd, PollFlags, Timespec, poll};

            // macOS reports hangup only for a requested filter; OUT matches
            // Linux, where HUP needs no request. IN would flag a half close.
            let mut fds = [PollFd::new(&self.stream, PollFlags::OUT)];
            let timeout = Timespec {
                tv_sec: 0,
                tv_nsec: 0,
            };
            match poll(&mut fds, Some(&timeout)) {
                Ok(_) if fds[0].revents().intersects(PollFlags::HUP | PollFlags::ERR) => {
                    return Err(self.stream.take_error()?.unwrap_or_else(|| {
                        io::Error::new(
                            io::ErrorKind::UnexpectedEof,
                            "TCP output peer closed the connection",
                        )
                    }));
                }
                Ok(_) | Err(rustix::io::Errno::INTR) => {}
                Err(error) => return Err(error.into()),
            }
        }
        Ok(())
    }

    pub(crate) fn try_write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.stream.write(bytes)
    }
}
