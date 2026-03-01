//! The emulator announced through Funlink on the local network, heard by the
//! real hub of RustyFunPlayer, and played on by its real UDP and TCP output
//! workers: the path of an offer card for a TCode device with Wi-Fi.
//!
//! The hub listens on free ports and asks the emulator's beacon port at
//! `127.0.0.1` directly, as for an address entered in the settings, so the
//! query and the answer stay unicast and the test needs neither multicast
//! nor the standard ports.

#![cfg(target_os = "linux")]

use std::{
    error::Error,
    io::{BufRead, BufReader},
    net::{Ipv4Addr, SocketAddr},
    process::{Child, Command, Stdio},
    sync::Arc,
    time::Duration,
};

use nix::{
    sys::signal::{Signal, kill},
    unistd::Pid,
};
use rfp_adapters::{
    outputs::{
        tcode_worker::{FixedOutputState, OutputPacing, OutputWorker, OutputWorkerState},
        tcp_output::TcpOutputConnector,
        udp::UdpConnection,
    },
    sources::funlink::{
        Hub, HubInfo, LanOptions, Peer, TCODE_TCP_PROTOCOL, TCODE_UDP_PROTOCOL, endpoint_socket,
    },
};
use rfp_core::{
    axis::AxisId,
    number::culture::NumberSymbols,
    output::FixedOutputSettings,
    tcode::{TCode, input::Gesture},
};
use rfp_sr6_emu::{funlink::Record, transport::Kind};
use serde_json::Value;

type TestResult<T = ()> = Result<T, Box<dyn Error + Send + Sync>>;

/// Holds the stroke axis at 80 % of its range, `L07999` in four digits.
struct Held;

impl FixedOutputState for Held {
    type Error = std::io::Error;

    fn value(&self, _: AxisId) -> std::io::Result<f64> {
        Ok(0.8)
    }

    fn range(&self, _: AxisId) -> (f64, f64) {
        (0.0, 1.0)
    }

    fn enabled(&self, axis: AxisId) -> bool {
        axis == AxisId::STROKE
    }

    fn publish(&self, _: Gesture<'_>) -> std::io::Result<()> {
        Ok(())
    }

    fn parse_input_integer(&self, value: &str) -> std::io::Result<i32> {
        value
            .parse()
            .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))
    }

    fn update_settings(&self) -> FixedOutputSettings {
        FixedOutputSettings {
            offload_elapsed_time: true,
            send_dirty_values_only: true,
            additional_elapsed_ms: 0.0,
        }
    }

    fn output_symbols(&self) -> Arc<NumberSymbols> {
        Arc::default()
    }
}

impl OutputWorkerState for Held {
    fn synchronize(&self) -> std::io::Result<()> {
        Ok(())
    }

    fn pacing(&self) -> OutputPacing {
        OutputPacing::default()
    }
}

/// A UDP port that was free a moment ago.
fn free_udp_port() -> std::io::Result<u16> {
    Ok(std::net::UdpSocket::bind("127.0.0.1:0")?
        .local_addr()?
        .port())
}

struct Emulator(Child);

impl Emulator {
    fn start(arguments: &[String]) -> TestResult<(Self, Value)> {
        let mut child = Command::new(env!("CARGO_BIN_EXE_rfp-sr6-emu"))
            .args(arguments)
            .stdout(Stdio::piped())
            .spawn()?;
        let stdout = child.stdout.take().ok_or("no stdout")?;
        let mut line = String::new();
        BufReader::new(stdout).read_line(&mut line)?;
        let ready: Value = serde_json::from_str(&line)?;
        if ready["event"] != "ready" {
            return Err(format!("emulator did not start: {line}").into());
        }
        Ok((Self(child), ready))
    }

    /// SIGINT: says goodbye, writes the report and exits.
    fn stop(mut self) -> TestResult {
        let pid = i32::try_from(self.0.id())?;
        kill(Pid::from_raw(pid), Signal::SIGINT)?;
        let status = self.0.wait()?;
        if !status.success() {
            return Err(format!("emulator exited with {status}").into());
        }
        Ok(())
    }
}

impl Drop for Emulator {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// The peers until `test` holds for them, or the last ones after a while.
async fn until(
    peers: &mut tokio::sync::watch::Receiver<Vec<Peer>>,
    test: impl Fn(&[Peer]) -> bool,
) -> Vec<Peer> {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(15);
    loop {
        let live = peers.borrow_and_update().clone();
        if test(&live) {
            return live;
        }
        if tokio::time::timeout_at(deadline, peers.changed())
            .await
            .is_err()
        {
            return live;
        }
    }
}

fn emulator_peer<'a>(peers: &'a [Peer], id: &str) -> Option<&'a Peer> {
    peers
        .iter()
        .find(|peer| peer.announcement.id == id && peer.address.is_some())
}

/// The bound port of the emulator's `kind` transport in its ready line.
fn bound_port(ready: &Value, kind: &str) -> TestResult<u16> {
    let address: SocketAddr = ready[kind]
        .as_str()
        .ok_or_else(|| format!("no {kind} endpoint in {ready}"))?
        .parse()?;
    Ok(address.port())
}

async fn hub(beacon: u16) -> TestResult<(Hub, rfp_adapters::sources::funlink::LanPorts)> {
    let hub = Hub::start(
        HubInfo {
            id: "hub".into(),
            name: "RustyFunPlayer".into(),
            version: None,
        },
        vec![TCODE_UDP_PROTOCOL.into(), TCODE_TCP_PROTOCOL.into()],
        &[0],
    )
    .await?;
    let ports = hub.start_lan(LanOptions {
        hosts: vec![SocketAddr::from((Ipv4Addr::LOCALHOST, beacon))],
        beacon_port: 0,
        mdns_port: 0,
    })?;
    Ok((hub, ports))
}

#[tokio::test(flavor = "multi_thread")]
async fn the_announced_emulator_is_offered_and_played_on() -> TestResult {
    let work = tempfile::tempdir()?;
    let wire = work.path().join("wire.jsonl");
    let report = work.path().join("report.json");
    let beacon = free_udp_port()?;
    let mdns = free_udp_port()?;
    let (emulator, ready) = Emulator::start(&[
        "--udp".into(),
        "127.0.0.1:0".into(),
        "--tcp".into(),
        "127.0.0.1:0".into(),
        "--funlink".into(),
        "SR6 emulator".into(),
        "--funlink-id".into(),
        "sr6-emu-test".into(),
        "--funlink-port".into(),
        beacon.to_string(),
        "--funlink-mdns-port".into(),
        mdns.to_string(),
        "--wire".into(),
        wire.display().to_string(),
        "--report".into(),
        report.display().to_string(),
    ])?;
    let udp_port = bound_port(&ready, "udp")?;
    let tcp_port = bound_port(&ready, "tcp")?;

    // The hub asks the emulator's beacon port and hears its answer, with
    // the host replaced by the address it came from.
    let (hub, _) = hub(beacon).await?;
    let mut peers = hub.subscribe();
    let live = until(&mut peers, |live| {
        emulator_peer(live, "sr6-emu-test").is_some()
    })
    .await;
    let peer = emulator_peer(&live, "sr6-emu-test").ok_or("the emulator was not heard")?;
    assert_eq!(peer.address, Some(Ipv4Addr::LOCALHOST.into()));
    assert_eq!(peer.announcement.name, "SR6 emulator");
    let endpoint = |protocol: &str| {
        peer.announcement
            .services
            .iter()
            .find(|service| service.protocol == protocol)
            .and_then(|service| endpoint_socket(&service.endpoint))
    };
    let udp = endpoint(TCODE_UDP_PROTOCOL).ok_or("no tcode-udp service")?;
    let tcp = endpoint(TCODE_TCP_PROTOCOL).ok_or("no tcode-tcp service")?;
    assert_eq!(udp, ("127.0.0.1".to_owned(), udp_port));
    assert_eq!(tcp, ("127.0.0.1".to_owned(), tcp_port));

    // The real outputs reach the emulator at what the hub heard.
    let connection = UdpConnection::connect(&format!("{}:{}", udp.0, udp.1)).await?;
    let udp_worker = OutputWorker::start_udp(
        connection,
        vec![(AxisId::STROKE, 0.5)],
        TCode::new(4)?,
        Arc::new(Held),
    )?;
    let connection = TcpOutputConnector::default()
        .connect(format!("{}:{}", tcp.0, tcp.1), Some(Duration::from_secs(5)))
        .await?;
    let tcp_worker = OutputWorker::start_tcp(
        connection,
        vec![(AxisId::STROKE, 0.5)],
        TCode::new(4)?,
        Arc::new(Held),
    )?;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    let heard = |transport: &str| -> TestResult<bool> {
        let text = std::fs::read_to_string(&wire).unwrap_or_default();
        for line in text.lines() {
            let entry: Value = serde_json::from_str(line)?;
            if entry["transport"] == transport && entry["data"] == "L07999\n" {
                return Ok(true);
            }
        }
        Ok(false)
    };
    while !(heard("udp")? && heard("tcp")?) {
        if tokio::time::Instant::now() > deadline {
            let text = std::fs::read_to_string(&wire).unwrap_or_default();
            return Err(format!("L07999 not received over UDP and TCP:\n{text}").into());
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    // Let the stroke reach the commanded position.
    tokio::time::sleep(Duration::from_millis(300)).await;
    udp_worker.shutdown()?;
    tcp_worker.shutdown()?;

    // Its goodbye, sent straight to the hub that asked, removes it.
    emulator.stop()?;
    let live = until(&mut peers, |live| {
        emulator_peer(live, "sr6-emu-test").is_none()
    })
    .await;
    assert!(emulator_peer(&live, "sr6-emu-test").is_none());
    let report: Value = serde_json::from_str(&std::fs::read_to_string(&report)?)?;
    let stroke = &report["axes"]["L0"];
    assert!(
        stroke["max"].as_u64().is_some_and(|max| max >= 7900),
        "the stroke did not move: {report}"
    );
    assert!(stroke["max_abs_velocity"].as_u64() > Some(0), "{report}");
    Ok(())
}

/// The DNS-SD response the emulator sends is read by the hub, with the
/// host replaced and the services intact, and its goodbye removes it.
#[tokio::test(flavor = "multi_thread")]
async fn the_hub_reads_the_emulator_dns_sd_records() -> TestResult {
    let (hub, ports) = hub(free_udp_port()?).await?;
    let mut peers = hub.subscribe();
    let record = Record::new(
        "SR6 emulator",
        "sr6-emu-mdns",
        &[(Kind::Udp, 8000), (Kind::Tcp, 8001), (Kind::Ws, 8080)],
    );
    let socket = tokio::net::UdpSocket::bind("127.0.0.1:0").await?;
    socket
        .send_to(
            &record.mdns_response(15, &[Ipv4Addr::LOCALHOST]),
            (Ipv4Addr::LOCALHOST, ports.mdns),
        )
        .await?;
    let live = until(&mut peers, |live| {
        emulator_peer(live, "sr6-emu-mdns").is_some()
    })
    .await;
    let peer = emulator_peer(&live, "sr6-emu-mdns").ok_or("the record was not heard")?;
    assert_eq!(peer.announcement.session, record.session);
    let services: Vec<(&str, &str)> = peer
        .announcement
        .services
        .iter()
        .map(|service| (service.protocol.as_str(), service.endpoint.as_str()))
        .collect();
    assert_eq!(
        services,
        [
            ("tcode-udp", "udp://127.0.0.1:8000"),
            ("tcode-tcp", "tcp://127.0.0.1:8001"),
            ("tcode-ws", "ws://127.0.0.1:8080/"),
        ]
    );
    socket
        .send_to(
            &record.mdns_response(0, &[Ipv4Addr::LOCALHOST]),
            (Ipv4Addr::LOCALHOST, ports.mdns),
        )
        .await?;
    let live = until(&mut peers, |live| {
        emulator_peer(live, "sr6-emu-mdns").is_none()
    })
    .await;
    assert!(emulator_peer(&live, "sr6-emu-mdns").is_none());
    Ok(())
}
