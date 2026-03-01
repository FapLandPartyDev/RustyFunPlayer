//! Non-blocking transports that carry TCode bytes into the emulated firmware:
//! a pseudo-terminal, TCP, UDP, WebSocket and Unix stream sockets, all driven
//! from one `poll()` call in the emulator loop.

mod websocket;

use std::{
    collections::{BTreeMap, HashMap},
    fs::File,
    io::{self, Read, Write},
    net::{SocketAddr, TcpListener, TcpStream, ToSocketAddrs, UdpSocket},
    os::{
        fd::{AsFd, OwnedFd},
        unix::{
            fs::{FileTypeExt, symlink},
            net::{UnixListener, UnixStream},
        },
    },
    path::{Path, PathBuf},
    time::Instant,
};

use rustix::{
    event::{PollFd, PollFlags, Timespec},
    fs::{Mode, OFlags},
    pty::OpenptFlags,
    termios::OptionalActions,
};

use crate::report::json_string;

const READ_CHUNK: usize = 64 * 1024;
/// Pending replies kept per connection.
const OUTPUT_LIMIT: usize = 1 << 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Pty,
    Tcp,
    Udp,
    Ws,
    Unix,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Pty => "pty",
            Self::Tcp => "tcp",
            Self::Udp => "udp",
            Self::Ws => "ws",
            Self::Unix => "unix",
        }
    }
}

/// One input origin: the PTY, a stream connection or a UDP peer address.
#[derive(Clone, Debug)]
pub struct Source {
    pub id: u64,
    pub kind: Kind,
    pub peer: String,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Counters {
    pub rx_bytes: u64,
    pub tx_bytes: u64,
    pub connections: u64,
    pub dropped_tx_bytes: u64,
}

#[derive(Debug)]
enum Socket {
    Stream(TcpListener),
    Udp(UdpSocket),
    Unix(UnixListener),
}

#[derive(Debug)]
struct Listener {
    kind: Kind,
    socket: Option<Socket>,
    bound: String,
    udp_peers: HashMap<SocketAddr, u64>,
}

#[derive(Debug)]
enum Stream {
    Pty(File),
    Tcp(TcpStream),
    Unix(UnixStream),
    /// A UDP peer of the listener at this index.
    Udp(usize, SocketAddr),
}

impl Stream {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        match self {
            Self::Pty(file) => file.read(buffer),
            Self::Tcp(stream) => stream.read(buffer),
            Self::Unix(stream) => stream.read(buffer),
            Self::Udp(..) => Err(io::ErrorKind::Unsupported.into()),
        }
    }

    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        match self {
            Self::Pty(file) => file.write(bytes),
            Self::Tcp(stream) => stream.write(bytes),
            Self::Unix(stream) => stream.write(bytes),
            Self::Udp(..) => Err(io::ErrorKind::Unsupported.into()),
        }
    }
}

#[derive(Debug, Default)]
struct WebSocketState {
    handshaken: bool,
    input: Vec<u8>,
    fragment: Vec<u8>,
    fragment_opcode: Option<u8>,
}

#[derive(Debug)]
struct Connection {
    source: Source,
    stream: Stream,
    out: Vec<u8>,
    readable: bool,
    writable: bool,
    /// Close once `out` drains.
    closing: bool,
    dead: bool,
    ws: Option<WebSocketState>,
}

impl Connection {
    fn new(kind: Kind, peer: String, stream: Stream) -> Self {
        Self {
            source: Source { id: 0, kind, peer },
            stream,
            out: Vec::new(),
            readable: true,
            writable: true,
            closing: false,
            dead: false,
            ws: (kind == Kind::Ws).then(WebSocketState::default),
        }
    }
}

/// All open transports.
#[derive(Debug)]
pub struct Hub {
    listeners: Vec<Listener>,
    connections: Vec<Connection>,
    totals: BTreeMap<Kind, Counters>,
    next_id: u64,
    pty_slave: Option<OwnedFd>,
    pty_link: Option<PathBuf>,
    unix_path: Option<PathBuf>,
    last_exclusive_reset: Option<Instant>,
}

fn bind_error(endpoint: &str, error: io::Error) -> io::Error {
    io::Error::new(error.kind(), format!("Cannot bind {endpoint}: {error}"))
}

/// Resolve HOST:PORT ("[v6]:port"; an empty host means any address).
fn resolve(endpoint: &str) -> io::Result<Vec<SocketAddr>> {
    let (host, port) = endpoint.rsplit_once(':').ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("Expected HOST:PORT, got {endpoint}"),
        )
    })?;
    let host = host
        .strip_prefix('[')
        .and_then(|host| host.strip_suffix(']'))
        .unwrap_or(host);
    let host = if host.is_empty() { "0.0.0.0" } else { host };
    let port: u16 = port.parse().map_err(|_| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("Invalid port in {endpoint}"),
        )
    })?;
    Ok((host, port).to_socket_addrs()?.collect())
}

fn address_text(address: &SocketAddr) -> String {
    address.to_string()
}

impl Default for Hub {
    fn default() -> Self {
        Self::new()
    }
}

impl Hub {
    pub fn new() -> Self {
        Self {
            listeners: Vec::new(),
            connections: Vec::new(),
            totals: BTreeMap::new(),
            next_id: 1,
            pty_slave: None,
            pty_link: None,
            unix_path: None,
            last_exclusive_reset: None,
        }
    }

    fn add(&mut self, mut connection: Connection) -> u64 {
        connection.source.id = self.next_id;
        self.next_id += 1;
        self.totals
            .entry(connection.source.kind)
            .or_default()
            .connections += 1;
        let id = connection.source.id;
        self.connections.push(connection);
        id
    }

    pub fn counters(&self) -> &BTreeMap<Kind, Counters> {
        &self.totals
    }

    pub fn source(&self, id: u64) -> Option<&Source> {
        self.connections
            .iter()
            .find(|connection| connection.source.id == id && !connection.dead)
            .map(|connection| &connection.source)
    }

    /// Create a raw pseudo-terminal and symlink it at `link`.
    pub fn open_pty(&mut self, link: &Path) -> io::Result<()> {
        let master =
            rustix::pty::openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY | OpenptFlags::CLOEXEC)?;
        rustix::pty::grantpt(&master)?;
        rustix::pty::unlockpt(&master)?;
        rustix::io::ioctl_fionbio(&master, true)?;
        let device = rustix::pty::ptsname(&master, Vec::new())?;
        let device = PathBuf::from(device.to_string_lossy().into_owned());
        // Hold the slave open so the master never reports EIO/HUP between app
        // sessions, and start it in raw mode like a USB-UART bridge.
        let slave = rustix::fs::open(
            &device,
            OFlags::RDWR | OFlags::NOCTTY | OFlags::CLOEXEC,
            Mode::empty(),
        )?;
        if let Ok(mut mode) = rustix::termios::tcgetattr(&slave) {
            mode.make_raw();
            mode.set_speed(115_200)?;
            rustix::termios::tcsetattr(&slave, OptionalActions::Now, &mode)?;
        }
        if let Ok(existing) = std::fs::symlink_metadata(link) {
            if !existing.file_type().is_symlink() {
                return Err(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    format!("{} exists and is not a symlink", link.display()),
                ));
            }
            std::fs::remove_file(link)?;
        }
        symlink(&device, link)?;
        self.pty_link = Some(link.to_owned());
        self.pty_slave = Some(slave);
        let peer = device.display().to_string();
        self.add(Connection::new(
            Kind::Pty,
            peer.clone(),
            Stream::Pty(File::from(master)),
        ));
        self.listeners.push(Listener {
            kind: Kind::Pty,
            socket: None,
            bound: format!("{} -> {peer}", link.display()),
            udp_peers: HashMap::new(),
        });
        Ok(())
    }

    fn listen_stream(&mut self, kind: Kind, endpoint: &str) -> io::Result<()> {
        let listener = TcpListener::bind(resolve(endpoint)?.as_slice())
            .map_err(|error| bind_error(endpoint, error))?;
        listener.set_nonblocking(true)?;
        let bound = address_text(&listener.local_addr()?);
        self.listeners.push(Listener {
            kind,
            socket: Some(Socket::Stream(listener)),
            bound,
            udp_peers: HashMap::new(),
        });
        self.totals.entry(kind).or_default();
        Ok(())
    }

    pub fn listen_tcp(&mut self, endpoint: &str) -> io::Result<()> {
        self.listen_stream(Kind::Tcp, endpoint)
    }

    pub fn listen_ws(&mut self, endpoint: &str) -> io::Result<()> {
        self.listen_stream(Kind::Ws, endpoint)
    }

    pub fn listen_udp(&mut self, endpoint: &str) -> io::Result<()> {
        let socket = UdpSocket::bind(resolve(endpoint)?.as_slice())
            .map_err(|error| bind_error(endpoint, error))?;
        socket.set_nonblocking(true)?;
        let bound = address_text(&socket.local_addr()?);
        self.listeners.push(Listener {
            kind: Kind::Udp,
            socket: Some(Socket::Udp(socket)),
            bound,
            udp_peers: HashMap::new(),
        });
        self.totals.entry(Kind::Udp).or_default();
        Ok(())
    }

    pub fn listen_unix(&mut self, path: &Path) -> io::Result<()> {
        if let Ok(existing) = std::fs::symlink_metadata(path) {
            if !existing.file_type().is_socket() {
                return Err(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    format!("{} exists and is not a socket", path.display()),
                ));
            }
            std::fs::remove_file(path)?;
        }
        let listener = UnixListener::bind(path).map_err(|error| {
            io::Error::new(
                error.kind(),
                format!("Cannot listen on {}: {error}", path.display()),
            )
        })?;
        listener.set_nonblocking(true)?;
        self.unix_path = Some(path.to_owned());
        self.listeners.push(Listener {
            kind: Kind::Unix,
            socket: Some(Socket::Unix(listener)),
            bound: path.display().to_string(),
            udp_peers: HashMap::new(),
        });
        self.totals.entry(Kind::Unix).or_default();
        Ok(())
    }

    /// Bound endpoints as JSON object members, e.g. `"tcp":"127.0.0.1:5000"`.
    /// The kind and bound port of each network listener.
    pub fn ports(&self) -> Vec<(Kind, u16)> {
        self.listeners
            .iter()
            .filter_map(|listener| {
                let address: std::net::SocketAddr = listener.bound.parse().ok()?;
                Some((listener.kind, address.port()))
            })
            .collect()
    }

    pub fn describe(&self) -> String {
        self.listeners
            .iter()
            .map(|listener| {
                let value = if listener.kind == Kind::Ws {
                    format!("ws://{}/", listener.bound)
                } else {
                    listener.bound.clone()
                };
                format!(
                    "{}:{}",
                    json_string(listener.kind.name()),
                    json_string(&value)
                )
            })
            .collect::<Vec<_>>()
            .join(",")
    }

    /// Wait up to `timeout` for I/O, then deliver received bytes in arrival order.
    pub fn poll(&mut self, timeout: &Timespec, receive: &mut dyn FnMut(&Source, &[u8])) {
        // Clear any exclusive-open flag a previous app session left on the
        // shared PTY (serialport sets TIOCEXCL); the held slave keeps it alive.
        if let Some(slave) = &self.pty_slave
            && self
                .last_exclusive_reset
                .is_none_or(|last| last.elapsed().as_secs() >= 1)
        {
            let _ = rustix::termios::ioctl_tiocnxcl(slave);
            self.last_exclusive_reset = Some(Instant::now());
        }

        // Each poll slot refers to a listener or a connection by index.
        let mut targets = Vec::new();
        let mut fds = Vec::new();
        for (index, listener) in self.listeners.iter().enumerate() {
            let fd = match &listener.socket {
                Some(Socket::Stream(socket)) => socket.as_fd(),
                Some(Socket::Udp(socket)) => socket.as_fd(),
                Some(Socket::Unix(socket)) => socket.as_fd(),
                None => continue,
            };
            fds.push(PollFd::from_borrowed_fd(fd, PollFlags::IN));
            targets.push(Target::Listener(index));
        }
        for (index, connection) in self.connections.iter().enumerate() {
            let fd = match &connection.stream {
                _ if connection.dead => continue,
                Stream::Pty(file) => file.as_fd(),
                Stream::Tcp(stream) => stream.as_fd(),
                Stream::Unix(stream) => stream.as_fd(),
                Stream::Udp(..) => continue,
            };
            let mut events = if connection.readable {
                PollFlags::IN
            } else {
                PollFlags::empty()
            };
            if !connection.out.is_empty() {
                events |= PollFlags::OUT;
            }
            fds.push(PollFd::from_borrowed_fd(fd, events));
            targets.push(Target::Connection(index));
        }
        let ready: Vec<PollFlags> = match rustix::event::poll(&mut fds, Some(timeout)) {
            Ok(count) if count > 0 => fds.iter().map(PollFd::revents).collect(),
            _ => return,
        };
        drop(fds);

        for (target, events) in targets.into_iter().zip(ready) {
            if events.is_empty() {
                continue;
            }
            let index = match target {
                Target::Listener(index) => {
                    self.accept_or_receive(index, receive);
                    continue;
                }
                Target::Connection(index) => index,
            };
            if events.contains(PollFlags::OUT) {
                self.flush(index);
            }
            if events.intersects(PollFlags::IN | PollFlags::HUP | PollFlags::ERR) {
                if self.connections[index].ws.is_some() {
                    self.read_websocket(index, receive);
                } else if self.connections[index].readable {
                    self.read_stream(index, receive);
                }
            }
        }

        for connection in &mut self.connections {
            if connection.closing && connection.out.is_empty() {
                connection.dead = true;
            }
        }
        self.connections
            .retain(|connection| !connection.dead || matches!(connection.stream, Stream::Udp(..)));
    }

    fn accept_or_receive(&mut self, index: usize, receive: &mut dyn FnMut(&Source, &[u8])) {
        let kind = self.listeners[index].kind;
        let bound = self.listeners[index].bound.clone();
        let mut accepted = Vec::new();
        match &self.listeners[index].socket {
            Some(Socket::Stream(listener)) => {
                while let Ok((stream, address)) = listener.accept() {
                    if stream.set_nonblocking(true).is_ok() && stream.set_nodelay(true).is_ok() {
                        accepted.push(Connection::new(
                            kind,
                            address_text(&address),
                            Stream::Tcp(stream),
                        ));
                    }
                }
            }
            Some(Socket::Unix(listener)) => {
                while let Ok((stream, _)) = listener.accept() {
                    if stream.set_nonblocking(true).is_ok() {
                        accepted.push(Connection::new(kind, bound.clone(), Stream::Unix(stream)));
                    }
                }
            }
            Some(Socket::Udp(_)) => return self.read_udp(index, receive),
            None => {}
        }
        for connection in accepted {
            self.add(connection);
        }
    }

    fn read_udp(&mut self, index: usize, receive: &mut dyn FnMut(&Source, &[u8])) {
        let mut buffer = vec![0; READ_CHUNK];
        loop {
            let Some(Socket::Udp(socket)) = &self.listeners[index].socket else {
                return;
            };
            // WouldBlock, or an ICMP error from an earlier reply
            let Ok((count, address)) = socket.recv_from(&mut buffer) else {
                return;
            };
            let id = match self.listeners[index].udp_peers.get(&address) {
                Some(&id) => id,
                None => {
                    let id = self.add(Connection::new(
                        Kind::Udp,
                        address_text(&address),
                        Stream::Udp(index, address),
                    ));
                    self.listeners[index].udp_peers.insert(address, id);
                    id
                }
            };
            self.totals.entry(Kind::Udp).or_default().rx_bytes += count as u64;
            if let Some(connection) = self
                .connections
                .iter()
                .find(|connection| connection.source.id == id)
            {
                receive(&connection.source, &buffer[..count]);
            }
        }
    }

    fn read_stream(&mut self, index: usize, receive: &mut dyn FnMut(&Source, &[u8])) {
        let mut buffer = vec![0; READ_CHUNK];
        let connection = &mut self.connections[index];
        loop {
            match connection.stream.read(&mut buffer) {
                Ok(count) if count > 0 => {
                    self.totals
                        .entry(connection.source.kind)
                        .or_default()
                        .rx_bytes += count as u64;
                    receive(&connection.source, &buffer[..count]);
                }
                Err(error)
                    if matches!(
                        error.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                    ) =>
                {
                    return;
                }
                _ => {
                    // EOF or reset. The PTY master only sees this transiently; keep it.
                    if connection.source.kind != Kind::Pty {
                        connection.dead = true;
                    }
                    return;
                }
            }
        }
    }

    fn read_websocket(&mut self, index: usize, receive: &mut dyn FnMut(&Source, &[u8])) {
        let mut buffer = vec![0; READ_CHUNK];
        let connection = &mut self.connections[index];
        let Some(mut state) = connection.ws.take() else {
            return;
        };
        loop {
            match connection.stream.read(&mut buffer) {
                Ok(count) if count > 0 => state.input.extend_from_slice(&buffer[..count]),
                Err(error)
                    if matches!(
                        error.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                    ) =>
                {
                    break;
                }
                _ => {
                    connection.dead = true;
                    break;
                }
            }
        }
        let (outgoing, messages) = websocket_input(connection, &mut state);
        self.connections[index].ws = Some(state);
        for bytes in outgoing {
            self.queue(index, &bytes);
        }
        for message in messages {
            self.totals.entry(Kind::Ws).or_default().rx_bytes += message.len() as u64;
            if !message.is_empty() {
                receive(&self.connections[index].source, &message);
            }
        }
    }

    fn queue(&mut self, index: usize, bytes: &[u8]) {
        let connection = &mut self.connections[index];
        if !connection.writable || connection.out.len() + bytes.len() > OUTPUT_LIMIT {
            self.totals
                .entry(connection.source.kind)
                .or_default()
                .dropped_tx_bytes += bytes.len() as u64;
            return;
        }
        connection.out.extend_from_slice(bytes);
        self.flush(index);
    }

    fn flush(&mut self, index: usize) {
        let connection = &mut self.connections[index];
        while !connection.out.is_empty() && connection.writable {
            match connection.stream.write(&connection.out) {
                Ok(count) if count > 0 => {
                    connection.out.drain(..count);
                }
                Err(error)
                    if matches!(
                        error.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                    ) =>
                {
                    return;
                }
                _ => {
                    // EPIPE: e.g. the app's Pipe output shuts its read half. Keep reading.
                    self.totals
                        .entry(connection.source.kind)
                        .or_default()
                        .dropped_tx_bytes += connection.out.len() as u64;
                    connection.out.clear();
                    connection.writable = false;
                }
            }
        }
    }

    /// Send firmware output to a source; UDP and WebSocket get one message per
    /// line. False if the source is gone or cannot take replies.
    pub fn send(&mut self, id: u64, bytes: &[u8]) -> bool {
        let Some(index) = self
            .connections
            .iter()
            .position(|connection| connection.source.id == id && !connection.dead)
        else {
            return false;
        };
        let kind = self.connections[index].source.kind;
        self.totals.entry(kind).or_default().tx_bytes += bytes.len() as u64;
        if kind != Kind::Udp && kind != Kind::Ws {
            self.queue(index, bytes);
            return self.connections[index].writable;
        }
        for line in bytes.split_inclusive(|&byte| byte == b'\n') {
            if kind == Kind::Ws {
                let connection = &self.connections[index];
                let open = connection.ws.as_ref().is_some_and(|state| state.handshaken);
                if !open || connection.closing {
                    return false;
                }
                self.queue(index, &websocket::frame(websocket::TEXT, line));
            } else if let Stream::Udp(listener, address) = self.connections[index].stream {
                let sent = match &self.listeners[listener].socket {
                    Some(Socket::Udp(socket)) => socket.send_to(line, address).is_ok(),
                    _ => false,
                };
                if !sent {
                    self.totals.entry(Kind::Udp).or_default().dropped_tx_bytes += line.len() as u64;
                }
            }
        }
        true
    }

    /// Close everything and remove the PTY link and Unix socket path.
    pub fn close(&mut self) {
        self.connections.clear();
        self.listeners.clear();
        self.pty_slave = None;
        if let Some(link) = self.pty_link.take() {
            let _ = std::fs::remove_file(link);
        }
        if let Some(path) = self.unix_path.take() {
            let _ = std::fs::remove_file(path);
        }
    }
}

impl Drop for Hub {
    fn drop(&mut self) {
        self.close();
    }
}

/// Each poll slot refers to a listener or a connection by index.
#[derive(Clone, Copy, Debug)]
enum Target {
    Listener(usize),
    Connection(usize),
}

/// Consume buffered WebSocket input: the handshake, then frames. Returns the
/// bytes to send back and the complete messages received.
fn websocket_input(
    connection: &mut Connection,
    state: &mut WebSocketState,
) -> (Vec<Vec<u8>>, Vec<Vec<u8>>) {
    let mut outgoing = Vec::new();
    let mut messages = Vec::new();
    let fail = |connection: &mut Connection, outgoing: &mut Vec<Vec<u8>>, code: u16| {
        outgoing.push(websocket::close(code));
        connection.closing = true;
        connection.readable = false;
    };

    if !state.handshaken {
        match websocket::handshake(&state.input) {
            websocket::Handshake::Incomplete => return (outgoing, messages),
            websocket::Handshake::TooLarge => {
                connection.dead = true;
                return (outgoing, messages);
            }
            websocket::Handshake::Rejected => {
                outgoing.push(websocket::BAD_REQUEST.to_vec());
                connection.closing = true;
                connection.readable = false;
                return (outgoing, messages);
            }
            websocket::Handshake::Accepted { response, consumed } => {
                outgoing.push(response.into_bytes());
                state.input.drain(..consumed);
                state.handshaken = true;
            }
        }
    }

    while connection.readable {
        let (frame, consumed) = match websocket::decode(&state.input) {
            websocket::Decoded::Incomplete => break,
            websocket::Decoded::Fail(code) => {
                fail(connection, &mut outgoing, code);
                state.input.clear();
                break;
            }
            websocket::Decoded::Frame(frame, consumed) => (frame, consumed),
        };
        state.input.drain(..consumed);

        if frame.opcode >= websocket::CLOSE {
            if !frame.fin || frame.payload.len() > 125 {
                fail(connection, &mut outgoing, 1002);
                break;
            }
            match frame.opcode {
                websocket::CLOSE => {
                    // Echo the status code, then close.
                    let status = &frame.payload[..frame.payload.len().min(2)];
                    outgoing.push(websocket::frame(websocket::CLOSE, status));
                    connection.closing = true;
                    connection.readable = false;
                }
                websocket::PING => outgoing.push(websocket::frame(websocket::PONG, &frame.payload)),
                websocket::PONG => {}
                _ => {
                    fail(connection, &mut outgoing, 1002);
                    break;
                }
            }
            continue;
        }

        let message = match frame.opcode {
            websocket::CONTINUATION if state.fragment_opcode.is_some() => {
                if state.fragment.len() + frame.payload.len() > websocket::MESSAGE_LIMIT {
                    fail(connection, &mut outgoing, 1009);
                    break;
                }
                state.fragment.extend_from_slice(&frame.payload);
                if !frame.fin {
                    continue;
                }
                state.fragment_opcode = None;
                std::mem::take(&mut state.fragment)
            }
            websocket::TEXT | websocket::BINARY if state.fragment_opcode.is_none() => {
                if !frame.fin {
                    state.fragment = frame.payload;
                    state.fragment_opcode = Some(frame.opcode);
                    continue;
                }
                frame.payload
            }
            _ => {
                fail(connection, &mut outgoing, 1002);
                break;
            }
        };
        messages.push(message);
    }
    (outgoing, messages)
}
