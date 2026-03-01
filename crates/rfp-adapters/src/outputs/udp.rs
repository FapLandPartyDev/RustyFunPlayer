//! Native connected UDP transport. Each TCode frame occupies one datagram.

use std::{
    io,
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, UdpSocket},
    time::Duration,
};

use rfp_core::tcode::input::InputProcessor;

use crate::{
    inputs::{OutputSocket, Protocol, refuse_own_input},
    outputs::{
        output_resolver::OutputResolver,
        tcode_session::{SessionError, TCodeTransport},
        tcode_worker::FixedOutputState,
    },
};

const DATAGRAM_CAPACITY: usize = 65_535;
const RESOLVE_TIMEOUT: Duration = Duration::from_secs(5);

fn transient_socket_error(error: &io::Error) -> bool {
    // The original disables asynchronous ICMP reset delivery. The same Linux
    // notification may surface on receive or send, depending on its timing.
    matches!(
        error.kind(),
        io::ErrorKind::WouldBlock
            | io::ErrorKind::ConnectionRefused
            | io::ErrorKind::ConnectionReset
            | io::ErrorKind::Interrupted
    )
}

#[derive(Debug)]
pub struct UdpConnection(
    UdpSocket,
    /// Held so that the inputs ignore what this socket sends.
    #[expect(dead_code)]
    Option<OutputSocket>,
);

#[derive(Clone, Debug, Default)]
pub struct UdpOutputConnector {
    resolver: OutputResolver,
}

impl UdpOutputConnector {
    /// Resolve outside the pacing thread. The connected kernel socket accepts
    /// gesture datagrams only from the configured device address and port.
    pub async fn connect(&self, endpoint: &str) -> io::Result<UdpConnection> {
        if let Ok(address) = endpoint.parse() {
            return UdpConnection::open(address);
        }
        let mut addresses = tokio::time::timeout(
            RESOLVE_TIMEOUT,
            self.resolver.resolve(endpoint.to_owned(), "UDP"),
        )
        .await
        .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "UDP endpoint lookup timed out"))??;
        // The upstream UDP client defaults to IPv4 for a name with both
        // address families. Explicit IPv6 and IPv6-only names still work.
        addresses.sort_by_key(SocketAddr::is_ipv6);
        // A name that also leads to this process's own input is refused whole,
        // rather than played to its next address.
        for address in &addresses {
            refuse_own_input(Protocol::Udp, *address)?;
        }
        let mut error = io::Error::new(
            io::ErrorKind::AddrNotAvailable,
            "UDP endpoint has no address",
        );
        for remote in addresses {
            match UdpConnection::open(remote) {
                Ok(connection) => return Ok(connection),
                Err(failure) => error = failure,
            }
        }
        Err(error)
    }
}

impl UdpConnection {
    pub async fn connect(endpoint: &str) -> io::Result<Self> {
        UdpOutputConnector::default().connect(endpoint).await
    }
    fn open(remote: SocketAddr) -> io::Result<Self> {
        refuse_own_input(Protocol::Udp, remote)?;
        let local = match remote {
            SocketAddr::V4(_) => SocketAddr::from((Ipv4Addr::UNSPECIFIED, 0)),
            SocketAddr::V6(_) => SocketAddr::from((Ipv6Addr::UNSPECIFIED, 0)),
        };
        let socket = UdpSocket::bind(local)?;
        if remote.ip() == IpAddr::V4(Ipv4Addr::BROADCAST) {
            socket.set_broadcast(true)?;
        }
        socket.set_nonblocking(true)?;
        socket.connect(remote)?;
        let own = OutputSocket::register(Protocol::Udp, socket.local_addr());
        Ok(Self(socket, own))
    }
}

#[derive(Debug, thiserror::Error)]
pub(crate) enum UdpError {
    #[error("UDP socket I/O failed: {0}")]
    Io(#[from] io::Error),
    #[error("UDP input exceeded one datagram's worth of unterminated TCode")]
    UnterminatedInput,
}

pub(crate) struct UdpTransport {
    connection: UdpConnection,
    input: InputProcessor,
    bytes: Vec<u8>,
    pending_bytes: usize,
    replies: String,
}

impl UdpTransport {
    pub(crate) fn new(connection: UdpConnection) -> Self {
        Self {
            connection,
            input: InputProcessor::default(),
            bytes: vec![0; DATAGRAM_CAPACITY],
            pending_bytes: 0,
            replies: String::new(),
        }
    }

    /// `false` reports a transient loss the original ignores.
    fn send(&self, frame: &str) -> Result<bool, UdpError> {
        match self.connection.0.send(frame.as_bytes()) {
            Ok(count) if count == frame.len() => Ok(true),
            Ok(_) => {
                Err(io::Error::new(io::ErrorKind::WriteZero, "Incomplete UDP datagram").into())
            }
            Err(error) if transient_socket_error(&error) => Ok(false),
            Err(error) => Err(error.into()),
        }
    }
}

impl TCodeTransport for UdpTransport {
    type Error = UdpError;

    const SAMPLE_FAILED: &'static str = "UDP output sampling failed";
    const PREPARE_FAILED: &'static str = "UDP frame preparation failed";

    /// Handle at most one datagram per frame.
    fn receive<S: FixedOutputState>(
        &mut self,
        state: &S,
    ) -> Result<(), SessionError<Self, S::Error>> {
        let count = match self.connection.0.recv(&mut self.bytes) {
            Ok(count) => count,
            Err(error) if transient_socket_error(&error) => return Ok(()),
            Err(error) => return Err(SessionError::Transport(error.into())),
        };
        let bytes = &self.bytes[..count];
        self.pending_bytes = bytes
            .iter()
            .rposition(|&byte| byte == b'\n')
            .map_or(self.pending_bytes + count, |end| count - end - 1);
        if self.pending_bytes > DATAGRAM_CAPACITY {
            return Err(SessionError::Transport(UdpError::UnterminatedInput));
        }
        let text = String::from_utf8_lossy(bytes);
        if self.replies.len() < DATAGRAM_CAPACITY {
            self.replies.push_str(&text);
        }
        self.input
            .parse_with_integer(
                &text,
                |text| state.parse_input_integer(text),
                |gesture| state.publish(gesture),
            )
            .map_err(|error| SessionError::Input {
                context: "UDP input processing failed",
                error,
            })
    }

    fn replies(&self) -> bool {
        true
    }

    fn take_replies(&mut self, text: &mut String) {
        text.push_str(&self.replies);
        self.replies.clear();
    }

    fn send_fixed(&mut self, frame: &str) -> Result<bool, UdpError> {
        self.send(frame)
    }

    /// A successful datagram write supplies no receiver position or delivery
    /// receipt. Each move must be safe from an unknown origin.
    fn send_current(
        &mut self,
        frame: &str,
        is_current: impl Fn() -> bool,
    ) -> Result<bool, UdpError> {
        if !is_current() {
            return Ok(false);
        }
        self.send(frame)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use rfp_core::{axis::AxisId, tcode::TCode};

    use super::*;
    use crate::{outputs::tcode_session::TCodeSession, test_support::FixedState};

    /// A loopback peer and a session connected to it.
    fn session() -> Result<(UdpSocket, TCodeSession<UdpTransport>), Box<dyn std::error::Error>> {
        let peer = UdpSocket::bind("127.0.0.1:0")?;
        peer.set_read_timeout(Some(Duration::from_secs(5)))?;
        let connection = UdpConnection::open(peer.local_addr()?)?;
        let port = connection.0.local_addr()?.port();
        peer.connect(SocketAddr::from((Ipv4Addr::LOCALHOST, port)))?;
        let session = TCodeSession::new(
            UdpTransport::new(connection),
            [(AxisId::STROKE, 0.5)],
            TCode::new(4)?,
        )?;
        Ok((peer, session))
    }

    #[test]
    fn frames_are_single_datagrams_and_peer_input_is_published()
    -> Result<(), Box<dyn std::error::Error>> {
        let (peer, mut session) = session()?;
        let state = FixedState::new(0.8);
        assert_eq!(session.update(0.01, &state)?, 7);
        let mut datagram = [0; 64];
        let count = peer.recv(&mut datagram)?;
        assert_eq!(&datagram[..count], b"L07999\n");

        peer.send(b"#RESET:1\n")?;
        let deadline = Instant::now() + Duration::from_secs(5);
        while state.gestures.borrow().is_empty() && Instant::now() < deadline {
            session.update(0.01, &state)?;
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(*state.gestures.borrow(), ["RESET=true"]);
        Ok(())
    }

    /// Run fixed updates until the peer receives a non-motion line.
    fn expect_command(
        peer: &UdpSocket,
        session: &mut TCodeSession<UdpTransport>,
        state: &FixedState,
    ) -> Result<String, Box<dyn std::error::Error>> {
        peer.set_nonblocking(true)?;
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut datagram = [0; 64];
        while Instant::now() < deadline {
            session.update(0.01, state)?;
            match peer.recv(&mut datagram) {
                Ok(count) if !datagram.starts_with(b"L0") => {
                    return Ok(String::from_utf8_lossy(&datagram[..count]).into_owned());
                }
                Ok(_) => {}
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(1));
                }
                Err(error) => return Err(error.into()),
            }
        }
        Err("no device command arrived".into())
    }

    #[test]
    fn identify_waits_for_each_reply_and_pause_stops_the_device()
    -> Result<(), Box<dyn std::error::Error>> {
        use crate::outputs::tcode_device::DeviceRequest;
        use rfp_core::output::PolledMotion;

        let (peer, mut session) = session()?;
        let mut state = FixedState::new(0.5);
        state.stop_on_pause = true;
        session.negotiate();
        *state.request.borrow_mut() = Some(DeviceRequest::Identify);
        assert_eq!(session.motion(), None);
        assert_eq!(expect_command(&peer, &mut session, &state)?, "\nD1\n");
        assert_eq!(session.motion(), None);
        peer.send(b"TCode v0.4\r\n")?;
        // Identify repeats the version request before naming the device.
        assert_eq!(expect_command(&peer, &mut session, &state)?, "D1\n");
        assert_eq!(session.motion(), Some(PolledMotion::Eased));
        peer.send(b"TCode v0.4\r\n")?;
        assert_eq!(expect_command(&peer, &mut session, &state)?, "D0\n");
        peer.send(b"SR6 Beta1\r\n")?;
        assert_eq!(expect_command(&peer, &mut session, &state)?, "D2\n");
        peer.send(b"L0 0 9999 Stroke\r\nR0 1000 9000 Twist\r\n")?;
        // macOS delivers loopback datagrams asynchronously, so the listing
        // may still be in flight; a pause must not race it.
        let deadline = Instant::now() + Duration::from_secs(5);
        while state.device.borrow().ranges.len() < 2 && Instant::now() < deadline {
            session.update(0.01, &state)?;
            std::thread::sleep(Duration::from_millis(1));
        }
        state.playing.set(false);
        assert_eq!(expect_command(&peer, &mut session, &state)?, "DSTOP\n");
        let device = state.device.borrow().clone();
        assert_eq!(device.name.as_deref(), Some("SR6 Beta1"));
        assert!(device.is_v04());
        assert_eq!(device.ranges.len(), 2);
        Ok(())
    }

    #[test]
    fn input_failures_carry_the_udp_prefix() -> Result<(), Box<dyn std::error::Error>> {
        let (peer, mut session) = session()?;
        let mut state = FixedState::new(0.5);
        state.reject_integers = true;
        peer.send(b"#RESET:1\n")?;
        let deadline = Instant::now() + Duration::from_secs(5);
        let error = loop {
            match session.update(0.01, &state) {
                Err(error) => break error,
                Ok(_) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(1));
                }
                Ok(_) => return Err("the input was not processed".into()),
            }
        };
        assert_eq!(
            error.to_string(),
            "UDP input processing failed: input integer conversion failed: rejected"
        );
        Ok(())
    }
}
