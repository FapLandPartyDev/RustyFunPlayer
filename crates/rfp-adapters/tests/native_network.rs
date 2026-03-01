//! Native socket tests for TCode output, input handling and worker ownership.

use std::{
    error::Error,
    io,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::Duration,
};

use futures_util::{SinkExt, StreamExt};
use rfp_adapters::outputs::{
    pipe_output::{PipeOutputConnection, validate_name},
    tcode_worker::{
        FixedOutputState, OutputPacing, OutputWorker, OutputWorkerState, OutputWorkerStatus,
    },
    tcp_output::TcpOutputConnector,
    udp::UdpConnection,
    websocket_output::{WebSocketOutputConnection, endpoint_uri},
};
use rfp_core::{
    axis::AxisId,
    number::culture::NumberSymbols,
    output::{FixedOutputSettings, TCodeOutput},
    tcode::{TCode, input::Gesture},
};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::{TcpListener, UdpSocket},
    runtime::Handle,
    time::timeout,
};
use tokio_tungstenite::{
    WebSocketStream, accept_async,
    tungstenite::{
        Message,
        protocol::{CloseFrame, frame::coding::CloseCode},
    },
};

const DEADLINE: Duration = Duration::from_secs(3);

#[test]
fn pipe_name_requires_a_local_named_endpoint() {
    for name in [
        "",
        "  ",
        "anonymous",
        "ANONYMOUS",
        "bad\0name",
        "relative/path",
    ] {
        assert!(validate_name(name).is_err(), "{name:?}");
    }
    assert!(validate_name("rfp-pipe").is_ok());
    #[cfg(unix)]
    assert!(validate_name("/tmp/rfp-pipe.sock").is_ok());
}

#[cfg(unix)]
#[tokio::test]
async fn unix_pipe_remains_connected_to_a_read_only_peer_until_full_close()
-> Result<(), Box<dyn Error>> {
    let directory = tempfile::tempdir()?;
    let path = directory.path().join("test.sock");
    let listener = tokio::net::UnixListener::bind(&path)?;
    let connection =
        PipeOutputConnection::connect(path.to_str().ok_or("non-UTF8 test path")?.into()).await?;
    let (mut peer, _) = timeout(DEADLINE, listener.accept()).await??;
    peer.shutdown().await?;
    let state = Motion::new();
    let worker = OutputWorker::start_pipe(
        connection,
        vec![(AxisId::STROKE, 0.5)],
        TCode::new(4)?,
        state.clone(),
    )?;
    let mut status = worker.subscribe();
    let mut peer = BufReader::new(peer);
    let mut frame = String::new();
    timeout(DEADLINE, peer.read_line(&mut frame)).await??;
    assert_eq!(frame, "L06799\n");
    state.value.store(0.2_f64.to_bits(), Ordering::Relaxed);
    frame.clear();
    timeout(DEADLINE, peer.read_line(&mut frame)).await??;
    assert_eq!(frame, "L03200\n");
    drop(peer);
    timeout(
        DEADLINE,
        status.wait_for(|status| matches!(status, OutputWorkerStatus::Failed(_))),
    )
    .await??;
    let error = worker
        .shutdown()
        .err()
        .ok_or("a broken pipe needs a visible terminal status")?;
    assert!(error.to_string().contains("peer closed"));
    Ok(())
}

#[cfg(windows)]
#[tokio::test]
async fn windows_pipe_writes_to_a_native_inbound_instance() -> Result<(), Box<dyn Error>> {
    let name = format!("rfp-native-test-{}", std::process::id());
    let peer = tokio::net::windows::named_pipe::ServerOptions::new()
        .first_pipe_instance(true)
        .access_outbound(false)
        .create(format!(r"\\.\pipe\{name}"))?;
    let (connection, accepted) = timeout(DEADLINE, async {
        tokio::join!(PipeOutputConnection::connect(name), peer.connect())
    })
    .await?;
    accepted?;
    let worker = OutputWorker::start_pipe(
        connection?,
        vec![(AxisId::STROKE, 0.5)],
        TCode::new(4)?,
        Motion::new(),
    )?;
    let mut peer = BufReader::new(peer);
    let mut frame = String::new();
    timeout(DEADLINE, peer.read_line(&mut frame)).await??;
    assert_eq!(frame, "L06799\n");
    worker.shutdown()?;
    frame.clear();
    assert_eq!(timeout(DEADLINE, peer.read_line(&mut frame)).await??, 0);
    Ok(())
}

async fn websocket_pair() -> Result<
    (
        WebSocketOutputConnection,
        WebSocketStream<tokio::net::TcpStream>,
    ),
    Box<dyn Error>,
> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let endpoint = endpoint_uri(&format!("ws://{}/ws?target=motion", listener.local_addr()?))?;
    let connect =
        WebSocketOutputConnection::connect(endpoint, TcpOutputConnector::default(), Some(DEADLINE));
    let accept = async {
        let (peer, _) = listener.accept().await?;
        accept_async(peer).await
    };
    let (connection, peer) = timeout(DEADLINE, async { tokio::join!(connect, accept) }).await?;
    Ok((connection?, peer?))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn websocket_fixed_output_uses_text_frames_and_handles_ping_while_dirty_silent()
-> Result<(), Box<dyn Error>> {
    let (connection, mut peer) = websocket_pair().await?;
    let state = Motion::new();
    let worker = OutputWorker::start_websocket(
        connection,
        vec![(AxisId::STROKE, 0.5), (AxisId::SR6[1], 0.5)],
        TCode::new(4)?,
        state.clone(),
        Handle::current(),
    )?;
    assert_eq!(
        timeout(DEADLINE, peer.next())
            .await?
            .ok_or("missing first message")??,
        Message::Text("L06799\n".into()),
    );
    peer.send(Message::Ping(b"probe".as_slice().into())).await?;
    assert_eq!(
        timeout(DEADLINE, peer.next())
            .await?
            .ok_or("missing pong")??,
        Message::Pong(b"probe".as_slice().into()),
    );
    state.value.store(0.2_f64.to_bits(), Ordering::Relaxed);
    assert_eq!(
        timeout(DEADLINE, peer.next())
            .await?
            .ok_or("missing changed frame")??,
        Message::Text("L03200\n".into()),
    );
    worker.shutdown()?;
    assert!(matches!(
        timeout(DEADLINE, peer.next())
            .await?
            .ok_or("missing self-close frame")??,
        Message::Close(Some(frame)) if frame.code == CloseCode::Normal
    ));
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn websocket_echoes_peer_close_while_dirty_silent() -> Result<(), Box<dyn Error>> {
    let (connection, mut peer) = websocket_pair().await?;
    let worker = OutputWorker::start_websocket(
        connection,
        vec![(AxisId::STROKE, 0.5)],
        TCode::new(4)?,
        Motion::new(),
        Handle::current(),
    )?;
    let mut status = worker.subscribe();
    assert_eq!(
        timeout(DEADLINE, peer.next())
            .await?
            .ok_or("missing first message")??,
        Message::Text("L06799\n".into()),
    );
    let close = Message::Close(Some(CloseFrame {
        code: CloseCode::Away,
        reason: "peer stopped".into(),
    }));
    peer.send(close.clone()).await?;
    assert_eq!(
        timeout(DEADLINE, peer.next())
            .await?
            .ok_or("missing close acknowledgment")??,
        close,
    );
    timeout(
        DEADLINE,
        status.wait_for(|status| *status == OutputWorkerStatus::Disconnected),
    )
    .await??;
    worker.shutdown()?;
    Ok(())
}

#[tokio::test]
async fn tcp_reconnects_with_a_fresh_dirty_cache_and_detects_a_closed_peer()
-> Result<(), Box<dyn Error>> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let endpoint = listener.local_addr()?.to_string();
    let connector = TcpOutputConnector::default();

    for _ in 0..2 {
        let state = Motion::new();
        let connection = connector.connect(endpoint.clone(), Some(DEADLINE)).await?;
        let (peer, _) = timeout(DEADLINE, listener.accept()).await??;
        let mut peer = BufReader::new(peer);
        let worker = OutputWorker::start_tcp(
            connection,
            vec![(AxisId::STROKE, 0.5), (AxisId::SR6[1], 0.5)],
            TCode::new(4)?,
            state.clone(),
        )?;
        let mut status = worker.subscribe();
        let mut frame = Vec::new();
        timeout(DEADLINE, peer.read_until(b'\n', &mut frame)).await??;
        assert_eq!(frame, b"L06799\n");
        peer.get_mut().write_all(b"#button:RESET=1\n").await?;
        frame.clear();
        assert!(
            timeout(
                Duration::from_millis(150),
                peer.read_until(b'\n', &mut frame)
            )
            .await
            .is_err()
        );
        assert!(
            state
                .gestures
                .lock()
                .map_err(|_| "gesture lock poisoned")?
                .is_empty()
        );
        state.value.store(0.2_f64.to_bits(), Ordering::Relaxed);
        timeout(DEADLINE, peer.read_until(b'\n', &mut frame)).await??;
        assert_eq!(frame, b"L03200\n");

        // A full close resets the next frame. With no further changed axis,
        // the reset must still be observed promptly as the terminal result.
        drop(peer);
        state.value.store(0.8_f64.to_bits(), Ordering::Relaxed);
        let failed = timeout(
            DEADLINE,
            status.wait_for(|status| matches!(status, OutputWorkerStatus::Failed(_))),
        )
        .await??;
        let OutputWorkerStatus::Failed(message) = &*failed else {
            return Err(io::Error::other("missing TCP failure status").into());
        };
        let message = message.clone();
        drop(failed);
        let error = worker
            .shutdown()
            .err()
            .ok_or_else(|| io::Error::other("missing TCP shutdown error"))?;
        assert_eq!(&*message, error.to_string());
    }
    Ok(())
}

#[tokio::test]
async fn tcp_keeps_sending_to_a_receive_only_peer() -> Result<(), Box<dyn Error>> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let connection = TcpOutputConnector::default()
        .connect(listener.local_addr()?.to_string(), Some(DEADLINE))
        .await?;
    let (mut peer, _) = timeout(DEADLINE, listener.accept()).await??;
    // Like `ncat -l < /dev/null`, the peer sends FIN but keeps reading.
    peer.shutdown().await?;
    let state = Motion::new();
    let worker = OutputWorker::start_tcp(
        connection,
        vec![(AxisId::STROKE, 0.5)],
        TCode::new(4)?,
        state.clone(),
    )?;
    let status = worker.subscribe();
    let mut peer = BufReader::new(peer);
    let mut frame = String::new();
    timeout(DEADLINE, peer.read_line(&mut frame)).await??;
    assert_eq!(frame, "L06799\n");
    for (value, expected) in [(0.2, "L03200\n"), (0.0, "L02000\n")] {
        tokio::time::sleep(Duration::from_millis(50)).await;
        state.value.store(f64::to_bits(value), Ordering::Relaxed);
        frame.clear();
        timeout(DEADLINE, peer.read_line(&mut frame)).await??;
        assert_eq!(frame, expected);
    }
    assert!(!matches!(*status.borrow(), OutputWorkerStatus::Failed(_)));
    worker.shutdown()?;
    Ok(())
}

#[test]
fn unsuccessful_datagram_keeps_the_last_sent_cache_and_resamples() -> Result<(), Box<dyn Error>> {
    let mut output = TCodeOutput::new([(AxisId::STROKE, 0.5)], TCode::new(4)?)?;
    let settings = FixedOutputSettings {
        offload_elapsed_time: true,
        send_dirty_values_only: true,
        additional_elapsed_ms: 0.0,
    };
    output.sample_values(|_| Ok::<_, io::Error>(0.2))?;
    assert_eq!(output.prepare_fixed(0.01, settings)?, "L02000\n");
    output.acknowledge_fixed();
    output.sample_values(|_| Ok::<_, io::Error>(0.8))?;
    assert_eq!(output.prepare_fixed(0.01, settings)?, "L07999\n");
    output.discard_fixed();
    output.sample_values(|_| Ok::<_, io::Error>(0.8))?;
    assert_eq!(output.prepare_fixed(0.01, settings)?, "L07999\n");
    output.discard_fixed();
    output.sample_values(|_| Ok::<_, io::Error>(0.2))?;
    assert_eq!(output.prepare_fixed(0.01, settings)?, "");
    Ok(())
}

struct Motion {
    synced: AtomicBool,
    value: AtomicU64,
    gestures: Mutex<Vec<String>>,
    symbols: Arc<NumberSymbols>,
}

impl Motion {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            synced: AtomicBool::new(false),
            value: AtomicU64::new(0.8_f64.to_bits()),
            gestures: Mutex::new(Vec::new()),
            symbols: Arc::new(NumberSymbols::default()),
        })
    }
}

impl FixedOutputState for Motion {
    type Error = io::Error;

    fn value(&self, _: AxisId) -> io::Result<f64> {
        assert!(self.synced.load(Ordering::Relaxed));
        Ok(f64::from_bits(self.value.load(Ordering::Relaxed)))
    }

    fn range(&self, _: AxisId) -> (f64, f64) {
        (0.2, 0.8)
    }

    fn enabled(&self, axis: AxisId) -> bool {
        axis == AxisId::STROKE
    }

    fn publish(&self, event: Gesture<'_>) -> io::Result<()> {
        self.gestures
            .lock()
            .map_err(|_| io::Error::other("gesture lock poisoned"))?
            .push(match event {
                Gesture::Button { name, pressed } => format!("{name}={pressed}"),
                Gesture::Axis { name, value, .. } => format!("{name}={value:.3}"),
            });
        Ok(())
    }

    fn parse_input_integer(&self, value: &str) -> io::Result<i32> {
        value
            .parse()
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
    }

    fn update_settings(&self) -> FixedOutputSettings {
        FixedOutputSettings {
            offload_elapsed_time: true,
            send_dirty_values_only: true,
            additional_elapsed_ms: 0.0,
        }
    }

    fn output_symbols(&self) -> Arc<NumberSymbols> {
        self.symbols.clone()
    }
}

impl OutputWorkerState for Motion {
    fn synchronize(&self) -> io::Result<()> {
        assert!(!self.synced.swap(true, Ordering::Relaxed));
        Ok(())
    }

    fn pacing(&self) -> OutputPacing {
        OutputPacing::default()
    }
}

#[tokio::test]
async fn connected_udp_sends_complete_frames_and_filters_the_input_peer()
-> Result<(), Box<dyn Error>> {
    let receiver = UdpSocket::bind("127.0.0.1:0").await?;
    let connection =
        UdpConnection::connect(&format!("localhost:{}", receiver.local_addr()?.port())).await?;
    let state = Motion::new();
    let worker = OutputWorker::start_udp(
        connection,
        vec![(AxisId::STROKE, 0.5), ("R0".parse()?, 0.5)],
        TCode::new(4)?,
        state.clone(),
    )?;
    let status = worker.subscribe();
    let mut datagram = [0; 256];
    let (count, source) = timeout(DEADLINE, receiver.recv_from(&mut datagram)).await??;
    assert_eq!(&datagram[..count], b"L06799\n");

    let unrelated = UdpSocket::bind("127.0.0.1:0").await?;
    unrelated.send_to(b"#UNRELATED:1\n", source).await?;
    receiver.send_to(b"#RESET:", source).await?;
    receiver
        .send_to(b"1\n#RESET:0\n@PRESSURE:65535\n$TRIM:-32768\n", source)
        .await?;
    let observed = timeout(DEADLINE, async {
        loop {
            {
                let gestures = state
                    .gestures
                    .lock()
                    .map_err(|_| io::Error::other("gesture lock poisoned"))?;
                if gestures.len() >= 4 {
                    return Ok::<_, io::Error>(gestures.clone());
                }
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await??;
    assert_eq!(
        observed,
        ["RESET=true", "RESET=false", "PRESSURE=1.000", "TRIM=0.000"]
    );

    state.value.store(0.2_f64.to_bits(), Ordering::Relaxed);
    let (count, _) = timeout(DEADLINE, receiver.recv_from(&mut datagram)).await??;
    assert_eq!(&datagram[..count], b"L03200\n");
    worker.shutdown()?;
    assert_eq!(*status.borrow(), OutputWorkerStatus::Disconnected);
    state.value.store(0.7_f64.to_bits(), Ordering::Relaxed);
    assert!(
        timeout(
            Duration::from_millis(150),
            receiver.recv_from(&mut datagram)
        )
        .await
        .is_err()
    );
    Ok(())
}

#[tokio::test]
async fn unterminated_udp_input_stops_the_worker_without_growing_unbounded()
-> Result<(), Box<dyn Error>> {
    let receiver = UdpSocket::bind("127.0.0.1:0").await?;
    let connection = UdpConnection::connect(&receiver.local_addr()?.to_string()).await?;
    let worker = OutputWorker::start_udp(
        connection,
        vec![(AxisId::STROKE, 0.5)],
        TCode::new(4)?,
        Motion::new(),
    )?;
    let mut status = worker.subscribe();
    let mut datagram = [0; 256];
    let (_, source) = timeout(DEADLINE, receiver.recv_from(&mut datagram)).await??;
    // macOS refuses to send a datagram over 9216 bytes by default
    // (net.inet.udp.maxdgram), so nine smaller ones exceed the 65535 limit.
    let unterminated = vec![b'x'; 8_000];
    for _ in 0..9 {
        receiver.send_to(&unterminated, source).await?;
    }
    let failed = timeout(
        DEADLINE,
        status.wait_for(|status| matches!(status, OutputWorkerStatus::Failed(_))),
    )
    .await??;
    let OutputWorkerStatus::Failed(message) = &*failed else {
        return Err(io::Error::other("missing UDP failure status").into());
    };
    assert!(message.contains("unterminated TCode"));
    let message = message.clone();
    drop(failed);
    let error = worker
        .shutdown()
        .err()
        .ok_or_else(|| io::Error::other("missing UDP shutdown error"))?;
    assert_eq!(&*message, error.to_string());
    Ok(())
}

#[tokio::test]
async fn udp_output_survives_an_offline_peer_and_samples_the_current_position_on_return()
-> Result<(), Box<dyn Error>> {
    let receiver = UdpSocket::bind("127.0.0.1:0").await?;
    let address = receiver.local_addr()?;
    let connection = UdpConnection::connect(&address.to_string()).await?;
    let state = Motion::new();
    let worker = OutputWorker::start_udp(
        connection,
        vec![(AxisId::STROKE, 0.5)],
        TCode::new(4)?,
        state.clone(),
    )?;
    let status = worker.subscribe();
    let mut datagram = [0; 256];
    timeout(DEADLINE, receiver.recv_from(&mut datagram)).await??;
    drop(receiver);
    for value in [0.2_f64, 0.7, 0.3, 0.6, 0.4] {
        state.value.store(value.to_bits(), Ordering::Relaxed);
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
    assert!(matches!(
        *status.borrow(),
        OutputWorkerStatus::Connected { .. }
    ));
    let receiver = UdpSocket::bind(address).await?;
    state.value.store(0.2_f64.to_bits(), Ordering::Relaxed);
    let (count, _) = timeout(DEADLINE, receiver.recv_from(&mut datagram)).await??;
    assert_eq!(&datagram[..count], b"L03200\n");
    worker.shutdown()?;
    Ok(())
}
