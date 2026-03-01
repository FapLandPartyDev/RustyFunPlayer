//! A bridge between IVE's browser extension and the IVE Companion that lets
//! RustyFunPlayer play the videos IVE syncs, with every axis of their scripts.
//! See `docs/IVE.md`.
//!
//! The extension always connects to [`EXTENSION_PORT`], so the Companion
//! moves to another port and the bridge takes this one. Every message passes
//! through unchanged. The bridge reads the browser's playback and the script
//! the Companion loads, asks the page for the other axes of that script the
//! way the Companion reads pages, and offers all of it as an OFS WebSocket
//! server that RustyFunPlayer's OFS source connects to.

use std::{
    collections::HashMap,
    io,
    net::{Ipv4Addr, SocketAddr},
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::Duration,
};

use futures_util::{SinkExt, StreamExt};
use http_body_util::Empty;
use hyper::{Request, body::Bytes, header};
use serde_json::{Map, Value, json};
use tokio::{
    net::{TcpListener, TcpStream},
    sync::{mpsc, oneshot, watch},
    time::timeout,
};
use tokio_tungstenite::{connect_async, tungstenite::Message};

use crate::{
    http::HttpClient,
    inputs::web_pages::{self, PageGate},
    session_task::SourceTask,
};

pub mod companion;
mod feed;
mod scripts;
mod store;
#[cfg(test)]
mod tests;

use feed::Feed;
use scripts::{Candidate, anchors, axis_suffixes, siblings, split_axes, split_label};
use store::{Entry, Store};

/// The port the IVE extension connects to. It cannot be changed in IVE.
pub const EXTENSION_PORT: u16 = 47269;
/// Where the bridge expects the IVE Companion. The Companion also takes the
/// next port for its file server.
pub const COMPANION_PORT: u16 = 47279;
/// Where RustyFunPlayer's OFS source connects.
pub const FEED_PORT: u16 = 47278;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(2);
const PAGE_TIMEOUT: Duration = Duration::from_secs(20);
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(20);
/// The extension reads pages and files up to 32 MiB.
const MAX_SCRIPT: usize = 32 * 1024 * 1024;
const QUEUE: usize = 256;
/// Pages and scripts remembered for the running session.
const REMEMBERED: usize = 64;
/// The links of a page that may name scripts.
const LINKS: &str = "a[href*='.funscript'], a[href*='.FUNSCRIPT'], a.attachment";
/// Page requests of the bridge use IDs the Companion's never do.
const REQUEST_PREFIX: &str = "rfp-";
/// IVE's Chrome extensions, which the Companion admits by ID.
const CHROME_EXTENSIONS: [&str; 2] = [
    "chrome-extension://eaoceppbmjlcdfcampmnaaogckfkmjbo",
    "chrome-extension://padehmoffpbdnljplmfpkmmoeapgedob",
];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BridgeSettings {
    pub extension_port: u16,
    pub companion_port: u16,
    pub feed_port: u16,
}

impl Default for BridgeSettings {
    fn default() -> Self {
        Self {
            extension_port: EXTENSION_PORT,
            companion_port: COMPANION_PORT,
            feed_port: FEED_PORT,
        }
    }
}

/// What the bridge currently relays.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct BridgeStatus {
    /// Extension connections relayed to the Companion.
    pub extensions: usize,
    /// The Companion's version, once it said hello.
    pub companion: Option<String>,
}

/// A running bridge. Dropping it stops it.
#[derive(Debug)]
pub struct Bridge {
    task: SourceTask<io::Error>,
    status: watch::Receiver<BridgeStatus>,
    extension: SocketAddr,
    feed: SocketAddr,
}

impl Bridge {
    /// Takes both ports, or fails when another program holds one, such as
    /// the Companion still on the extension's port. `pages` decides about
    /// web pages that connect to either.
    pub async fn start(settings: BridgeSettings, pages: Arc<dyn PageGate>) -> io::Result<Self> {
        Self::start_with(settings, Store::user(), pages).await
    }

    async fn start_with(
        settings: BridgeSettings,
        store: Store,
        pages: Arc<dyn PageGate>,
    ) -> io::Result<Self> {
        let extensions = TcpListener::bind((Ipv4Addr::LOCALHOST, settings.extension_port)).await?;
        let clients = TcpListener::bind((Ipv4Addr::LOCALHOST, settings.feed_port)).await?;
        let extension = extensions.local_addr()?;
        let feed = clients.local_addr()?;
        let (sender, status) = watch::channel(BridgeStatus::default());
        let shared = Arc::new(Shared {
            companion: settings.companion_port,
            feed: Arc::new(Feed::default()),
            store,
            suffixes: axis_suffixes(),
            status: sender,
            unreachable: AtomicBool::new(false),
            pages: Mutex::default(),
            found: Mutex::default(),
            loaded: Mutex::default(),
            http: HttpClient::https().ok(),
            page_gate: pages.clone(),
        });
        let task = SourceTask::spawn(|stop| async move {
            let served = tokio::spawn(shared.feed.clone().serve(clients, pages, stop.clone()));
            loop {
                let stream = tokio::select! {
                    () = stop.cancelled() => break,
                    accepted = extensions.accept() => match accepted {
                        Ok((stream, _)) => stream,
                        Err(error) => {
                            log::warn!("The IVE bridge cannot accept the extension: {error}");
                            continue;
                        }
                    },
                };
                let shared = shared.clone();
                let stop = stop.clone();
                tokio::spawn(async move {
                    tokio::select! {
                        () = stop.cancelled() => {}
                        () = relay(shared, stream) => {}
                    }
                });
            }
            let _ = served.await;
            Ok(())
        });
        Ok(Self {
            task,
            status,
            extension,
            feed,
        })
    }

    pub fn status(&self) -> watch::Receiver<BridgeStatus> {
        self.status.clone()
    }

    /// The address the extension connects to.
    pub fn extension_address(&self) -> SocketAddr {
        self.extension
    }

    /// The OFS endpoint for RustyFunPlayer.
    pub fn feed_endpoint(&self) -> String {
        format!("ws://{}/ofs", self.feed)
    }

    pub async fn shutdown(self) {
        let _ = self.task.join().await;
    }
}

/// What the bridge learned from one page visit of a tab.
#[derive(Debug, Default)]
struct Visit {
    url: Option<url::Url>,
    /// The scripts the Companion's panel offered.
    offered: Vec<Candidate>,
}

#[derive(Debug)]
struct Shared {
    companion: u16,
    feed: Arc<Feed>,
    store: Store,
    suffixes: Vec<String>,
    status: watch::Sender<BridgeStatus>,
    /// Reported once until the Companion answers again.
    unreachable: AtomicBool,
    /// By tab and visit ID, as the extension numbers them.
    pages: Mutex<HashMap<(String, String), Visit>>,
    /// The scripts found together, by the address of the loaded script.
    found: Mutex<HashMap<String, Entry>>,
    /// The script the Companion has loaded.
    loaded: Mutex<Option<String>>,
    http: Option<HttpClient<Empty<Bytes>>>,
    /// Decides about web pages that connect.
    page_gate: Arc<dyn PageGate>,
}

/// Runs a page's links and one of its funscripts through the steps that pick
/// and split a video's scripts, for the `ive_page` fuzz target.
#[cfg(feature = "fuzz")]
pub fn fuzz_page(html: &str, script: &str) -> usize {
    let page = url::Url::parse("https://example.com/scripts/page.html").ok();
    let mut candidates = anchors(html, page.as_ref());
    candidates.extend(anchors(html, None));
    let Some(chosen) = candidates.first() else {
        return 0;
    };
    let (base, group) = siblings(chosen, &candidates, &axis_suffixes());
    let Ok(Value::Object(script)) = serde_json::from_str(script) else {
        return group.len();
    };
    group
        .iter()
        .map(|(suffix, _)| split_axes(&base, suffix.as_deref(), script.clone()).len())
        .sum()
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn key(tab: &Value, visit: &Value) -> (String, String) {
    (tab.to_string(), visit.to_string())
}

fn seconds(message: &Map<String, Value>) -> Option<f64> {
    let time = message.get("timeMs")?.as_f64()? / 1000.0;
    (time.is_finite() && time >= 0.0).then_some(time)
}

/// Hands a page's answer to the request that waits for it.
type Answer = oneshot::Sender<Map<String, Value>>;

/// Sends page requests to the extension and takes their answers out of the
/// stream before the Companion would see them.
#[derive(Clone, Debug)]
struct Page {
    extension: mpsc::Sender<Message>,
    pending: Arc<Mutex<HashMap<String, Answer>>>,
    next: Arc<AtomicU64>,
}

impl Page {
    async fn request(&self, tab: &Value, visit: &Value, request: Value) -> Result<String, String> {
        let id = format!(
            "{REQUEST_PREFIX}{}",
            self.next.fetch_add(1, Ordering::Relaxed)
        );
        let (sender, answer) = oneshot::channel();
        lock(&self.pending).insert(id.clone(), sender);
        let message = json!({
            "type": "pageRequest",
            "tabId": tab,
            "visitId": visit,
            "requestId": id,
            "request": request,
        });
        let sent = self
            .extension
            .send(Message::Text(message.to_string().into()))
            .await;
        if sent.is_err() {
            lock(&self.pending).remove(&id);
            return Err("the extension disconnected".to_owned());
        }
        let answer = timeout(PAGE_TIMEOUT, answer).await;
        lock(&self.pending).remove(&id);
        let answer = answer
            .map_err(|_| "the page did not answer".to_owned())?
            .map_err(|_| "the extension disconnected".to_owned())?;
        if let Some(error) = answer.get("error").and_then(Value::as_str) {
            return Err(error.to_owned());
        }
        answer
            .get("body")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .ok_or_else(|| "the page sent no body".to_owned())
    }

    /// Takes an answer to one of the bridge's requests.
    fn answer(&self, message: &Map<String, Value>) -> bool {
        let Some(id) = message.get("requestId").and_then(Value::as_str) else {
            return false;
        };
        if !id.starts_with(REQUEST_PREFIX) {
            return false;
        }
        match lock(&self.pending).remove(id) {
            Some(sender) => {
                let _ = sender.send(message.clone());
                true
            }
            None => false,
        }
    }
}

/// Counts a relayed extension connection while it lasts.
struct Relayed(Arc<Shared>);

impl Drop for Relayed {
    fn drop(&mut self) {
        self.0.status.send_modify(|status| {
            status.extensions = status.extensions.saturating_sub(1);
        });
        // The browser closed; the video no longer plays.
        self.0.feed.playing(false, None);
    }
}

/// Whether a page uses the extension's port without asking: IVE's extension,
/// as the Companion admits it. Firefox names each installed extension by a
/// random ID, so every Firefox extension passes. Other pages are asked about,
/// since the Companion's answers name the video playing and its scripts.
fn ive_extension(origin: &str) -> bool {
    CHROME_EXTENSIONS
        .iter()
        .any(|extension| origin.eq_ignore_ascii_case(extension))
        || origin
            .get(.."moz-extension://".len())
            .is_some_and(|scheme| scheme.eq_ignore_ascii_case("moz-extension://"))
}

async fn relay(shared: Arc<Shared>, stream: TcpStream) {
    let accepted = web_pages::accept_with(stream, ive_extension, shared.page_gate.as_ref()).await;
    let Some(extension) = accepted else {
        return;
    };
    let address = format!("ws://127.0.0.1:{}", shared.companion);
    let companion = match timeout(CONNECT_TIMEOUT, connect_async(address)).await {
        Ok(Ok((companion, _))) => companion,
        _ => {
            if !shared.unreachable.swap(true, Ordering::Relaxed) {
                log::warn!(
                    "The IVE Companion is not reachable on port {}; set its port there",
                    shared.companion
                );
            }
            let mut extension = extension;
            let _ = extension.close(None).await;
            return;
        }
    };
    if shared.unreachable.swap(false, Ordering::Relaxed) {
        log::info!("The IVE Companion is reachable again");
    }
    shared.status.send_modify(|status| status.extensions += 1);
    let _relayed = Relayed(shared.clone());
    let (mut extension_writer, mut extension_reader) = extension.split();
    let (mut companion_writer, mut companion_reader) = companion.split();
    let (to_extension, mut outgoing) = mpsc::channel::<Message>(QUEUE);
    let page = Page {
        extension: to_extension.clone(),
        pending: Arc::default(),
        next: Arc::default(),
    };
    let upstream = async {
        while let Some(Ok(message)) = extension_reader.next().await {
            match message {
                Message::Text(text) => {
                    if shared.read_extension(&text, &page)
                        && companion_writer.send(Message::Text(text)).await.is_err()
                    {
                        break;
                    }
                }
                Message::Binary(data) => {
                    if companion_writer.send(Message::Binary(data)).await.is_err() {
                        break;
                    }
                }
                Message::Close(frame) => {
                    let _ = companion_writer.send(Message::Close(frame)).await;
                    break;
                }
                // The socket answers pings itself.
                Message::Ping(_) | Message::Pong(_) | Message::Frame(_) => {}
            }
        }
    };
    let downstream = async {
        while let Some(Ok(message)) = companion_reader.next().await {
            let close = matches!(message, Message::Close(_));
            match &message {
                Message::Text(text) => shared.read_companion(text),
                Message::Binary(_) | Message::Close(_) => {}
                Message::Ping(_) | Message::Pong(_) | Message::Frame(_) => continue,
            }
            if to_extension.send(message).await.is_err() || close {
                break;
            }
        }
    };
    let writer = async {
        while let Some(message) = outgoing.recv().await {
            let close = matches!(message, Message::Close(_));
            if extension_writer.send(message).await.is_err() || close {
                break;
            }
        }
    };
    tokio::select! {
        () = upstream => {}
        () = downstream => {}
        () = writer => {}
    }
}

impl Shared {
    /// Reads a message of the extension; false keeps it from the Companion.
    fn read_extension(self: &Arc<Self>, text: &str, page: &Page) -> bool {
        let Ok(Value::Object(message)) = serde_json::from_str::<Value>(text) else {
            return true;
        };
        let null = Value::Null;
        let tab = message.get("tabId").unwrap_or(&null);
        let visit = message.get("visitId").unwrap_or(&null);
        match message.get("type").and_then(Value::as_str) {
            Some("pageData") => return !page.answer(&message),
            Some("play") => self.feed.playing(true, seconds(&message)),
            Some("pause") => self.feed.playing(false, seconds(&message)),
            Some("seek" | "time") => {
                if let Some(time) = seconds(&message) {
                    self.feed.time(time);
                }
            }
            Some("rate") => {
                if let Some(rate) = message.get("rate").and_then(Value::as_f64) {
                    self.feed.speed(rate);
                }
            }
            Some("pageVisit") => {
                let url = message
                    .get("url")
                    .and_then(Value::as_str)
                    .and_then(|url| url::Url::parse(url).ok());
                let mut pages = lock(&self.pages);
                if pages.len() >= REMEMBERED {
                    pages.clear();
                }
                pages.insert(
                    key(tab, visit),
                    Visit {
                        url,
                        offered: Vec::new(),
                    },
                );
            }
            Some("pageClosed") => {
                let tab = tab.to_string();
                lock(&self.pages).retain(|(other, _), _| *other != tab);
            }
            Some("panelAction")
                if message.get("action").and_then(Value::as_str) == Some("loadScript") =>
            {
                let values = message.get("values");
                let script = values
                    .and_then(|values| values.get("script"))
                    .and_then(Value::as_str);
                if let Some(script) = script {
                    let content = message
                        .get("content")
                        .and_then(|content| content.get("script"))
                        .and_then(Value::as_str)
                        .map(str::to_owned);
                    tokio::spawn(self.clone().resolve(
                        page.clone(),
                        tab.clone(),
                        visit.clone(),
                        script.to_owned(),
                        content,
                    ));
                }
            }
            _ => {}
        }
        true
    }

    fn read_companion(&self, text: &str) {
        let Ok(Value::Object(message)) = serde_json::from_str::<Value>(text) else {
            return;
        };
        match message.get("type").and_then(Value::as_str) {
            Some("hello") => {
                let version = message
                    .get("version")
                    .and_then(Value::as_str)
                    .map(str::to_owned);
                self.status.send_if_modified(|status| {
                    let changed = status.companion != version;
                    status.companion = version;
                    changed
                });
            }
            Some("panel") => {
                let null = Value::Null;
                let tab = message.get("tabId").unwrap_or(&null);
                let visit = message.get("visitId").unwrap_or(&null);
                let offered = message
                    .get("spec")
                    .and_then(|spec| spec.get("fields"))
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter(|field| field.get("id").and_then(Value::as_str) == Some("script"))
                    .filter_map(|field| field.get("options")?.as_array())
                    .flatten()
                    .filter_map(|option| {
                        Some(Candidate {
                            url: option.get("value")?.as_str()?.to_owned(),
                            label: option.get("label")?.as_str()?.to_owned(),
                        })
                    })
                    .collect();
                lock(&self.pages)
                    .entry(key(tab, visit))
                    .or_default()
                    .offered = offered;
            }
            Some("scriptLoaded") => self.loaded(&message),
            _ => {}
        }
    }

    /// The Companion loaded a script, or none.
    fn loaded(&self, message: &Map<String, Value>) {
        let Some(url) = message.get("scriptUrl").and_then(Value::as_str) else {
            *lock(&self.loaded) = None;
            self.feed.reset();
            return;
        };
        let video = message
            .get("videoUrl")
            .and_then(Value::as_str)
            .unwrap_or(url);
        {
            let mut loaded = lock(&self.loaded);
            // The Companion repeats it when the tab asks again.
            if loaded.as_deref() == Some(url) && self.feed.media().as_deref() == Some(video) {
                return;
            }
            *loaded = Some(url.to_owned());
        }
        let found = lock(&self.found)
            .get(url)
            .map(|entry| entry.scripts.clone());
        if let Some(scripts) = found.or_else(|| self.store.load(url).map(|entry| entry.scripts)) {
            self.feed.load(video, url, scripts);
            return;
        }
        // Until the page's other axes arrive, the loaded script alone.
        let label = lock(&self.pages)
            .values()
            .flat_map(|visit| &visit.offered)
            .find(|candidate| candidate.url == url)
            .map(|candidate| candidate.label.clone())
            .unwrap_or_else(|| Candidate::from_url(url).label);
        let (base, suffix) = split_label(&label, &self.suffixes);
        let mut script = Map::new();
        script.insert(
            "actions".into(),
            message.get("actions").cloned().unwrap_or(Value::Null),
        );
        self.feed.load(video, url, split_axes(base, suffix, script));
    }

    /// Finds the scripts that share the video of the script at `url`, reads
    /// them through the page, and offers them once the Companion loads it.
    async fn resolve(
        self: Arc<Self>,
        page: Page,
        tab: Value,
        visit: Value,
        url: String,
        content: Option<String>,
    ) {
        let (address, mut candidates) = {
            let pages = lock(&self.pages);
            let known = pages.get(&key(&tab, &visit));
            (
                known.and_then(|visit| visit.url.clone()),
                known.map(|visit| visit.offered.clone()).unwrap_or_default(),
            )
        };
        // Pages such as FunScriptHub's offer only some of their scripts.
        if let Ok(html) = page
            .request(&tab, &visit, json!({ "kind": "dom", "selector": LINKS }))
            .await
        {
            for candidate in anchors(&html, address.as_ref()) {
                if !candidates.iter().any(|known| known.url == candidate.url) {
                    candidates.push(candidate);
                }
            }
        }
        let chosen = candidates
            .iter()
            .find(|candidate| candidate.url == url)
            .cloned()
            .unwrap_or_else(|| Candidate::from_url(&url));
        let (base, group) = siblings(&chosen, &candidates, &self.suffixes);
        let mut scripts: Vec<(String, Map<String, Value>)> = Vec::new();
        for (suffix, candidate) in group {
            let text = match &content {
                Some(content) if candidate.url == url => Some(content.clone()),
                _ => self.download(&page, &tab, &visit, &candidate.url).await,
            };
            let Some(Ok(Value::Object(script))) =
                text.map(|text| serde_json::from_str::<Value>(&text))
            else {
                log::warn!("IVE: {} is not a funscript", candidate.url);
                continue;
            };
            for (name, script) in split_axes(&base, suffix.as_deref(), script) {
                if !scripts.iter().any(|(taken, _)| *taken == name) {
                    scripts.push((name, script));
                }
            }
        }
        if scripts.is_empty() {
            return;
        }
        let entry = Entry {
            url: url.clone(),
            base,
            scripts,
        };
        let store = self.store.clone();
        let saved = entry.clone();
        let _ = tokio::task::spawn_blocking(move || store.save(&saved)).await;
        let current = lock(&self.loaded).as_deref() == Some(url.as_str());
        if current && let Some(media) = self.feed.media() {
            self.feed.load(&media, &url, entry.scripts.clone());
        }
        let mut found = lock(&self.found);
        if found.len() >= REMEMBERED {
            found.clear();
        }
        found.insert(url, entry);
    }

    /// Reads a script through the page, with the browser's login, or else
    /// directly.
    async fn download(&self, page: &Page, tab: &Value, visit: &Value, url: &str) -> Option<String> {
        match page
            .request(tab, visit, json!({ "kind": "fetch", "path": url }))
            .await
        {
            Ok(body) => return Some(body),
            Err(error) => log::debug!("IVE: the page cannot read {url}: {error}"),
        }
        let parsed = url::Url::parse(url).ok()?;
        if !matches!(parsed.scheme(), "http" | "https") {
            return None;
        }
        let request = Request::get(url)
            .header(
                header::USER_AGENT,
                concat!("RustyFunPlayer/", env!("CARGO_PKG_VERSION")),
            )
            .body(Empty::new())
            .ok()?;
        match self
            .http
            .as_ref()?
            .send(request, MAX_SCRIPT, DOWNLOAD_TIMEOUT)
            .await
        {
            Ok(body) => String::from_utf8(body.to_vec()).ok(),
            Err(error) => {
                log::warn!("IVE: cannot download {url}: {error:?}");
                None
            }
        }
    }
}
