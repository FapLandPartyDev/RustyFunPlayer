//! Funlink on the local network: the emulator announces its TCP, UDP and
//! WebSocket transports as `tcode-tcp`, `tcode-udp` and `tcode-ws` services,
//! like a TCode device with Wi-Fi, so a hub such as RustyFunPlayer offers to
//! connect it. See the "Local network" section of `docs/FUNLINK.md`.
//!
//! It runs on a thread of its own with blocking sockets: the beacon, sent to
//! `239.255.37.20` and the broadcast address every 5 seconds and answering
//! queries, and a DNS-SD responder for `_funlink._udp.local`.

use std::{
    collections::HashMap,
    io,
    net::{IpAddr, Ipv4Addr, SocketAddr, SocketAddrV4, UdpSocket},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

use serde_json::{Value, json};
use socket2::{Domain, Protocol, SockRef, Socket, Type};

/// The beacon's port, unless `FUNLINK_LAN_PORT` names another.
pub const LAN_PORT: u16 = 37420;
pub const LAN_PORT_VARIABLE: &str = "FUNLINK_LAN_PORT";
pub const MDNS_PORT: u16 = 5353;
const BEACON_GROUP: Ipv4Addr = Ipv4Addr::new(239, 255, 37, 20);
const MDNS_GROUP: Ipv4Addr = Ipv4Addr::new(224, 0, 0, 251);
const ANNOUNCE_INTERVAL: Duration = Duration::from_secs(5);
/// Answers wait a random 20 to 120 milliseconds, so the answers of many
/// peers spread out.
const ANSWER_DELAY_MS: std::ops::RangeInclusive<u64> = 20..=120;
/// One source gets at most one answer this often.
const ANSWER_GAP: Duration = Duration::from_secs(1);
/// Hubs that queried this recently also get the bye directly.
const HUB_MEMORY: Duration = Duration::from_secs(15);
const SERVICE: [&str; 3] = ["_funlink", "_udp", "local"];
const TYPE_A: u16 = 1;
const TYPE_PTR: u16 = 12;
const TYPE_TXT: u16 = 16;
const TYPE_SRV: u16 = 33;
const TYPE_ANY: u16 = 255;
/// The class IN with the cache-flush bit, for the records only this peer
/// owns.
const CLASS_UNIQUE: u16 = 0x8001;
const CLASS_IN: u16 = 1;

/// What the emulator announces.
#[derive(Clone, Debug)]
pub struct Record {
    pub id: String,
    pub session: String,
    pub name: String,
    /// Protocol and endpoint of each service, with the host `0.0.0.0`.
    pub services: Vec<(String, String)>,
}

impl Record {
    /// The record's services for the emulator's bound `ports`.
    pub fn new(name: &str, id: &str, ports: &[(crate::transport::Kind, u16)]) -> Self {
        use crate::transport::Kind;
        let services = ports
            .iter()
            .filter_map(|(kind, port)| match kind {
                Kind::Udp => Some(("tcode-udp".to_owned(), format!("udp://0.0.0.0:{port}"))),
                Kind::Tcp => Some(("tcode-tcp".to_owned(), format!("tcp://0.0.0.0:{port}"))),
                Kind::Ws => Some(("tcode-ws".to_owned(), format!("ws://0.0.0.0:{port}/"))),
                Kind::Pty | Kind::Unix => None,
            })
            .take(8)
            .collect();
        let mut session = [0_u8; 8];
        if let Ok(mut random) = std::fs::File::open("/dev/urandom") {
            let _ = io::Read::read_exact(&mut random, &mut session);
        }
        Self {
            id: id.to_owned(),
            session: session.iter().map(|byte| format!("{byte:02x}")).collect(),
            name: name.to_owned(),
            services,
        }
    }

    /// The beacon `announce` datagram.
    pub fn announce(&self) -> Vec<u8> {
        let services: Vec<Value> = self
            .services
            .iter()
            .map(|(protocol, endpoint)| json!({"protocol": protocol, "endpoint": endpoint}))
            .collect();
        serde_json::to_vec(&json!({
            "funlink": 1,
            "type": "announce",
            "id": self.id,
            "session": self.session,
            "name": self.name,
            "version": env!("CARGO_PKG_VERSION"),
            "services": services,
        }))
        .unwrap_or_default()
    }

    fn bye(&self) -> Vec<u8> {
        serde_json::to_vec(&json!({
            "funlink": 1,
            "type": "bye",
            "id": self.id,
            "session": self.session,
        }))
        .unwrap_or_default()
    }

    /// The DNS-SD instance name: the display name cut to 54 bytes, a space
    /// and the session's first 8 characters.
    fn instance(&self) -> String {
        let mut name = self.name.clone();
        while name.len() > 54 {
            name.pop();
        }
        format!("{name} {}", &self.session[..self.session.len().min(8)])
    }

    fn txt(&self) -> Vec<String> {
        let mut txt = vec![
            "v=1".to_owned(),
            format!("id={}", self.id),
            format!("s={}", self.session),
            format!("n={}", self.name),
            format!("ver={}", env!("CARGO_PKG_VERSION")),
        ];
        for (index, (protocol, endpoint)) in self.services.iter().enumerate() {
            txt.push(format!("p{index}={protocol} {endpoint}"));
        }
        txt
    }

    /// A DNS-SD response: the PTR record as the answer and the SRV, TXT and
    /// A records as additional records, all with `ttl`; 0 says goodbye.
    pub fn mdns_response(&self, ttl: u32, addresses: &[Ipv4Addr]) -> Vec<u8> {
        let service: Vec<&str> = SERVICE.to_vec();
        let instance_label = self.instance();
        let instance: Vec<&str> = std::iter::once(instance_label.as_str())
            .chain(SERVICE)
            .collect();
        let target_label = format!("funlink-{}", self.session);
        let target = [target_label.as_str(), "local"];
        let addresses: Vec<Ipv4Addr> = addresses
            .iter()
            .copied()
            .filter(|address| !address.is_unspecified())
            .collect();
        let mut packet = vec![0, 0, 0x84, 0, 0, 0, 0, 1, 0, 0];
        let additional = 2 + u16::try_from(addresses.len()).unwrap_or(0);
        packet.extend_from_slice(&additional.to_be_bytes());
        let mut rdata = Vec::new();
        write_name(&mut rdata, &instance);
        record(&mut packet, &service, TYPE_PTR, CLASS_IN, ttl, &rdata);
        let port = self
            .services
            .first()
            .and_then(|(_, endpoint)| endpoint.rsplit(':').next())
            .and_then(|port| port.trim_end_matches('/').parse::<u16>().ok())
            .unwrap_or(0);
        let mut srv = vec![0, 0, 0, 0];
        srv.extend_from_slice(&port.to_be_bytes());
        write_name(&mut srv, &target);
        record(&mut packet, &instance, TYPE_SRV, CLASS_UNIQUE, ttl, &srv);
        let mut txt = Vec::new();
        for entry in self.txt() {
            let bytes = &entry.as_bytes()[..entry.len().min(255)];
            txt.push(u8::try_from(bytes.len()).unwrap_or(255));
            txt.extend_from_slice(bytes);
        }
        record(&mut packet, &instance, TYPE_TXT, CLASS_UNIQUE, ttl, &txt);
        for address in addresses {
            let ttl = if ttl == 0 { 0 } else { 120 };
            record(
                &mut packet,
                &target,
                TYPE_A,
                CLASS_UNIQUE,
                ttl,
                &address.octets(),
            );
        }
        packet
    }
}

fn write_name(packet: &mut Vec<u8>, labels: &[&str]) {
    for label in labels {
        let bytes = &label.as_bytes()[..label.len().min(63)];
        packet.push(u8::try_from(bytes.len()).unwrap_or(63));
        packet.extend_from_slice(bytes);
    }
    packet.push(0);
}

fn record(packet: &mut Vec<u8>, name: &[&str], kind: u16, class: u16, ttl: u32, data: &[u8]) {
    write_name(packet, name);
    packet.extend_from_slice(&kind.to_be_bytes());
    packet.extend_from_slice(&class.to_be_bytes());
    packet.extend_from_slice(&ttl.to_be_bytes());
    packet.extend_from_slice(&u16::try_from(data.len()).unwrap_or(0).to_be_bytes());
    packet.extend_from_slice(data);
}

/// Whether `packet` is a DNS query that asks for `_funlink._udp.local`
/// PTR records.
pub fn asks_for_funlink(packet: &[u8]) -> bool {
    let number = |at: usize| {
        packet
            .get(at..at + 2)
            .map(|bytes| u16::from_be_bytes([bytes[0], bytes[1]]))
    };
    let (Some(flags), Some(questions)) = (number(2), number(4)) else {
        return false;
    };
    if flags & 0x8000 != 0 {
        return false;
    }
    let mut at = 12;
    for _ in 0..questions {
        let mut labels = Vec::new();
        loop {
            let Some(&length) = packet.get(at) else {
                return false;
            };
            // Questions of a query are not compressed in practice; a
            // pointer ends what this reads.
            if length == 0 || length >= 0xc0 {
                at += if length == 0 { 1 } else { 2 };
                break;
            }
            let Some(label) = packet.get(at + 1..at + 1 + usize::from(length)) else {
                return false;
            };
            labels.push(String::from_utf8_lossy(label).to_ascii_lowercase());
            at += 1 + usize::from(length);
        }
        let kind = number(at);
        at += 4;
        if labels == SERVICE && matches!(kind, Some(TYPE_PTR | TYPE_ANY)) {
            return true;
        }
    }
    false
}

/// Where the announcer sends and listens.
#[derive(Clone, Debug)]
pub struct Ports {
    pub beacon: u16,
    pub mdns: u16,
}

impl Ports {
    /// The standard ports, or the beacon port of `FUNLINK_LAN_PORT`.
    pub fn from_environment() -> Self {
        let beacon = std::env::var(LAN_PORT_VARIABLE)
            .ok()
            .and_then(|port| port.trim().parse().ok())
            .filter(|port| *port != 0)
            .unwrap_or(LAN_PORT);
        Self {
            beacon,
            mdns: MDNS_PORT,
        }
    }
}

/// The running announcer. [`Announcer::stop`] says goodbye.
#[derive(Debug)]
pub struct Announcer {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Announcer {
    pub fn start(record: Record, ports: Ports) -> io::Result<Self> {
        let beacon = shared_socket(ports.beacon)?;
        let mdns = shared_socket(ports.mdns)?;
        let sender = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
        sender.set_broadcast(true)?;
        sender.set_multicast_loop_v4(true)?;
        sender.bind(&SocketAddr::from((Ipv4Addr::UNSPECIFIED, 0)).into())?;
        let sender: UdpSocket = sender.into();
        for socket in [&beacon, &mdns, &sender] {
            socket.set_nonblocking(true)?;
        }
        let stop = Arc::new(AtomicBool::new(false));
        let running = Peer {
            record,
            ports,
            beacon,
            mdns,
            sender,
            interfaces: Vec::new(),
            answered: HashMap::new(),
            hubs: HashMap::new(),
        };
        let flag = stop.clone();
        let thread = std::thread::Builder::new()
            .name("funlink".into())
            .spawn(move || running.run(&flag))?;
        Ok(Self {
            stop,
            thread: Some(thread),
        })
    }

    /// Says goodbye on both transports and stops.
    pub fn stop(mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn shared_socket(port: u16) -> io::Result<UdpSocket> {
    let socket = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
    socket.set_reuse_address(true)?;
    socket.set_reuse_port(true)?;
    socket.set_multicast_loop_v4(true)?;
    socket.bind(&SocketAddr::from((Ipv4Addr::UNSPECIFIED, port)).into())?;
    Ok(socket.into())
}

/// The IPv4 addresses of the interfaces that are up.
fn interfaces() -> Vec<Ipv4Addr> {
    use nix::net::if_::InterfaceFlags;
    let Ok(addresses) = nix::ifaddrs::getifaddrs() else {
        return vec![Ipv4Addr::UNSPECIFIED];
    };
    let mut found: Vec<Ipv4Addr> = addresses
        .filter(|interface| interface.flags.contains(InterfaceFlags::IFF_UP))
        .filter_map(|interface| Some(interface.address?.as_sockaddr_in()?.ip()))
        .collect();
    found.sort_unstable();
    found.dedup();
    found
}

struct Peer {
    record: Record,
    ports: Ports,
    beacon: UdpSocket,
    mdns: UdpSocket,
    sender: UdpSocket,
    interfaces: Vec<Ipv4Addr>,
    /// When each source last got an answer, by address and whether it
    /// asked over DNS-SD.
    answered: HashMap<(IpAddr, bool), Instant>,
    /// Hubs that queried, by their query's source, with when.
    hubs: HashMap<SocketAddr, Instant>,
}

impl Peer {
    fn run(mut self, stop: &AtomicBool) {
        let start = Instant::now();
        let mut next_announce = start;
        let mut mdns_announcements = 0;
        let mut buffer = vec![0; 9000];
        while !stop.load(Ordering::Relaxed) {
            let now = Instant::now();
            if now >= next_announce {
                self.join();
                self.send_beacon(&self.record.announce());
                // DNS-SD announces when it starts and a second later; then
                // it answers queries.
                if mdns_announcements < 2 {
                    self.send_mdns(15);
                    mdns_announcements += 1;
                }
                next_announce = now
                    + if mdns_announcements < 2 {
                        Duration::from_secs(1)
                    } else {
                        ANNOUNCE_INTERVAL
                    };
            }
            let mut idle = true;
            for socket in [Inbox::Beacon, Inbox::Sender, Inbox::Mdns] {
                let socket_ref = match socket {
                    Inbox::Beacon => &self.beacon,
                    Inbox::Sender => &self.sender,
                    Inbox::Mdns => &self.mdns,
                };
                if let Ok((length, from)) = socket_ref.recv_from(&mut buffer) {
                    idle = false;
                    let packet = buffer[..length].to_vec();
                    match socket {
                        Inbox::Mdns => self.on_mdns(&packet, from),
                        Inbox::Beacon | Inbox::Sender => self.on_beacon(&packet, from),
                    }
                }
            }
            if idle {
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        self.goodbye();
    }

    /// Joins both groups on interfaces that came up.
    fn join(&mut self) {
        for interface in interfaces() {
            if !self.interfaces.contains(&interface) {
                let _ = self.beacon.join_multicast_v4(&BEACON_GROUP, &interface);
                let _ = self.mdns.join_multicast_v4(&MDNS_GROUP, &interface);
                self.interfaces.push(interface);
            }
        }
    }

    fn to_group(&self, socket: &UdpSocket, group: Ipv4Addr, port: u16, packet: &[u8]) {
        for interface in &self.interfaces {
            if SockRef::from(socket).set_multicast_if_v4(interface).is_ok() {
                let _ = socket.send_to(packet, SocketAddrV4::new(group, port));
            }
        }
    }

    fn send_beacon(&self, packet: &[u8]) {
        self.to_group(&self.sender, BEACON_GROUP, self.ports.beacon, packet);
        let _ = self.sender.send_to(
            packet,
            SocketAddrV4::new(Ipv4Addr::BROADCAST, self.ports.beacon),
        );
    }

    fn send_mdns(&self, ttl: u32) {
        let packet = self.record.mdns_response(ttl, &self.interfaces);
        self.to_group(&self.mdns, MDNS_GROUP, self.ports.mdns, &packet);
    }

    /// Whether `source` may get an answer now, at most once a second for
    /// each transport.
    fn answer_due(&mut self, source: IpAddr, mdns: bool) -> bool {
        let now = Instant::now();
        if self
            .answered
            .get(&(source, mdns))
            .is_some_and(|at| now.duration_since(*at) < ANSWER_GAP)
        {
            return false;
        }
        self.answered.insert((source, mdns), now);
        true
    }

    fn on_beacon(&mut self, packet: &[u8], from: SocketAddr) {
        if packet.len() > 1200 {
            return;
        }
        let Ok(value) = serde_json::from_slice::<Value>(packet) else {
            return;
        };
        if value["funlink"] != 1 || value["type"] != "query" {
            return;
        }
        self.hubs.insert(from, Instant::now());
        if self.answer_due(from.ip(), false) {
            std::thread::sleep(answer_delay());
            let _ = self.sender.send_to(&self.record.announce(), from);
        }
    }

    fn on_mdns(&mut self, packet: &[u8], from: SocketAddr) {
        if !asks_for_funlink(packet) || !self.answer_due(from.ip(), true) {
            return;
        }
        std::thread::sleep(answer_delay());
        if from.port() == self.ports.mdns {
            self.send_mdns(15);
        } else {
            // A one-shot query from another port gets its answer directly
            // (RFC 6762, section 6.7).
            let packet = self.record.mdns_response(10, &self.interfaces);
            let _ = self.mdns.send_to(&packet, from);
        }
    }

    /// Says goodbye to the groups, and directly to the hubs that queried
    /// lately, which a test or another subnet may only reach that way.
    fn goodbye(&self) {
        let bye = self.record.bye();
        self.send_beacon(&bye);
        let now = Instant::now();
        for (hub, at) in &self.hubs {
            if now.duration_since(*at) < HUB_MEMORY {
                let _ = self.sender.send_to(&bye, hub);
            }
        }
        self.send_mdns(0);
    }
}

/// A delay in [`ANSWER_DELAY_MS`], from the clock's nanoseconds, which is
/// random enough to spread answers.
fn answer_delay() -> Duration {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| u64::from(since.subsec_nanos()));
    let span = ANSWER_DELAY_MS.end() - ANSWER_DELAY_MS.start() + 1;
    Duration::from_millis(ANSWER_DELAY_MS.start() + nanos % span)
}

/// The socket a packet arrived on.
#[derive(Clone, Copy)]
enum Inbox {
    Beacon,
    Sender,
    Mdns,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::Kind;

    #[test]
    fn records_list_the_network_transports() {
        let record = Record::new(
            "SR6",
            "sr6-emu",
            &[
                (Kind::Udp, 8000),
                (Kind::Tcp, 8001),
                (Kind::Ws, 8080),
                (Kind::Unix, 0),
            ],
        );
        assert_eq!(
            record.services,
            [
                ("tcode-udp".to_owned(), "udp://0.0.0.0:8000".to_owned()),
                ("tcode-tcp".to_owned(), "tcp://0.0.0.0:8001".to_owned()),
                ("tcode-ws".to_owned(), "ws://0.0.0.0:8080/".to_owned()),
            ]
        );
        assert_eq!(record.session.len(), 16);
        let announce: Value = serde_json::from_slice(&record.announce()).unwrap_or_default();
        assert_eq!(announce["type"], "announce");
        assert_eq!(announce["services"][1]["protocol"], "tcode-tcp");
        assert!(record.instance().starts_with("SR6 "));
        let response = record.mdns_response(15, &[Ipv4Addr::new(192, 168, 1, 20)]);
        assert!(response.windows(9).any(|window| window == b"\x08_funlink"));
        assert!(
            response
                .windows(31)
                .any(|window| window == b"p0=tcode-udp udp://0.0.0.0:8000")
        );
    }

    #[test]
    fn only_funlink_queries_are_answered() {
        let mut query = vec![0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0];
        write_name(&mut query, &SERVICE);
        query.extend_from_slice(&TYPE_PTR.to_be_bytes());
        query.extend_from_slice(&CLASS_IN.to_be_bytes());
        assert!(asks_for_funlink(&query));
        let mut other = vec![0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0];
        write_name(&mut other, &["_http", "_tcp", "local"]);
        other.extend_from_slice(&TYPE_PTR.to_be_bytes());
        other.extend_from_slice(&CLASS_IN.to_be_bytes());
        assert!(!asks_for_funlink(&other));
        query[2] = 0x84;
        assert!(!asks_for_funlink(&query));
    }
}
