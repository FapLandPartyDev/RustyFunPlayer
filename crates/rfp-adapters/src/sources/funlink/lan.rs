//! The hub on the local network: browses DNS-SD for `_funlink._udp.local`
//! and listens for the Funlink beacon, and feeds what it hears to the hub's
//! registry. RustyFunPlayer only listens here; it does not announce itself.
//!
//! See the "Local network" section of `docs/FUNLINK.md`.

use std::{
    collections::{HashMap, HashSet},
    io,
    net::{IpAddr, Ipv4Addr, SocketAddr, SocketAddrV4},
    sync::Arc,
    time::{Duration, Instant},
};

use serde::Serialize;
use serde_json::Value;
use socket2::{Domain, Protocol, SockRef, Socket, Type};
use tokio::{net::UdpSocket, sync::Notify};
use tokio_util::sync::CancellationToken;

use super::{
    Announcement, HubReply,
    hub::{Shared, Transport},
};

mod dns;

/// The beacon's UDP port.
pub const LAN_PORT: u16 = 37420;
/// Overrides the beacon's port, for tests.
pub const LAN_PORT_VARIABLE: &str = "FUNLINK_LAN_PORT";
const BEACON_GROUP: Ipv4Addr = Ipv4Addr::new(239, 255, 37, 20);
const MDNS_GROUP: Ipv4Addr = Ipv4Addr::new(224, 0, 0, 251);
/// The DNS-SD (mDNS) port.
pub const MDNS_PORT: u16 = 5353;
/// The largest beacon datagram and TXT record.
const MAX_RECORD: usize = 1200;
/// Room for any datagram, so a large one is seen as large.
const BUFFER: usize = 9000;
/// The DNS-SD query repeats this often after the first two.
const QUERY_INTERVAL: Duration = Duration::from_secs(5);
/// The second query follows the first after this.
const SECOND_QUERY: Duration = Duration::from_secs(1);

/// Where the hub listens on the local network and whom else it asks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LanOptions {
    /// Addresses the beacon query is also sent to, again with every DNS-SD
    /// query, which reaches peers on other subnets. See [`lan_host`].
    pub hosts: Vec<SocketAddr>,
    /// The beacon's port; 0 binds a free one, for tests.
    pub beacon_port: u16,
    /// The DNS-SD port; 0 binds a free one, for tests.
    pub mdns_port: u16,
}

impl LanOptions {
    /// The standard ports, or the beacon port of [`LAN_PORT_VARIABLE`], and
    /// the addresses of `hosts` that [`lan_host`] reads.
    pub fn new<S: AsRef<str>>(hosts: &[S]) -> Self {
        let beacon_port = std::env::var(LAN_PORT_VARIABLE)
            .ok()
            .and_then(|port| port.trim().parse::<u16>().ok())
            .filter(|port| *port != 0)
            .unwrap_or(LAN_PORT);
        let hosts = hosts
            .iter()
            .filter_map(|host| lan_host(host.as_ref(), beacon_port))
            .collect();
        Self {
            hosts,
            beacon_port,
            mdns_port: MDNS_PORT,
        }
    }
}

/// A host the user entered to ask directly: an IP address, which is asked on
/// `port`, or an address and port such as `192.168.2.40:37420` or
/// `[fd00::7]:37420`. `None` for anything else, such as a host name.
pub fn lan_host(text: &str, port: u16) -> Option<SocketAddr> {
    let text = text.trim();
    if let Ok(address) = text.parse::<SocketAddr>() {
        return Some(address);
    }
    let bare = text
        .strip_prefix('[')
        .and_then(|rest| rest.strip_suffix(']'))
        .unwrap_or(text);
    bare.parse::<IpAddr>()
        .ok()
        .map(|address| SocketAddr::new(address, port))
}

/// The ports the listener bound.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LanPorts {
    pub beacon: u16,
    pub mdns: u16,
    /// The random port queries and statuses are sent from, where answers
    /// to a query arrive.
    pub sender: u16,
}

struct Sockets {
    beacon: UdpSocket,
    sender: UdpSocket,
    mdns: UdpSocket,
}

/// Binds the sockets and starts listening until `stop`. Must run inside the
/// hub's runtime.
pub(super) fn start(
    shared: Arc<Shared>,
    options: LanOptions,
    stop: CancellationToken,
    search: Arc<Notify>,
) -> io::Result<LanPorts> {
    let beacon = UdpSocket::from_std(shared_socket(options.beacon_port)?.into())?;
    let mdns = UdpSocket::from_std(shared_socket(options.mdns_port)?.into())?;
    let sender = {
        let socket = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
        socket.set_nonblocking(true)?;
        socket.set_broadcast(true)?;
        socket.set_multicast_loop_v4(true)?;
        socket.bind(&SocketAddr::from((Ipv4Addr::UNSPECIFIED, 0)).into())?;
        UdpSocket::from_std(socket.into())?
    };
    let ports = LanPorts {
        beacon: beacon.local_addr()?.port(),
        mdns: mdns.local_addr()?.port(),
        sender: sender.local_addr()?.port(),
    };
    let sockets = Sockets {
        beacon,
        sender,
        mdns,
    };
    tokio::spawn(run(shared, sockets, options, ports, stop, search));
    Ok(ports)
}

/// A socket on `port` of every address that other programs, such as Avahi
/// or another hub, may share.
fn shared_socket(port: u16) -> io::Result<Socket> {
    let socket = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
    socket.set_reuse_address(true)?;
    #[cfg(all(unix, not(any(target_os = "solaris", target_os = "illumos"))))]
    socket.set_reuse_port(true)?;
    socket.set_nonblocking(true)?;
    socket.set_multicast_loop_v4(true)?;
    socket.bind(&SocketAddr::from((Ipv4Addr::UNSPECIFIED, port)).into())?;
    Ok(socket)
}

/// The IPv4 addresses of the interfaces that are up, loopback included so
/// peers on this machine are heard too. Without a way to list them, the
/// system's default interface.
fn interfaces() -> Vec<Ipv4Addr> {
    #[cfg(unix)]
    {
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
    #[cfg(not(unix))]
    vec![Ipv4Addr::UNSPECIFIED]
}

/// The interfaces the groups are joined on, refreshed with every DNS-SD
/// query so a network that comes up later is heard too.
#[derive(Default)]
struct Joined(HashSet<Ipv4Addr>);

impl Joined {
    fn refresh(&mut self, sockets: &Sockets) -> Vec<Ipv4Addr> {
        let current = interfaces();
        for interface in &current {
            if self.0.insert(*interface) {
                let _ = sockets.beacon.join_multicast_v4(BEACON_GROUP, *interface);
                let _ = sockets.mdns.join_multicast_v4(MDNS_GROUP, *interface);
            }
        }
        self.0.retain(|interface| current.contains(interface));
        current
    }
}

#[derive(Serialize)]
struct Query {
    funlink: u8,
    #[serde(rename = "type")]
    kind: &'static str,
}

const QUERY: Query = Query {
    funlink: 1,
    kind: "query",
};

#[derive(Serialize)]
struct Status<'a> {
    funlink: u8,
    #[serde(rename = "type")]
    kind: &'static str,
    id: &'a str,
    session: &'a str,
    #[serde(flatten)]
    reply: HubReply,
}

async fn run(
    shared: Arc<Shared>,
    sockets: Sockets,
    options: LanOptions,
    ports: LanPorts,
    stop: CancellationToken,
    search: Arc<Notify>,
) {
    let mut joined = Joined::default();
    let mut interfaces = joined.refresh(&sockets);
    let mut instances = Instances::default();
    let (mut beacon_buffer, mut sender_buffer, mut mdns_buffer) =
        (vec![0; BUFFER], vec![0; BUFFER], vec![0; BUFFER]);
    let start = tokio::time::Instant::now();
    let mut mdns_due = start;
    let mut mdns_sent = 0_u32;
    let mut beacon_due = Some(start);
    let mut beacon_sent = 0_u32;
    loop {
        let due = beacon_due.map_or(mdns_due, |beacon| beacon.min(mdns_due));
        tokio::select! {
            () = stop.cancelled() => return,
            () = search.notified() => {
                interfaces = joined.refresh(&sockets);
                send_beacon_query(&sockets.sender, &interfaces, &options, ports.beacon).await;
                send_mdns_query(&sockets.mdns, &interfaces, ports.mdns).await;
            }
            () = tokio::time::sleep_until(due) => {
                let now = tokio::time::Instant::now();
                if mdns_due <= now {
                    interfaces = joined.refresh(&sockets);
                    send_mdns_query(&sockets.mdns, &interfaces, ports.mdns).await;
                    // Announcements do not cross routers, so the addresses the
                    // user entered are asked again with every DNS-SD query.
                    if beacon_due.is_none() {
                        send_host_queries(&sockets.sender, &options).await;
                    }
                    mdns_sent += 1;
                    mdns_due = now + if mdns_sent == 1 { SECOND_QUERY } else { QUERY_INTERVAL };
                }
                if beacon_due.is_some_and(|beacon| beacon <= now) {
                    send_beacon_query(&sockets.sender, &interfaces, &options, ports.beacon).await;
                    beacon_sent += 1;
                    beacon_due = (beacon_sent == 1).then_some(now + SECOND_QUERY);
                }
            }
            received = sockets.beacon.recv_from(&mut beacon_buffer) => {
                if let Ok((length, from)) = received {
                    beacon(&shared, &sockets.sender, &beacon_buffer[..length], from).await;
                }
            }
            received = sockets.sender.recv_from(&mut sender_buffer) => {
                if let Ok((length, from)) = received {
                    beacon(&shared, &sockets.sender, &sender_buffer[..length], from).await;
                }
            }
            received = sockets.mdns.recv_from(&mut mdns_buffer) => {
                if let Ok((length, from)) = received {
                    mdns(&shared, &mut instances, &mdns_buffer[..length], from.ip());
                }
            }
        }
    }
}

/// Sends `packet` to `group` on every interface, or through the default
/// one when the interfaces are unknown.
async fn send_to_group(
    socket: &UdpSocket,
    interfaces: &[Ipv4Addr],
    group: Ipv4Addr,
    port: u16,
    packet: &[u8],
) {
    let target = SocketAddrV4::new(group, port);
    for interface in interfaces {
        if SockRef::from(socket).set_multicast_if_v4(interface).is_ok() {
            let _ = socket.send_to(packet, target).await;
        }
    }
}

async fn send_mdns_query(socket: &UdpSocket, interfaces: &[Ipv4Addr], port: u16) {
    send_to_group(socket, interfaces, MDNS_GROUP, port, &dns::query()).await;
}

async fn send_beacon_query(
    socket: &UdpSocket,
    interfaces: &[Ipv4Addr],
    options: &LanOptions,
    port: u16,
) {
    let Ok(packet) = serde_json::to_vec(&QUERY) else {
        return;
    };
    send_to_group(socket, interfaces, BEACON_GROUP, port, &packet).await;
    let _ = socket
        .send_to(&packet, SocketAddrV4::new(Ipv4Addr::BROADCAST, port))
        .await;
    send_host_queries(socket, options).await;
}

/// Sends the beacon query to the addresses the user entered.
async fn send_host_queries(socket: &UdpSocket, options: &LanOptions) {
    let Ok(packet) = serde_json::to_vec(&QUERY) else {
        return;
    };
    for host in &options.hosts {
        let _ = socket.send_to(&packet, *host).await;
    }
}

/// What a beacon datagram says.
#[derive(Debug, PartialEq)]
enum Beacon {
    Announce(Box<Announcement>),
    Bye {
        id: String,
        session: String,
    },
    /// A query or status from another hub, which this one ignores.
    Other,
}

/// The beacon datagram `data`, or `None` when it is not one.
fn read_beacon(data: &[u8]) -> Option<Beacon> {
    if data.len() > MAX_RECORD {
        return None;
    }
    let value: Value = serde_json::from_slice(data).ok()?;
    let object = value.as_object()?;
    if object.get("funlink")?.as_u64()? != 1 {
        return None;
    }
    match object.get("type")?.as_str()? {
        "announce" => serde_json::from_value(value)
            .ok()
            .map(|record| Beacon::Announce(Box::new(record))),
        "bye" => Some(Beacon::Bye {
            id: object.get("id")?.as_str()?.to_owned(),
            session: object.get("session")?.as_str()?.to_owned(),
        }),
        "query" | "status" => Some(Beacon::Other),
        _ => None,
    }
}

async fn beacon(shared: &Shared, sender: &UdpSocket, data: &[u8], from: SocketAddr) {
    let address = from.ip().to_canonical();
    if !allowed_source(address) {
        return;
    }
    match read_beacon(data) {
        Some(Beacon::Announce(record)) => {
            let Some(record) = lan_record(*record, address) else {
                return;
            };
            let (id, session) = (record.id.clone(), record.session.clone());
            let status = shared.hear_lan(address, record, Transport::Beacon, Instant::now());
            if let Some(reply) = status {
                let status = Status {
                    funlink: 1,
                    kind: "status",
                    id: &id,
                    session: &session,
                    reply,
                };
                if let Ok(packet) = serde_json::to_vec(&status) {
                    let _ = sender.send_to(&packet, from).await;
                }
            }
        }
        Some(Beacon::Bye { id, session }) => shared.lan_bye(address, &id, Some(&session)),
        Some(Beacon::Other) | None => {}
    }
}

/// The IDs of the DNS-SD instances heard, by address and instance name, so
/// a goodbye without its TXT record still finds its entry.
#[derive(Default)]
struct Instances(HashMap<(IpAddr, dns::Name), String>);

fn mdns(shared: &Shared, instances: &mut Instances, packet: &[u8], from: IpAddr) {
    let address = from.to_canonical();
    if !allowed_source(address) {
        return;
    }
    let Some(records) = dns::parse(packet) else {
        return;
    };
    let service = dns::service();
    // Bounds the names kept; a peer has few instances.
    if instances.0.len() > 1024 {
        instances.0.clear();
    }
    for record in &records {
        let dns::Record::Ptr { owner, target, ttl } = record else {
            continue;
        };
        if *owner != service {
            continue;
        }
        let txt = records.iter().find_map(|other| match other {
            dns::Record::Txt {
                owner,
                strings,
                length,
                ttl,
            } if owner == target => Some((strings, *length, *ttl)),
            _ => None,
        });
        let instance = (address, target.clone());
        let gone = *ttl == 0 || txt.is_some_and(|(_, _, ttl)| ttl == 0);
        if gone {
            let fields = txt.map(|(strings, _, _)| txt_fields(strings));
            let id = fields
                .as_ref()
                .and_then(|fields| fields.get("id").cloned())
                .or_else(|| instances.0.get(&instance).cloned());
            let session = fields.as_ref().and_then(|fields| fields.get("s").cloned());
            if let Some(id) = id {
                shared.lan_bye(address, &id, session.as_deref());
            }
            instances.0.remove(&instance);
            continue;
        }
        let Some((strings, length, _)) = txt else {
            continue;
        };
        if length > MAX_RECORD {
            continue;
        }
        let Some(record) = txt_record(strings).and_then(|record| lan_record(record, address))
        else {
            continue;
        };
        instances.0.insert(instance, record.id.clone());
        shared.hear_lan(address, record, Transport::Mdns, Instant::now());
    }
}

/// The keys and values of a TXT record, keys lowercased; the first of a
/// repeated key counts.
fn txt_fields(strings: &[Vec<u8>]) -> HashMap<String, String> {
    let mut fields = HashMap::new();
    for entry in strings {
        let Ok(entry) = std::str::from_utf8(entry) else {
            continue;
        };
        let (key, value) = entry.split_once('=').unwrap_or((entry, ""));
        if !key.is_empty() {
            fields
                .entry(key.to_ascii_lowercase())
                .or_insert_with(|| value.to_owned());
        }
    }
    fields
}

/// The record a TXT record describes, before its hosts are replaced.
fn txt_record(strings: &[Vec<u8>]) -> Option<Announcement> {
    let fields = txt_fields(strings);
    if fields.get("v")? != "1" {
        return None;
    }
    let mut services = Vec::new();
    for index in 0..8 {
        let Some(service) = fields.get(&format!("p{index}")) else {
            break;
        };
        let (protocol, endpoint) = service.split_once(' ')?;
        let features = fields
            .get(&format!("f{index}"))
            .map(|features| {
                features
                    .split(',')
                    .filter(|feature| !feature.is_empty())
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        services.push(super::Service {
            protocol: protocol.to_owned(),
            endpoint: endpoint.trim().to_owned(),
            features,
        });
    }
    Some(Announcement {
        id: fields.get("id")?.clone(),
        session: fields.get("s")?.clone(),
        name: fields.get("n")?.clone(),
        version: fields.get("ver").cloned(),
        icon: None,
        services,
        ext: serde_json::Map::new(),
    })
}

/// `record` as heard from `address`: every endpoint's host replaced with the
/// address, services without a network socket dropped, no icon. `None` when
/// no service is left or the record breaks a rule.
fn lan_record(mut record: Announcement, address: IpAddr) -> Option<Announcement> {
    record.icon = None;
    record.services.retain_mut(|service| {
        let Ok(mut endpoint) = url::Url::parse(&service.endpoint) else {
            // Invalid endpoints fail validation below.
            return true;
        };
        if matches!(endpoint.scheme(), "unix" | "serial" | "file") || !endpoint.has_host() {
            return false;
        }
        if endpoint.set_ip_host(address).is_ok() {
            service.endpoint = endpoint.into();
        }
        true
    });
    if record.services.is_empty() {
        return None;
    }
    record.validate_hosts(false).ok()?;
    Some(record)
}

/// Whether a packet from `address` may come from the local network:
/// loopback, private IPv4, link-local or unique local IPv6 addresses.
fn allowed_source(address: IpAddr) -> bool {
    match address.to_canonical() {
        IpAddr::V4(address) => {
            address.is_loopback() || address.is_private() || address.is_link_local()
        }
        IpAddr::V6(address) => {
            address.is_loopback() || address.is_unicast_link_local() || address.is_unique_local()
        }
    }
}

#[cfg(test)]
pub(super) use dns::tests::response as mdns_response;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_local_network_sources_are_heard() {
        for allowed in [
            "127.0.0.1",
            "10.1.2.3",
            "172.16.0.1",
            "172.31.255.255",
            "192.168.1.20",
            "169.254.3.4",
            "::1",
            "fe80::1",
            "fd12:3456::1",
            "::ffff:192.168.1.20",
        ] {
            assert!(
                allowed_source(allowed.parse().unwrap_or(IpAddr::V4(Ipv4Addr::UNSPECIFIED))),
                "{allowed}"
            );
        }
        for refused in [
            "8.8.8.8",
            "172.32.0.1",
            "100.64.0.1",
            "2001:db8::1",
            "::ffff:8.8.8.8",
            "0.0.0.0",
        ] {
            assert!(
                !allowed_source(refused.parse().unwrap_or(IpAddr::V4(Ipv4Addr::UNSPECIFIED))),
                "{refused}"
            );
        }
    }

    #[test]
    fn beacon_datagrams_must_follow_the_format() {
        assert_eq!(
            read_beacon(br#"{"funlink":1,"type":"query"}"#),
            Some(Beacon::Other)
        );
        assert_eq!(
            read_beacon(br#"{"funlink":1,"type":"bye","id":"a","session":"b"}"#),
            Some(Beacon::Bye {
                id: "a".into(),
                session: "b".into()
            })
        );
        assert_eq!(read_beacon(br#"{"funlink":2,"type":"query"}"#), None);
        assert_eq!(read_beacon(br#"{"funlink":1,"type":"hello"}"#), None);
        assert_eq!(read_beacon(br#"[1]"#), None);
        assert_eq!(read_beacon(b"not json"), None);
        let padded = format!(
            r#"{{"funlink":1,"type":"query","pad":"{}"}}"#,
            "x".repeat(MAX_RECORD)
        );
        assert_eq!(read_beacon(padded.as_bytes()), None);
        // Exactly the largest datagram still counts.
        let mut exact = br#"{"funlink":1,"type":"query","pad":""}"#.to_vec();
        exact.splice(35..35, std::iter::repeat_n(b'x', MAX_RECORD - exact.len()));
        assert_eq!(exact.len(), MAX_RECORD);
        assert_eq!(read_beacon(&exact), Some(Beacon::Other));
    }

    const TXT: [&str; 5] = [
        "v=1",
        "id=sr6",
        "s=f3a91c0e5b7d",
        "n=SR6",
        "p0=tcode-udp udp://0.0.0.0:8000",
    ];

    /// A goodbye that names the instance only, without its TXT record.
    fn bare_goodbye(instance: &str) -> Vec<u8> {
        let mut packet = mdns_response(instance, &[], 0);
        // Drop the TXT record: owner pointer, type, class, TTL and length.
        packet.truncate(packet.len() - 12);
        packet[11] = 0;
        packet
    }

    #[test]
    fn a_goodbye_without_txt_finds_its_entry_by_the_instance() {
        let shared = Shared::for_tests();
        let mut instances = Instances::default();
        let from: IpAddr = "192.168.1.20"
            .parse()
            .unwrap_or(IpAddr::V4(Ipv4Addr::LOCALHOST));
        mdns(
            &shared,
            &mut instances,
            &mdns_response("SR6 f3a91c0e", &TXT, 15),
            from,
        );
        assert_eq!(shared.snapshot().len(), 1);
        // A full table is cleared only once it grows past 1024 names.
        for index in 1..1024 {
            let name: dns::Name = vec![format!("other {index}").into_bytes()];
            instances.0.insert((from, name), format!("other-{index}"));
        }
        assert_eq!(instances.0.len(), 1024);
        mdns(&shared, &mut instances, &bare_goodbye("SR6 f3a91c0e"), from);
        assert!(shared.snapshot().is_empty());
    }

    #[test]
    fn a_txt_record_may_take_1200_bytes_but_no_more() {
        // TXT data of `size` bytes: the record's entries and filler entries.
        let txt = |size: usize| {
            let mut entries: Vec<String> = TXT.iter().map(ToString::to_string).collect();
            let mut used: usize = entries.iter().map(|entry| entry.len() + 1).sum();
            let mut index = 0;
            while used < size {
                let room = (size - used - 1).min(200);
                let entry = format!("x{index}={}", "a".repeat(room.saturating_sub(4)));
                let entry: String = entry.chars().take(room).collect();
                used += entry.len() + 1;
                entries.push(entry);
                index += 1;
            }
            assert_eq!(used, size);
            entries
        };
        let from = IpAddr::V4(Ipv4Addr::LOCALHOST);
        for (size, heard) in [(1200, true), (1201, false)] {
            let shared = Shared::for_tests();
            let entries = txt(size);
            let entries: Vec<&str> = entries.iter().map(String::as_str).collect();
            let packet = mdns_response("SR6 f3a91c0e", &entries, 15);
            mdns(&shared, &mut Instances::default(), &packet, from);
            assert_eq!(shared.snapshot().len(), usize::from(heard), "{size} bytes");
        }
    }

    #[test]
    fn a_txt_record_of_another_instance_is_not_used() {
        let shared = Shared::for_tests();
        let mut instances = Instances::default();
        let mut packet = mdns_response("SR6 f3a91c0e", &TXT, 15);
        // Point the TXT record's owner at the service name instead.
        let data: usize = TXT.iter().map(|entry| entry.len() + 1).sum();
        let owner = packet.len() - data - 12;
        packet[owner..owner + 2].copy_from_slice(&[0xc0, 12]);
        mdns(
            &shared,
            &mut instances,
            &packet,
            IpAddr::V4(Ipv4Addr::LOCALHOST),
        );
        assert!(shared.snapshot().is_empty());
    }

    #[test]
    fn hosts_are_replaced_and_local_services_dropped() -> Result<(), &'static str> {
        let record: Announcement = serde_json::from_str(
            r#"{"id":"sr6","session":"f3a91c0e5b7d","name":"SR6","icon":"data:image/png;base64,AAAA","services":[
                {"protocol":"tcode-udp","endpoint":"udp://0.0.0.0:8000"},
                {"protocol":"tcode-ws","endpoint":"ws://example.com:81/tcode"},
                {"protocol":"mpv-ipc","endpoint":"unix://127.0.0.1/run/mpv.sock"},
                {"protocol":"tcode-serial","endpoint":"serial://127.0.0.1/dev/ttyUSB0"}]}"#,
        )
        .map_err(|_| "record")?;
        let address: IpAddr = "192.168.1.20".parse().map_err(|_| "address")?;
        let heard = lan_record(record.clone(), address).ok_or("heard")?;
        assert_eq!(heard.icon, None);
        let endpoints: Vec<&str> = heard
            .services
            .iter()
            .map(|service| service.endpoint.as_str())
            .collect();
        assert_eq!(
            endpoints,
            ["udp://192.168.1.20:8000", "ws://192.168.1.20:81/tcode"]
        );
        let ipv6: IpAddr = "fd00::5".parse().map_err(|_| "address")?;
        let heard = lan_record(record.clone(), ipv6).ok_or("ipv6")?;
        assert_eq!(heard.services[0].endpoint, "udp://[fd00::5]:8000");
        let mut local = record;
        local.services.drain(..2);
        assert_eq!(lan_record(local, address), None);
        Ok(())
    }

    #[test]
    fn txt_records_describe_the_record() -> Result<(), &'static str> {
        let strings: Vec<Vec<u8>> = [
            "v=1",
            "id=sr6-a41c",
            "s=f3a91c0e5b7d",
            "n=SR6",
            "ver=1.2",
            "p0=tcode-udp udp://0.0.0.0:8000",
            "f0=a,b",
            "p1=tcode-ws ws://0.0.0.0:81/",
            "p3=ofs-ws ws://0.0.0.0:8080/ofs",
            "ID=ignored",
        ]
        .iter()
        .map(|entry| entry.as_bytes().to_vec())
        .collect();
        let record = txt_record(&strings).ok_or("record")?;
        assert_eq!(record.id, "sr6-a41c");
        assert_eq!(record.session, "f3a91c0e5b7d");
        assert_eq!(record.name, "SR6");
        assert_eq!(record.version.as_deref(), Some("1.2"));
        // Services stop at the first missing number.
        assert_eq!(record.services.len(), 2);
        assert_eq!(record.services[0].features, ["a", "b"]);
        let mut other = strings.clone();
        other[0] = b"v=2".to_vec();
        assert_eq!(txt_record(&other), None);
        Ok(())
    }
}
