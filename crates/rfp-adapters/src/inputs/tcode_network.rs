//! TCode over the network: programs that drive a TCode device over UDP,
//! TCP or WebSocket, as network firmware takes it, send their commands here
//! instead. All listen on the loopback interface only, and the TCP port also
//! takes WebSocket connections.

use std::{
    io,
    net::{Ipv4Addr, SocketAddr},
    sync::{Arc, Once},
};

use futures_util::{SinkExt, StreamExt};
use rfp_core::tcode::command::{Command, CommandReader};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream, UdpSocket},
    sync::watch,
};
use tokio_tungstenite::tungstenite::Message;
use tokio_util::sync::CancellationToken;

use super::{
    Listening, MotionSink, Owners, Program, Protocol,
    web_pages::{self, PageGate},
};
use crate::session_task::SourceTask;

/// The port network TCode devices and programs commonly use.
pub const DEFAULT_PORT: u16 = 8000;
/// How often and how far apart a port in use is tried again.
const BIND_ATTEMPTS: u32 = 10;
const BIND_RETRY: std::time::Duration = std::time::Duration::from_millis(50);
/// How a WebSocket connection starts: an HTTP upgrade request. No TCode
/// command starts with `G`.
const UPGRADE: &[u8] = b"GET ";
/// How long to wait for the rest of [`UPGRADE`] once its start has arrived.
const UPGRADE_WAIT: std::time::Duration = std::time::Duration::from_millis(10);
/// How many times [`UPGRADE_WAIT`] passes before a partial HTTP method is
/// taken for TCode.
const HTTP_WAITS: u32 = 50;

#[derive(Debug, thiserror::Error)]
pub enum NetworkError {
    #[error("{protocol} port {port} is in use. Close the program using it, or choose another port")]
    InUse { protocol: &'static str, port: u16 },
    #[error("Cannot listen on {protocol} port {port}: {source}")]
    Bind {
        protocol: &'static str,
        port: u16,
        source: io::Error,
    },
}

impl NetworkError {
    fn new(protocol: &'static str, port: u16, source: io::Error) -> Self {
        match source.kind() {
            io::ErrorKind::AddrInUse => Self::InUse { protocol, port },
            _ => Self::Bind {
                protocol,
                port,
                source,
            },
        }
    }
}

/// Binds `port`, retrying for a moment while it is in use: an input this
/// process just stopped, such as one restarting on a new port of the other
/// protocol, closes its socket only when its task next runs.
async fn bind<T, F: Future<Output = io::Result<T>>>(
    port: u16,
    bind: impl Fn() -> F,
) -> io::Result<T> {
    let mut attempts = 0;
    loop {
        match bind().await {
            Err(error)
                if error.kind() == io::ErrorKind::AddrInUse
                    && port != 0
                    && attempts < BIND_ATTEMPTS =>
            {
                attempts += 1;
                tokio::time::sleep(BIND_RETRY).await;
            }
            result => return result,
        }
    }
}

/// The running UDP input. Dropping it closes the socket.
#[derive(Debug)]
pub struct UdpInput {
    port: u16,
    _task: SourceTask<io::Error>,
    _listening: Listening,
}

impl UdpInput {
    /// Listens on the loopback interface for datagrams of TCode lines.
    pub async fn start(port: u16, sink: Arc<dyn MotionSink>) -> Result<Self, NetworkError> {
        // Every UDP output registers its socket, so a datagram is checked
        // without reading /proc.
        Self::start_with(port, sink, |peer| {
            super::from_own_output(Protocol::Udp, peer)
        })
        .await
    }

    /// Like [`Self::start`], telling this process's own datagrams by `own`.
    async fn start_with(
        port: u16,
        sink: Arc<dyn MotionSink>,
        own: fn(SocketAddr) -> bool,
    ) -> Result<Self, NetworkError> {
        let socket = bind(port, || UdpSocket::bind((Ipv4Addr::LOCALHOST, port)))
            .await
            .map_err(|source| NetworkError::new("UDP", port, source))?;
        let port = socket
            .local_addr()
            .map_err(|source| NetworkError::new("UDP", port, source))?
            .port();
        let task = SourceTask::spawn(move |stop| async move {
            serve_udp(socket, sink, own, stop).await;
            Ok(())
        });
        Ok(Self {
            port,
            _task: task,
            _listening: Listening::new(Protocol::Udp, port),
        })
    }

    pub fn port(&self) -> u16 {
        self.port
    }
}

async fn serve_udp(
    socket: UdpSocket,
    sink: Arc<dyn MotionSink>,
    own: fn(SocketAddr) -> bool,
    stop: CancellationToken,
) {
    let warning = Once::new();
    let mut bytes = vec![0; 65_536];
    // UDP has no connection to drop, so what its programs moved stops only
    // as the input stops.
    let owners = Owners::default();
    let mut program = Program::new(&*sink, &owners);
    loop {
        let (count, peer) = tokio::select! {
            () = stop.cancelled() => return,
            received = socket.recv_from(&mut bytes) => match received {
                Ok(received) => received,
                // A reply to a program that has gone can come back as an
                // error on the next receive.
                Err(error) => {
                    log::debug!("The UDP TCode input cannot receive: {error}");
                    continue;
                }
            },
        };
        if own(peer) {
            warning.call_once(|| {
                log::warn!("The UDP TCode input ignores RustyFunPlayer's own UDP output");
            });
            continue;
        }
        let replies = whole_lines(&bytes[..count], &mut program);
        if !replies.is_empty() {
            let _ = socket.send_to(replies.as_bytes(), peer).await;
        }
    }
}

/// Plays a message that holds whole lines, as a datagram or a WebSocket
/// message does, so its end ends a line too. Returns the device's answers.
fn whole_lines(bytes: &[u8], program: &mut Program<'_>) -> String {
    let mut replies = String::new();
    let mut answer = |command: Command| {
        if let Some(reply) = program.play(command) {
            replies.push_str(&reply);
        }
    };
    let mut reader = CommandReader::default();
    reader.read(bytes, &mut answer);
    reader.read(b"\n", &mut answer);
    replies
}

/// The running TCP input, which also takes WebSocket connections. Dropping
/// it disconnects every program.
#[derive(Debug)]
pub struct TcpInput {
    port: u16,
    clients: watch::Receiver<usize>,
    _task: SourceTask<io::Error>,
    _listening: Listening,
}

impl TcpInput {
    /// Listens on the loopback interface for streams of TCode lines, and for
    /// WebSocket connections whose messages hold TCode lines. Web pages
    /// connect over WebSocket once `pages` admits them.
    pub async fn start(
        port: u16,
        sink: Arc<dyn MotionSink>,
        pages: Arc<dyn PageGate>,
    ) -> Result<Self, NetworkError> {
        Self::start_with(port, sink, pages, |peer| {
            super::from_this_process(Protocol::Tcp, peer)
        })
        .await
    }

    /// Like [`Self::start`], telling this process's own connections by `own`.
    async fn start_with(
        port: u16,
        sink: Arc<dyn MotionSink>,
        pages: Arc<dyn PageGate>,
        own: fn(SocketAddr) -> bool,
    ) -> Result<Self, NetworkError> {
        let listener = bind(port, || TcpListener::bind((Ipv4Addr::LOCALHOST, port)))
            .await
            .map_err(|source| NetworkError::new("TCP", port, source))?;
        let port = listener
            .local_addr()
            .map_err(|source| NetworkError::new("TCP", port, source))?
            .port();
        let (clients, watcher) = watch::channel(0);
        let task = SourceTask::spawn(move |stop| async move {
            serve_tcp(listener, sink, pages, Arc::new(clients), own, stop).await;
            Ok(())
        });
        Ok(Self {
            port,
            clients: watcher,
            _task: task,
            _listening: Listening::new(Protocol::Tcp, port),
        })
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    /// How many programs are connected, over TCP or WebSocket.
    pub fn subscribe(&self) -> watch::Receiver<usize> {
        self.clients.clone()
    }
}

async fn serve_tcp(
    listener: TcpListener,
    sink: Arc<dyn MotionSink>,
    pages: Arc<dyn PageGate>,
    clients: Arc<watch::Sender<usize>>,
    own: fn(SocketAddr) -> bool,
    stop: CancellationToken,
) {
    // The output retries on its own, so one warning is enough.
    let warning = Arc::new(Once::new());
    let owners = Arc::new(Owners::default());
    loop {
        let (stream, peer) = tokio::select! {
            () = stop.cancelled() => return,
            accepted = listener.accept() => match accepted {
                Ok(accepted) => accepted,
                Err(error) => {
                    log::warn!("The TCP TCode input cannot accept a program: {error}");
                    continue;
                }
            },
        };
        let sink = sink.clone();
        let pages = pages.clone();
        let clients = clients.clone();
        let owners = owners.clone();
        let warning = warning.clone();
        let stop = stop.clone();
        tokio::spawn(async move {
            // Checking reads /proc, so it runs off the accept loop. It also
            // covers the WebSocket output, which connects over TCP.
            if own(peer) {
                warning.call_once(|| {
                    log::warn!(
                        "The TCP TCode input refuses RustyFunPlayer's own TCP or WebSocket output"
                    );
                });
                return;
            }
            log::info!("{peer} connected to the TCP TCode input");
            clients.send_modify(|count| *count += 1);
            tokio::select! {
                () = stop.cancelled() => {}
                () = async {
                    if opens_websocket(&stream).await {
                        websocket_client(stream, &*sink, &*pages, &owners).await;
                    } else if sends_http(&stream).await {
                        log::info!("Refused an HTTP request to the TCP TCode input");
                    } else {
                        client(stream, &*sink, &owners).await;
                    }
                } => {}
            }
            clients.send_modify(|count| *count = count.saturating_sub(1));
            log::info!("{peer} left the TCP TCode input");
        });
    }
}

/// Whether the program starts a WebSocket handshake rather than writing
/// TCode, judged by its first bytes without consuming them.
async fn opens_websocket(stream: &TcpStream) -> bool {
    let mut start = [0; UPGRADE.len()];
    loop {
        match stream.peek(&mut start).await {
            Ok(count) if count == UPGRADE.len() => return start == UPGRADE,
            // Peeking returns what has arrived at once, so wait for the rest.
            Ok(count) if count > 0 && UPGRADE.starts_with(&start[..count]) => {
                tokio::time::sleep(UPGRADE_WAIT).await;
            }
            _ => return false,
        }
    }
}

/// Whether the stream starts with an HTTP request line such as
/// `POST / HTTP/1.1`, as a web page's `fetch` sends. Its body would
/// otherwise play as TCode. No TCode command holds a `/`.
async fn sends_http(stream: &TcpStream) -> bool {
    let mut start = [0; 16];
    for _ in 0..HTTP_WAITS {
        let Ok(count) = stream.peek(&mut start).await else {
            return false;
        };
        let head = &start[..count];
        let method = head
            .iter()
            .take_while(|byte| byte.is_ascii_uppercase())
            .count();
        match head.get(method..method + 2) {
            Some([space, target]) => {
                return method > 0 && *space == b' ' && matches!(target, b'/' | b'h' | b'H');
            }
            _ if count == 0 || count == start.len() => return false,
            // A method or its space arrived without what follows.
            _ if head.get(method).is_none_or(|byte| *byte == b' ') => {
                tokio::time::sleep(UPGRADE_WAIT).await;
            }
            _ => return false,
        }
    }
    false
}

/// Plays each text or binary message as whole TCode lines and answers in a
/// text message, as WebSocket firmware does. Any path is accepted.
async fn websocket_client(
    stream: TcpStream,
    sink: &dyn MotionSink,
    pages: &dyn PageGate,
    owners: &Owners,
) {
    let Some(socket) = web_pages::accept(stream, pages).await else {
        return;
    };
    let mut program = Program::new(sink, owners);
    let (mut writer, mut reader) = socket.split();
    while let Some(Ok(message)) = reader.next().await {
        let replies = match &message {
            Message::Text(text) => whole_lines(text.as_bytes(), &mut program),
            Message::Binary(bytes) => whole_lines(bytes, &mut program),
            _ => continue,
        };
        if !replies.is_empty() && writer.send(Message::Text(replies.into())).await.is_err() {
            return;
        }
    }
}

async fn client(mut stream: TcpStream, sink: &dyn MotionSink, owners: &Owners) {
    let _ = stream.set_nodelay(true);
    let mut program = Program::new(sink, owners);
    let mut reader = CommandReader::default();
    let mut bytes = [0; 4096];
    loop {
        let count = match stream.read(&mut bytes).await {
            Ok(0) | Err(_) => return,
            Ok(count) => count,
        };
        let mut replies = String::new();
        reader.read(&bytes[..count], |command| {
            if let Some(reply) = program.play(command) {
                replies.push_str(&reply);
            }
        });
        if !replies.is_empty() && stream.write_all(replies.as_bytes()).await.is_err() {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use tokio::time::{sleep, timeout};

    use super::*;
    use crate::inputs::{test_sink::Recorder, web_pages::RefusePages};

    fn refuse() -> Arc<dyn PageGate> {
        Arc::new(RefusePages)
    }

    async fn wait_for(mut done: impl FnMut() -> bool) -> bool {
        for _ in 0..100 {
            if done() {
                return true;
            }
            sleep(Duration::from_millis(20)).await;
        }
        false
    }

    fn moved(sink: &Recorder) -> usize {
        sink.moves.lock().map_or(0, |moves| moves.len())
    }

    #[tokio::test]
    async fn datagrams_move_axes_and_queries_are_answered() -> Result<(), Box<dyn std::error::Error>>
    {
        let sink = Arc::new(Recorder::new(&["L0", "R0", "V0"]));
        let input = UdpInput::start_with(0, sink.clone(), |_| false).await?;
        let program = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).await?;
        program.connect((Ipv4Addr::LOCALHOST, input.port())).await?;

        // A datagram without a newline still ends its line.
        program.send(b"L0999I250 R0500 X0 L9500").await?;
        assert!(wait_for(|| moved(&sink) == 2).await);
        assert_eq!(
            sink.take(),
            [
                ("L0".into(), 9990.0 / 9999.0, 0.25),
                ("R0".into(), 5000.0 / 9999.0, 0.0)
            ]
        );

        program.send(b"D0\nD1\n").await?;
        let mut answer = [0; 64];
        let count = timeout(Duration::from_secs(2), program.recv(&mut answer)).await??;
        assert_eq!(&answer[..count], b"RustyFunPlayer\r\nTCode v0.3\r\n");

        program.send(b"V05000\nDSTOP").await?;
        let count = timeout(Duration::from_secs(2), program.recv(&mut answer)).await??;
        assert_eq!(&answer[..count], b"STOP\r\n");
        assert_eq!(
            sink.take(),
            [
                ("V0".into(), 5000.0 / 9999.0, 0.0),
                ("L0".into(), 0.5, 0.0),
                ("R0".into(), 0.5, 0.0),
                ("V0".into(), 0.0, 0.0)
            ]
        );
        Ok(())
    }

    #[tokio::test]
    async fn streams_move_axes_across_reads_and_are_counted()
    -> Result<(), Box<dyn std::error::Error>> {
        let sink = Arc::new(Recorder::new(&["L0", "R0"]));
        let input = TcpInput::start_with(0, sink.clone(), refuse(), |_| false).await?;
        let clients = input.subscribe();
        let mut program = TcpStream::connect((Ipv4Addr::LOCALHOST, input.port())).await?;
        assert!(wait_for(|| *clients.borrow() == 1).await);

        // A command split between writes plays once the line ends.
        program.write_all(b"L09").await?;
        program.flush().await?;
        sleep(Duration::from_millis(50)).await;
        assert_eq!(moved(&sink), 0);
        program.write_all(b"99I100 R0\n").await?;
        assert!(wait_for(|| moved(&sink) == 1).await);
        assert_eq!(sink.take(), [("L0".into(), 9990.0 / 9999.0, 0.1)]);

        program.write_all(b"D2\n").await?;
        let mut answer = [0; 28];
        timeout(Duration::from_secs(2), program.read_exact(&mut answer)).await??;
        assert_eq!(&answer, b"L0 0 9999 L0\r\nR0 0 9999 R0\r\n");
        drop(program);
        assert!(wait_for(|| *clients.borrow() == 0).await);
        // What a program moved stops as it leaves, where the recorder,
        // emptied above, reports it.
        assert_eq!(sink.take(), [("L0".into(), 0.5, 0.0)]);
        Ok(())
    }

    #[tokio::test]
    async fn a_leaving_program_stops_only_the_axes_it_moved_last()
    -> Result<(), Box<dyn std::error::Error>> {
        let sink = Arc::new(Recorder::new(&["L0", "R0"]));
        let input = TcpInput::start_with(0, sink.clone(), refuse(), |_| false).await?;
        let clients = input.subscribe();
        let mut first = TcpStream::connect((Ipv4Addr::LOCALHOST, input.port())).await?;
        let mut second = TcpStream::connect((Ipv4Addr::LOCALHOST, input.port())).await?;
        assert!(wait_for(|| *clients.borrow() == 2).await);

        first.write_all(b"L09999 R09999\n").await?;
        assert!(wait_for(|| moved(&sink) == 2).await);
        second.write_all(b"L00000I1000\n").await?;
        assert!(wait_for(|| moved(&sink) == 3).await);
        sink.take();

        // The second program moved L0 since, so only R0 stops.
        drop(first);
        assert!(wait_for(|| *clients.borrow() == 1).await);
        assert_eq!(sink.take(), [("R0".into(), 0.5, 0.0)]);
        drop(second);
        assert!(wait_for(|| *clients.borrow() == 0).await);
        assert_eq!(sink.take(), [("L0".into(), 0.5, 0.0)]);
        Ok(())
    }

    /// Programs that drive WebSocket firmware, such as FunSync Player or
    /// XTPlayer, connect to the TCP port with any path.
    #[tokio::test]
    async fn websocket_messages_move_axes_and_queries_are_answered()
    -> Result<(), Box<dyn std::error::Error>> {
        use tokio_tungstenite::connect_async;

        let sink = Arc::new(Recorder::new(&["L0", "R0"]));
        let input = TcpInput::start_with(0, sink.clone(), refuse(), |_| false).await?;
        let clients = input.subscribe();
        let (mut program, _) = connect_async(format!("ws://127.0.0.1:{}/ws", input.port())).await?;
        assert!(wait_for(|| *clients.borrow() == 1).await);

        // A message without a newline still ends its line.
        program.send(Message::text("L09999I100 R0")).await?;
        assert!(wait_for(|| moved(&sink) == 1).await);
        assert_eq!(sink.take(), [("L0".into(), 1.0, 0.1)]);
        program
            .send(Message::binary(b"R05000\nD0".to_vec()))
            .await?;
        let answer = timeout(Duration::from_secs(2), program.next()).await?;
        assert!(
            matches!(&answer, Some(Ok(Message::Text(text))) if text.as_str() == "RustyFunPlayer\r\n"),
            "{answer:?}"
        );
        assert_eq!(sink.take(), [("R0".into(), 5000.0 / 9999.0, 0.0)]);

        program.close(None).await?;
        assert!(wait_for(|| *clients.borrow() == 0).await);
        assert_eq!(
            sink.take(),
            [("L0".into(), 0.5, 0.0), ("R0".into(), 0.5, 0.0)]
        );
        Ok(())
    }

    /// A web page may send a `fetch` request, whose body would otherwise
    /// play as TCode, or open a WebSocket, which waits for its origin to be
    /// admitted.
    #[tokio::test]
    async fn web_pages_move_axes_only_once_admitted() -> Result<(), Box<dyn std::error::Error>> {
        use tokio_tungstenite::{
            connect_async,
            tungstenite::{client::IntoClientRequest, http::HeaderValue},
        };

        use crate::inputs::web_pages::tests::Answers;

        let sink = Arc::new(Recorder::new(&["L0"]));
        let answers = Answers::admitting("https://allowed.example");
        let input = TcpInput::start_with(0, sink.clone(), answers.clone(), |_| false).await?;
        let mut page = TcpStream::connect((Ipv4Addr::LOCALHOST, input.port())).await?;
        page.write_all(b"POST / HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\nL09999\n")
            .await?;
        let mut rest = Vec::new();
        // The input closes the connection, unread, which may reset it.
        let _ = timeout(Duration::from_secs(2), page.read_to_end(&mut rest)).await?;
        assert_eq!(moved(&sink), 0);

        for (origin, admitted) in [
            ("https://other.example", false),
            ("https://allowed.example", true),
        ] {
            let mut request = format!("ws://127.0.0.1:{}", input.port()).into_client_request()?;
            request
                .headers_mut()
                .insert("Origin", HeaderValue::from_static(origin));
            let opened = connect_async(request).await;
            assert_eq!(opened.is_ok(), admitted, "{origin}");
            if let Ok((mut socket, _)) = opened {
                socket.send(Message::text("L09999\n")).await?;
                assert!(wait_for(|| moved(&sink) == 1).await);
            }
        }
        assert_eq!(
            answers.asked(),
            ["https://other.example", "https://allowed.example"]
        );
        Ok(())
    }

    #[tokio::test]
    async fn own_output_is_ignored() -> Result<(), Box<dyn std::error::Error>> {
        let sink = Arc::new(Recorder::new(&["L0"]));
        let udp = UdpInput::start_with(0, sink.clone(), |_| true).await?;
        let tcp = TcpInput::start_with(0, sink.clone(), refuse(), |_| true).await?;
        let program = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).await?;
        program
            .send_to(b"L09999\n", (Ipv4Addr::LOCALHOST, udp.port()))
            .await?;
        let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, tcp.port())).await?;
        let _ = stream.write_all(b"L09999\n").await;
        let mut byte = [0; 1];
        // The input closes the connection without reading it.
        assert!(matches!(
            timeout(Duration::from_secs(2), stream.read(&mut byte)).await?,
            Ok(0) | Err(_)
        ));
        // A WebSocket handshake gets no answer either.
        let refused =
            tokio_tungstenite::connect_async(format!("ws://127.0.0.1:{}/", tcp.port())).await;
        assert!(refused.is_err());
        sleep(Duration::from_millis(100)).await;
        assert_eq!(moved(&sink), 0);
        assert_eq!(*tcp.subscribe().borrow(), 0);
        Ok(())
    }

    #[tokio::test]
    async fn the_own_check_finds_this_process_sockets() -> io::Result<()> {
        let socket = std::net::UdpSocket::bind((Ipv4Addr::LOCALHOST, 0))?;
        let own = super::super::from_this_process(Protocol::Udp, socket.local_addr()?);
        assert_eq!(own, cfg!(target_os = "linux"));
        Ok(())
    }

    /// RustyFunPlayer's own outputs, pointed at its inputs, would feed their
    /// motion back into the axes, under any loopback name.
    #[tokio::test]
    async fn outputs_refuse_this_process_inputs() -> Result<(), Box<dyn std::error::Error>> {
        use crate::{
            inputs::intiface_relay::IntifaceRelay,
            outputs::{
                tcp_output::TcpOutputConnector,
                udp::UdpConnection,
                websocket_output::{WebSocketOutputConnection, WebSocketOutputError, endpoint_uri},
            },
        };

        let sink: Arc<dyn MotionSink> = Arc::new(Recorder::new(&["L0"]));
        let udp = UdpInput::start(0, sink.clone()).await?;
        let tcp = TcpInput::start(0, sink.clone(), refuse()).await?;
        let relay = IntifaceRelay::start(0, vec!["L0".parse()?], sink, refuse()).await?;
        for host in ["127.0.0.1", "localhost", "0.0.0.0"] {
            let refused = UdpConnection::connect(&format!("{host}:{}", udp.port())).await;
            assert!(
                matches!(&refused, Err(error) if error.kind() == io::ErrorKind::InvalidInput),
                "{host}: {refused:?}"
            );
            let refused = TcpOutputConnector::default()
                .connect(format!("{host}:{}", tcp.port()), None)
                .await;
            assert!(
                matches!(&refused, Err(error) if error.kind() == io::ErrorKind::InvalidInput),
                "{host}: {refused:?}"
            );
            // The TCP input takes WebSocket connections as well.
            for port in [relay.port(), tcp.port()] {
                let refused = WebSocketOutputConnection::connect(
                    endpoint_uri(&format!("ws://{host}:{port}/ws"))?,
                    TcpOutputConnector::default(),
                    None,
                )
                .await;
                assert!(
                    matches!(&refused, Err(WebSocketOutputError::Io(error)) if error.kind() == io::ErrorKind::InvalidInput),
                    "{host}:{port}: {refused:?}"
                );
            }
        }
        // The other protocol on the same port is not an input.
        UdpConnection::connect(&format!("127.0.0.1:{}", tcp.port())).await?;
        // Nor is another loopback address, which a socket on 127.0.0.1 never hears.
        UdpConnection::connect(&format!("127.0.1.1:{}", udp.port())).await?;
        let port = udp.port();
        drop(udp);
        UdpConnection::connect(&format!("127.0.0.1:{port}")).await?;
        Ok(())
    }

    /// Without /proc, as on macOS, the inputs still tell this process's
    /// output sockets by their registration.
    #[tokio::test]
    async fn registered_output_sockets_are_ignored() -> Result<(), Box<dyn std::error::Error>> {
        use crate::inputs::{OutputSocket, from_own_output};

        let sink = Arc::new(Recorder::new(&["L0"]));
        let udp =
            UdpInput::start_with(0, sink.clone(), |peer| from_own_output(Protocol::Udp, peer))
                .await?;
        let tcp = TcpInput::start_with(0, sink.clone(), refuse(), |peer| {
            from_own_output(Protocol::Tcp, peer)
        })
        .await?;
        let program = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).await?;
        let own = OutputSocket::register(Protocol::Udp, program.local_addr());
        program
            .send_to(b"L09999\n", (Ipv4Addr::LOCALHOST, udp.port()))
            .await?;
        let stream = std::net::TcpStream::connect((Ipv4Addr::LOCALHOST, tcp.port()))?;
        let own_stream = OutputSocket::register(Protocol::Tcp, stream.local_addr());
        let mut stream = TcpStream::from_std({
            stream.set_nonblocking(true)?;
            stream
        })?;
        let _ = stream.write_all(b"L09999\n").await;
        let mut byte = [0; 1];
        assert!(matches!(
            timeout(Duration::from_secs(2), stream.read(&mut byte)).await?,
            Ok(0) | Err(_)
        ));
        sleep(Duration::from_millis(100)).await;
        assert_eq!(moved(&sink), 0);
        drop((own, own_stream));

        program
            .send_to(b"L09999\n", (Ipv4Addr::LOCALHOST, udp.port()))
            .await?;
        assert!(wait_for(|| moved(&sink) == 1).await);
        Ok(())
    }
    #[tokio::test]
    async fn a_restarted_input_gets_its_port_back() -> Result<(), Box<dyn std::error::Error>> {
        let sink: Arc<dyn MotionSink> = Arc::new(Recorder::new(&["L0"]));
        let udp = UdpInput::start(0, sink.clone()).await?;
        let tcp = TcpInput::start(0, sink.clone(), refuse()).await?;
        let (udp_port, tcp_port) = (udp.port(), tcp.port());
        // Dropping cancels the tasks, which close their sockets later.
        drop((udp, tcp));
        assert_eq!(
            UdpInput::start(udp_port, sink.clone()).await?.port(),
            udp_port
        );
        assert_eq!(
            TcpInput::start(tcp_port, sink, refuse()).await?.port(),
            tcp_port
        );
        Ok(())
    }

    #[tokio::test]
    async fn a_taken_port_is_reported() -> Result<(), Box<dyn std::error::Error>> {
        let sink: Arc<dyn MotionSink> = Arc::new(Recorder::new(&["L0"]));
        let udp = UdpInput::start(0, sink.clone()).await?;
        let tcp = TcpInput::start(0, sink.clone(), refuse()).await?;
        assert!(matches!(
            UdpInput::start(udp.port(), sink.clone()).await,
            Err(NetworkError::InUse { protocol: "UDP", port }) if port == udp.port()
        ));
        assert!(matches!(
            TcpInput::start(tcp.port(), sink, refuse()).await,
            Err(NetworkError::InUse { protocol: "TCP", port }) if port == tcp.port()
        ));
        Ok(())
    }
}
