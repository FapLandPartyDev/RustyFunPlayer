//! The receiving side: listens on the first free Funlink port and keeps the
//! peers whose announcements are still fresh, and, while the user lets it,
//! the peers of the local network that [`lan`](super::lan) hears.

use std::{
    collections::{BTreeMap, HashMap},
    convert::Infallible,
    io,
    net::{IpAddr, Ipv4Addr, SocketAddr},
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant},
};

use http_body_util::{BodyExt, Full, Limited};
use hyper::{
    Method, Request, Response, StatusCode,
    body::{Bytes, Incoming},
    header,
    service::service_fn,
};
use hyper_util::rt::{TokioIo, TokioTimer};
use serde::{Deserialize, Serialize};
use serde_json::Map;
use tokio::{net::TcpListener, sync::watch};
use tokio_util::sync::CancellationToken;

use super::{
    Announcement, EXPIRY, HubReply, MAX_BODY, PeerState,
    lan::{self, LanOptions, LanPorts},
};
use crate::loopback::same_user;

/// Requests for one peer closer together than this are refused.
const MIN_REQUEST_GAP: Duration = Duration::from_millis(200);
const MAX_PEERS: usize = 64;
/// The most entries the hub keeps from the local network.
const MAX_LAN_PEERS: usize = 64;
/// The most entries the hub keeps from one address of the local network.
const MAX_PEERS_PER_ADDRESS: usize = 8;
/// A peer on the local network gets a status at most this often.
const STATUS_GAP: Duration = Duration::from_secs(1);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HubInfo {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
}

/// A peer whose last announcement has not expired.
#[derive(Clone, Debug, PartialEq)]
pub struct Peer {
    pub announcement: Announcement,
    pub seen: Instant,
    /// The source address of a peer on the local network, which its
    /// endpoints name as their host; `None` for a peer on this machine,
    /// which announces over loopback HTTP.
    pub address: Option<IpAddr>,
}

/// What the hub keeps a peer by: its address on the local network, or none,
/// and its ID.
pub(super) type Key = (Option<IpAddr>, String);

/// How a record of the local network arrived.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Transport {
    Mdns,
    Beacon,
}

/// What the hub keeps about an entry of the local network beside its peer.
#[derive(Debug, Default)]
struct LanEntry {
    /// When each transport last brought a record, for the 200 ms gap.
    mdns: Option<Instant>,
    beacon: Option<Instant>,
    /// The `ext` of the last beacon record, which DNS-SD cannot carry.
    beacon_ext: Map<String, serde_json::Value>,
    /// When the peer last got a status.
    status: Option<Instant>,
}

impl LanEntry {
    fn heard(&mut self, transport: Transport) -> &mut Option<Instant> {
        match transport {
            Transport::Mdns => &mut self.mdns,
            Transport::Beacon => &mut self.beacon,
        }
    }
}

#[derive(Default)]
struct Registry {
    peers: BTreeMap<Key, Peer>,
    /// States the owner set per peer, such as connected or dismissed.
    states: HashMap<Key, PeerState>,
    requests: HashMap<Key, Instant>,
    lan: HashMap<Key, LanEntry>,
}

impl Registry {
    fn remove(&mut self, key: &Key) -> bool {
        self.states.remove(key);
        self.lan.remove(key);
        self.peers.remove(key).is_some()
    }
}

pub(super) struct Shared {
    info: HubInfo,
    supported: Vec<String>,
    port: u16,
    registry: Mutex<Registry>,
    peers: watch::Sender<Vec<Peer>>,
}

impl Shared {
    fn registry(&self) -> std::sync::MutexGuard<'_, Registry> {
        self.registry.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn publish(&self, registry: &Registry) {
        self.peers
            .send_replace(registry.peers.values().cloned().collect());
    }

    fn state(&self, registry: &Registry, key: &Key, announcement: &Announcement) -> PeerState {
        if let Some(state) = registry.states.get(key) {
            return *state;
        }
        let usable = announcement
            .services
            .iter()
            .any(|service| self.supported.contains(&service.protocol));
        if usable {
            PeerState::Available
        } else {
            PeerState::Unsupported
        }
    }

    fn reply(&self, state: PeerState) -> HubReply {
        HubReply {
            hub: self.info.clone(),
            supported: self.supported.clone(),
            state,
        }
    }

    /// Takes `record`, heard from `address` over `transport`, with its hosts
    /// already replaced. Returns the status to send back when the record
    /// came by beacon and the peer is due one.
    pub(super) fn hear_lan(
        &self,
        address: IpAddr,
        mut record: Announcement,
        transport: Transport,
        now: Instant,
    ) -> Option<HubReply> {
        let mut registry = self.registry();
        // A peer on this machine that also announces to the local network
        // is offered once, through loopback.
        let local = (None, record.id.clone());
        if registry
            .peers
            .get(&local)
            .is_some_and(|peer| peer.announcement.session == record.session)
        {
            return None;
        }
        // A peer on several networks, such as Wi-Fi and Ethernet, is heard
        // from each address; the same launch from another address only
        // shows that the entry heard first is alive.
        let twin = registry.peers.iter_mut().find(|((from, id), peer)| {
            from.is_some_and(|from| from != address)
                && *id == record.id
                && peer.announcement.session == record.session
        });
        if let Some((_, peer)) = twin {
            peer.seen = now;
            return None;
        }
        let key = (Some(address), record.id.clone());
        if !registry.peers.contains_key(&key) {
            let lan = registry.peers.keys().filter(|(from, _)| from.is_some());
            let (all, same) = lan.fold((0, 0), |(all, same), (from, _)| {
                (all + 1, same + usize::from(*from == Some(address)))
            });
            if all >= MAX_LAN_PEERS || same >= MAX_PEERS_PER_ADDRESS {
                return None;
            }
        }
        let entry = registry.lan.entry(key.clone()).or_default();
        let last = entry.heard(transport);
        if last.is_some_and(|at| now.saturating_duration_since(at) < MIN_REQUEST_GAP) {
            return None;
        }
        *last = Some(now);
        match transport {
            Transport::Beacon => entry.beacon_ext.clone_from(&record.ext),
            Transport::Mdns => {
                if entry.beacon.is_some() {
                    record.ext.clone_from(&entry.beacon_ext);
                }
            }
        }
        let status = transport == Transport::Beacon
            && entry
                .status
                .is_none_or(|at| now.saturating_duration_since(at) >= STATUS_GAP);
        if status {
            entry.status = Some(now);
        }
        // A restarted peer starts without the state of its previous session.
        if registry
            .peers
            .get(&key)
            .is_some_and(|peer| peer.announcement.session != record.session)
        {
            registry.states.remove(&key);
        }
        let state = self.state(&registry, &key, &record);
        let changed = registry
            .peers
            .get(&key)
            .is_none_or(|peer| peer.announcement != record);
        registry.peers.insert(
            key,
            Peer {
                announcement: record,
                seen: now,
                address: Some(address),
            },
        );
        if changed {
            self.publish(&registry);
        }
        status.then(|| self.reply(state))
    }

    /// Forgets the peers and requests older than [`EXPIRY`] at `now`, and
    /// the beacon's `ext` of peers whose beacon went quiet that long.
    fn expire(&self, now: Instant) {
        let mut registry = self.registry();
        let before = registry.peers.len();
        registry
            .peers
            .retain(|_, peer| now.saturating_duration_since(peer.seen) < EXPIRY);
        registry
            .requests
            .retain(|_, at| now.saturating_duration_since(*at) < EXPIRY);
        let mut changed = registry.peers.len() != before;
        // The beacon's `ext` stays only while the beacon still announces.
        let Registry { peers, lan, .. } = &mut *registry;
        lan.retain(|key, entry| {
            if entry
                .beacon
                .is_some_and(|at| now.saturating_duration_since(at) >= EXPIRY)
            {
                entry.beacon = None;
                entry.beacon_ext.clear();
                if let Some(peer) = peers.get_mut(key)
                    && !peer.announcement.ext.is_empty()
                {
                    peer.announcement.ext.clear();
                    changed = true;
                }
            }
            peers.contains_key(key)
        });
        if changed {
            let Registry { peers, states, .. } = &mut *registry;
            // A peer that comes back starts without its old state.
            states.retain(|key, _| peers.contains_key(key));
            self.publish(&registry);
        }
    }

    /// Forgets the entry `id` of `address`, when `session` is its session or
    /// not known.
    /// A bye that names the session also removes the entry of that launch
    /// heard first from another address.
    pub(super) fn lan_bye(&self, address: IpAddr, id: &str, session: Option<&str>) {
        let mut registry = self.registry();
        let own = (Some(address), id.to_owned());
        let key = registry
            .peers
            .iter()
            .find(|(key, peer)| match session {
                None => **key == own,
                Some(session) => {
                    key.0.is_some() && key.1 == id && peer.announcement.session == session
                }
            })
            .map(|(key, _)| key.clone());
        if let Some(key) = key
            && registry.remove(&key)
        {
            self.publish(&registry);
        }
    }

    /// Forgets every peer of the local network.
    fn forget_lan(&self) {
        let mut registry = self.registry();
        let keys: Vec<Key> = registry
            .peers
            .keys()
            .filter(|(address, _)| address.is_some())
            .cloned()
            .collect();
        registry.lan.clear();
        if !keys.is_empty() {
            for key in &keys {
                registry.remove(key);
            }
            self.publish(&registry);
        }
    }
}

/// The local network listener while it runs.
#[derive(Debug)]
struct LanTask {
    stop: CancellationToken,
    search: Arc<tokio::sync::Notify>,
}

/// A running hub. Dropping it stops listening.
pub struct Hub {
    shared: Arc<Shared>,
    stop: CancellationToken,
    runtime: tokio::runtime::Handle,
    lan: Mutex<Option<LanTask>>,
}

impl std::fmt::Debug for Hub {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Hub")
            .field("port", &self.shared.port)
            .finish_non_exhaustive()
    }
}

impl Hub {
    /// Listens on the first free port of `ports` on 127.0.0.1.
    pub async fn start(info: HubInfo, supported: Vec<String>, ports: &[u16]) -> io::Result<Self> {
        let mut last = io::Error::new(io::ErrorKind::AddrInUse, "no Funlink port is free");
        let mut bound = None;
        for &port in ports {
            match TcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, port))).await {
                Ok(listener) => {
                    bound = Some(listener);
                    break;
                }
                Err(error) => last = error,
            }
        }
        let listener = bound.ok_or(last)?;
        let port = listener.local_addr()?.port();
        let (peers, _) = watch::channel(Vec::new());
        let shared = Arc::new(Shared {
            info,
            supported,
            port,
            registry: Mutex::default(),
            peers,
        });
        let stop = CancellationToken::new();
        tokio::spawn(serve(listener, shared.clone(), stop.clone()));
        tokio::spawn(expire(shared.clone(), stop.clone()));
        Ok(Self {
            shared,
            stop,
            runtime: tokio::runtime::Handle::current(),
            lan: Mutex::default(),
        })
    }

    pub fn port(&self) -> u16 {
        self.shared.port
    }

    /// The live peers, republished on every change.
    pub fn subscribe(&self) -> watch::Receiver<Vec<Peer>> {
        self.shared.peers.subscribe()
    }

    /// Reports `state` to the peer `id` of `address`, `None` for this
    /// machine, in its next reply; `None` returns to the state the hub
    /// derives from its supported protocols.
    pub fn set_state(&self, address: Option<IpAddr>, id: &str, state: Option<PeerState>) {
        let mut registry = self.shared.registry();
        let key = (address, id.to_owned());
        match state {
            Some(state) => registry.states.insert(key, state),
            None => registry.states.remove(&key),
        };
    }

    /// Also listens for peers on the local network, through DNS-SD and the
    /// beacon, replacing a listener already running. Fails when a socket
    /// cannot be bound.
    pub fn start_lan(&self, options: LanOptions) -> io::Result<LanPorts> {
        self.stop_lan();
        let stop = self.stop.child_token();
        let search = Arc::new(tokio::sync::Notify::new());
        let ports = {
            let _runtime = self.runtime.enter();
            lan::start(self.shared.clone(), options, stop.clone(), search.clone())?
        };
        *self.lan.lock().unwrap_or_else(PoisonError::into_inner) = Some(LanTask { stop, search });
        Ok(ports)
    }

    /// Stops listening on the local network and forgets its peers.
    pub fn stop_lan(&self) {
        let task = self
            .lan
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some(task) = task {
            task.stop.cancel();
            self.shared.forget_lan();
        }
    }

    /// Whether the hub listens on the local network.
    pub fn lan_running(&self) -> bool {
        self.lan
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_some()
    }

    /// Asks the local network for its peers now, as when the user searches
    /// again.
    pub fn search(&self) {
        if let Some(task) = &*self.lan.lock().unwrap_or_else(PoisonError::into_inner) {
            task.search.notify_one();
        }
    }
}

#[cfg(test)]
impl Shared {
    /// A hub's state without its sockets, supporting `tcode-udp`.
    pub(super) fn for_tests() -> Self {
        Self {
            info: HubInfo {
                id: "hub".into(),
                name: "Hub".into(),
                version: None,
            },
            supported: vec![super::TCODE_UDP_PROTOCOL.into()],
            port: 0,
            registry: Mutex::default(),
            peers: watch::channel(Vec::new()).0,
        }
    }

    /// The peers it keeps now.
    pub(super) fn snapshot(&self) -> Vec<Peer> {
        self.registry().peers.values().cloned().collect()
    }
}

impl Drop for Hub {
    fn drop(&mut self) {
        self.stop.cancel();
    }
}

async fn expire(shared: Arc<Shared>, stop: CancellationToken) {
    loop {
        tokio::select! {
            () = stop.cancelled() => return,
            () = tokio::time::sleep(Duration::from_secs(1)) => {}
        }
        shared.expire(Instant::now());
    }
}

async fn serve(listener: TcpListener, shared: Arc<Shared>, stop: CancellationToken) {
    loop {
        let (stream, peer) = tokio::select! {
            () = stop.cancelled() => return,
            accepted = listener.accept() => match accepted {
                Ok(accepted) => accepted,
                // Out of descriptors, the listener stays readable; pause
                // instead of spinning until a connection closes.
                Err(_) => {
                    tokio::select! {
                        () = stop.cancelled() => return,
                        () = tokio::time::sleep(Duration::from_millis(100)) => continue,
                    }
                }
            },
        };
        if stream
            .local_addr()
            .is_ok_and(|local| !same_user(peer, local))
        {
            continue;
        }
        let shared = shared.clone();
        let stop = stop.clone();
        tokio::spawn(async move {
            let service = service_fn(move |request| {
                let shared = shared.clone();
                async move { Ok::<_, Infallible>(respond(request, &shared).await) }
            });
            let connection = hyper::server::conn::http1::Builder::new()
                .timer(TokioTimer::new())
                .header_read_timeout(Duration::from_secs(5))
                .serve_connection(TokioIo::new(stream), service);
            tokio::pin!(connection);
            tokio::select! {
                () = stop.cancelled() => connection.as_mut().graceful_shutdown(),
                _ = connection.as_mut() => return,
            }
            let _ = connection.await;
        });
    }
}

type Reply = Response<Full<Bytes>>;

fn reply(status: StatusCode, body: Vec<u8>) -> Reply {
    let json = !body.is_empty();
    let mut response = Response::new(Full::new(Bytes::from(body)));
    *response.status_mut() = status;
    if json {
        response.headers_mut().insert(
            header::CONTENT_TYPE,
            header::HeaderValue::from_static("application/json"),
        );
    }
    response
}

fn error(status: StatusCode, code: &str, message: impl Into<String>) -> Reply {
    #[derive(Serialize)]
    struct Problem<'a> {
        code: &'a str,
        message: String,
    }
    let problem = Problem {
        code,
        message: message.into(),
    };
    reply(status, serde_json::to_vec(&problem).unwrap_or_default())
}

/// Only loopback names the hub listens on; anything else is DNS rebinding.
fn host_allowed(request: &Request<Incoming>, port: u16) -> bool {
    let Some(host) = request
        .headers()
        .get(header::HOST)
        .and_then(|host| host.to_str().ok())
    else {
        return false;
    };
    ["127.0.0.1", "localhost", "[::1]"]
        .iter()
        .any(|name| host.eq_ignore_ascii_case(&format!("{name}:{port}")))
}

async fn respond(request: Request<Incoming>, shared: &Shared) -> Reply {
    if !host_allowed(&request, shared.port) {
        return error(
            StatusCode::FORBIDDEN,
            "forbidden",
            "the Host header is not allowed",
        );
    }
    // Browsers always send Origin. This hub accepts native peers only, so a
    // web page cannot make it prompt.
    if request.headers().contains_key(header::ORIGIN) {
        return error(
            StatusCode::FORBIDDEN,
            "forbidden",
            "browser peers are not accepted",
        );
    }
    let path = request.uri().path().to_owned();
    if request.method() != Method::POST
        || !matches!(path.as_str(), "/funlink/v1/announce" | "/funlink/v1/bye")
    {
        return error(StatusCode::NOT_FOUND, "not_found", "unknown Funlink path");
    }
    let body = match Limited::new(request.into_body(), MAX_BODY).collect().await {
        Ok(body) => body.to_bytes(),
        Err(_) => {
            return error(
                StatusCode::PAYLOAD_TOO_LARGE,
                "too_large",
                "the body exceeds 96 KiB",
            );
        }
    };
    if path == "/funlink/v1/bye" {
        bye(&body, shared)
    } else {
        announce(&body, shared)
    }
}

fn announce(body: &[u8], shared: &Shared) -> Reply {
    let announcement = match serde_json::from_slice::<Announcement>(body) {
        Ok(announcement) => announcement,
        Err(parse) => {
            return error(
                StatusCode::BAD_REQUEST,
                "invalid_announce",
                parse.to_string(),
            );
        }
    };
    if let Err(message) = announcement.validate() {
        return error(StatusCode::BAD_REQUEST, "invalid_announce", message);
    }
    let mut registry = shared.registry();
    let now = Instant::now();
    let key: Key = (None, announcement.id.clone());
    if registry
        .requests
        .get(&key)
        .is_some_and(|at| now.duration_since(*at) < MIN_REQUEST_GAP)
    {
        return error(
            StatusCode::TOO_MANY_REQUESTS,
            "rate_limited",
            "announce less often",
        );
    }
    let local = registry
        .peers
        .keys()
        .filter(|(address, _)| address.is_none())
        .count();
    if !registry.peers.contains_key(&key) && local >= MAX_PEERS {
        return error(
            StatusCode::TOO_MANY_REQUESTS,
            "rate_limited",
            "too many peers",
        );
    }
    registry.requests.insert(key.clone(), now);
    // A restarted peer starts without the state of its previous session.
    if registry
        .peers
        .get(&key)
        .is_some_and(|peer| peer.announcement.session != announcement.session)
    {
        registry.states.remove(&key);
    }
    // The same launch heard on the local network is offered through
    // loopback only.
    let twins: Vec<Key> = registry
        .peers
        .iter()
        .filter(|((address, id), peer)| {
            address.is_some()
                && *id == announcement.id
                && peer.announcement.session == announcement.session
        })
        .map(|(key, _)| key.clone())
        .collect();
    for twin in &twins {
        registry.remove(twin);
    }
    let state = shared.state(&registry, &key, &announcement);
    // Removing a twin needs no separate publish: the loopback entry of its
    // launch cannot exist yet, since the twin would have been ignored then.
    let changed = registry
        .peers
        .get(&key)
        .is_none_or(|peer| peer.announcement != announcement);
    registry.peers.insert(
        key,
        Peer {
            announcement,
            seen: now,
            address: None,
        },
    );
    if changed {
        shared.publish(&registry);
    }
    reply(
        StatusCode::OK,
        serde_json::to_vec(&shared.reply(state)).unwrap_or_default(),
    )
}

fn bye(body: &[u8], shared: &Shared) -> Reply {
    #[derive(Deserialize)]
    struct Bye {
        id: String,
        session: String,
    }
    let Ok(bye) = serde_json::from_slice::<Bye>(body) else {
        return error(
            StatusCode::BAD_REQUEST,
            "invalid_announce",
            "bye needs id and session",
        );
    };
    let mut registry = shared.registry();
    let key = (None, bye.id);
    let matches = registry
        .peers
        .get(&key)
        .is_some_and(|peer| peer.announcement.session == bye.session);
    if matches {
        registry.peers.remove(&key);
        registry.states.remove(&key);
        shared.publish(&registry);
    }
    reply(StatusCode::NO_CONTENT, Vec::new())
}

#[cfg(test)]
mod tests {
    use std::net::IpAddr;

    use super::*;
    use crate::sources::funlink::{Service, TCODE_UDP_PROTOCOL};

    fn shared() -> Shared {
        Shared::for_tests()
    }

    fn record(id: &str, session: &str) -> Announcement {
        Announcement {
            id: id.into(),
            session: session.into(),
            name: "SR6".into(),
            version: None,
            icon: None,
            services: vec![Service {
                protocol: TCODE_UDP_PROTOCOL.into(),
                endpoint: "udp://10.0.0.2:8000".into(),
                features: Vec::new(),
            }],
            ext: Map::new(),
        }
    }

    fn address(last: u8) -> IpAddr {
        IpAddr::from([10, 0, 0, last])
    }

    fn names(shared: &Shared) -> Vec<String> {
        shared
            .registry()
            .peers
            .values()
            .map(|peer| peer.announcement.name.clone())
            .collect()
    }

    #[test]
    fn a_record_one_gap_later_is_heard_and_beacons_get_a_status_once_a_second() {
        let shared = shared();
        let start = Instant::now();
        let first = record("sr6", "aaaaaaaa");
        assert!(
            shared
                .hear_lan(address(2), first.clone(), Transport::Beacon, start)
                .is_some()
        );
        let mut renamed = first.clone();
        renamed.name = "Renamed".into();
        let soon = start + MIN_REQUEST_GAP - Duration::from_millis(1);
        assert!(
            shared
                .hear_lan(address(2), renamed.clone(), Transport::Beacon, soon)
                .is_none()
        );
        assert_eq!(names(&shared), ["SR6"]);
        // Exactly one gap later counts, but the status waits for its own gap.
        let gap = start + MIN_REQUEST_GAP;
        assert!(
            shared
                .hear_lan(address(2), renamed.clone(), Transport::Beacon, gap)
                .is_none()
        );
        assert_eq!(names(&shared), ["Renamed"]);
        // DNS-SD records never get a status.
        assert!(
            shared
                .hear_lan(
                    address(2),
                    first.clone(),
                    Transport::Mdns,
                    start + STATUS_GAP
                )
                .is_none()
        );
        assert!(
            shared
                .hear_lan(address(2), first, Transport::Beacon, start + STATUS_GAP)
                .is_some()
        );
    }

    #[test]
    fn a_bye_removes_only_the_entry_it_names() {
        let shared = shared();
        let now = Instant::now();
        shared.hear_lan(address(2), record("a", "aaaaaaaa"), Transport::Beacon, now);
        shared.hear_lan(address(2), record("b", "bbbbbbbb"), Transport::Beacon, now);
        shared.hear_lan(address(3), record("a", "cccccccc"), Transport::Beacon, now);
        let count = |shared: &Shared| shared.registry().peers.len();
        // Without a session only the entry of that address and ID goes.
        shared.lan_bye(address(4), "a", None);
        shared.lan_bye(address(2), "c", None);
        assert_eq!(count(&shared), 3);
        shared.lan_bye(address(2), "a", None);
        assert_eq!(count(&shared), 2);
        assert!(
            shared
                .registry()
                .peers
                .contains_key(&(Some(address(3)), "a".into()))
        );
        // With a session it goes from whichever address heard that launch,
        // but only with the same ID and session.
        shared.lan_bye(address(9), "a", Some("aaaaaaaa"));
        shared.lan_bye(address(9), "b", Some("cccccccc"));
        assert_eq!(count(&shared), 2);
        shared.lan_bye(address(9), "a", Some("cccccccc"));
        assert_eq!(count(&shared), 1);
    }

    #[test]
    fn a_bye_with_a_session_leaves_the_loopback_entry() {
        let shared = shared();
        let now = Instant::now();
        let local = record("a", "aaaaaaaa");
        shared.registry().peers.insert(
            (None, "a".into()),
            Peer {
                announcement: local,
                seen: now,
                address: None,
            },
        );
        shared.lan_bye(address(2), "a", Some("aaaaaaaa"));
        assert_eq!(shared.registry().peers.len(), 1);
    }

    #[test]
    fn expiry_forgets_quiet_peers_requests_and_beacon_ext() {
        let shared = shared();
        let start = Instant::now();
        let mut with_ext = record("a", "aaaaaaaa");
        with_ext.ext.insert("org.example".into(), true.into());
        shared.hear_lan(address(2), with_ext, Transport::Beacon, start);
        shared
            .registry()
            .requests
            .insert((None, "local".into()), start);
        shared.expire(start + EXPIRY - Duration::from_millis(1));
        {
            let registry = shared.registry();
            assert_eq!(registry.peers.len(), 1);
            assert_eq!(registry.requests.len(), 1);
        }
        // DNS-SD keeps the entry alive; the beacon's ext goes with the beacon.
        let later = start + EXPIRY - Duration::from_millis(1);
        shared.hear_lan(address(2), record("a", "aaaaaaaa"), Transport::Mdns, later);
        assert!(
            shared
                .registry()
                .peers
                .values()
                .all(|peer| !peer.announcement.ext.is_empty())
        );
        let mut published = shared.peers.subscribe();
        published.mark_unchanged();
        shared.expire(start + EXPIRY);
        {
            let registry = shared.registry();
            assert_eq!(registry.peers.len(), 1);
            assert!(registry.requests.is_empty());
            assert!(
                registry
                    .peers
                    .values()
                    .all(|peer| peer.announcement.ext.is_empty())
            );
        }
        assert!(published.has_changed().unwrap_or(false));
        published.mark_unchanged();
        shared.expire(later + EXPIRY);
        assert!(shared.registry().peers.is_empty());
        assert!(published.has_changed().unwrap_or(false));
    }
}
