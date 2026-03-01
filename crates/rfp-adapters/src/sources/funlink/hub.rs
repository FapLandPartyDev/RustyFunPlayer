//! The receiving side: listens on the first free Funlink port and keeps the
//! peers whose announcements are still fresh.

use std::{
    collections::{BTreeMap, HashMap},
    convert::Infallible,
    io,
    net::{Ipv4Addr, SocketAddr},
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
use tokio::{net::TcpListener, sync::watch};
use tokio_util::sync::CancellationToken;

use super::{Announcement, EXPIRY, HubReply, MAX_BODY, PeerState};
use crate::loopback::same_user;

/// Requests for one peer closer together than this are refused.
const MIN_REQUEST_GAP: Duration = Duration::from_millis(200);
const MAX_PEERS: usize = 64;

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
}

#[derive(Default)]
struct Registry {
    peers: BTreeMap<String, Peer>,
    /// States the owner set per peer ID, such as connected or dismissed.
    states: HashMap<String, PeerState>,
    requests: HashMap<String, Instant>,
}

struct Shared {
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

    fn state(&self, registry: &Registry, announcement: &Announcement) -> PeerState {
        if let Some(state) = registry.states.get(&announcement.id) {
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
}

/// A running hub. Dropping it stops listening.
pub struct Hub {
    shared: Arc<Shared>,
    stop: CancellationToken,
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
        Ok(Self { shared, stop })
    }

    pub fn port(&self) -> u16 {
        self.shared.port
    }

    /// The live peers, republished on every change.
    pub fn subscribe(&self) -> watch::Receiver<Vec<Peer>> {
        self.shared.peers.subscribe()
    }

    /// Reports `state` to the peer in its next reply; `None` returns to the
    /// state the hub derives from its supported protocols.
    pub fn set_state(&self, id: &str, state: Option<PeerState>) {
        let mut registry = self.shared.registry();
        match state {
            Some(state) => registry.states.insert(id.to_owned(), state),
            None => registry.states.remove(id),
        };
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
        let mut registry = shared.registry();
        let before = registry.peers.len();
        registry
            .peers
            .retain(|_, peer| peer.seen.elapsed() < EXPIRY);
        let now = Instant::now();
        registry
            .requests
            .retain(|_, at| now.duration_since(*at) < EXPIRY);
        if registry.peers.len() != before {
            let Registry { peers, states, .. } = &mut *registry;
            // A peer that comes back starts without its old state.
            states.retain(|id, _| peers.contains_key(id));
            shared.publish(&registry);
        }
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
    if registry
        .requests
        .get(&announcement.id)
        .is_some_and(|at| now.duration_since(*at) < MIN_REQUEST_GAP)
    {
        return error(
            StatusCode::TOO_MANY_REQUESTS,
            "rate_limited",
            "announce less often",
        );
    }
    if !registry.peers.contains_key(&announcement.id) && registry.peers.len() >= MAX_PEERS {
        return error(
            StatusCode::TOO_MANY_REQUESTS,
            "rate_limited",
            "too many peers",
        );
    }
    registry.requests.insert(announcement.id.clone(), now);
    // A restarted peer starts without the state of its previous session.
    if registry
        .peers
        .get(&announcement.id)
        .is_some_and(|peer| peer.announcement.session != announcement.session)
    {
        registry.states.remove(&announcement.id);
    }
    let state = shared.state(&registry, &announcement);
    let changed = registry
        .peers
        .get(&announcement.id)
        .is_none_or(|peer| peer.announcement != announcement);
    registry.peers.insert(
        announcement.id.clone(),
        Peer {
            announcement,
            seen: now,
        },
    );
    if changed {
        shared.publish(&registry);
    }
    let reply_body = HubReply {
        hub: shared.info.clone(),
        supported: shared.supported.clone(),
        state,
    };
    reply(
        StatusCode::OK,
        serde_json::to_vec(&reply_body).unwrap_or_default(),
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
    let matches = registry
        .peers
        .get(&bye.id)
        .is_some_and(|peer| peer.announcement.session == bye.session);
    if matches {
        registry.peers.remove(&bye.id);
        registry.states.remove(&bye.id);
        shared.publish(&registry);
    }
    reply(StatusCode::NO_CONTENT, Vec::new())
}
