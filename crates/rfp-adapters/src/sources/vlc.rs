//! VLC Lua HTTP media source. Requests and status polling use independent tasks.

use std::{net::Ipv6Addr, str::FromStr, time::Duration};

use base64::{Engine, engine::general_purpose::STANDARD};
use http_body_util::Empty;
use hyper::{Request, StatusCode, Uri, body::Bytes, header, http::uri::Authority};
use hyper_util::client::legacy::connect::HttpConnector;
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, percent_decode_str, utf8_percent_encode};
use rfp_core::time::TimeSpan;
use serde::{Deserialize, de::DeserializeOwned};
use tokio::{
    sync::mpsc,
    time::{MissedTickBehavior, interval},
};
use url::Url;

use crate::{
    http::{HttpClient, HttpError},
    session_task::{Command, CommandSender, Commands, Reply, SourceTask, answer, until_closed},
    sources::media::{MediaEvent, MediaEvents},
};

#[cfg(any(target_os = "linux", target_os = "macos"))]
pub mod web_interface;

pub const DEFAULT_ENDPOINT: &str = "127.0.0.1:8080";
const DEFAULT_PORT: u16 = 8080;
const MAX_BODY: usize = 8 * 1024 * 1024;
const EVENT_CAPACITY: usize = 32;
const POLL_INTERVAL: Duration = Duration::from_millis(200);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(3);
const AUTO_TIMEOUT: Duration = Duration::from_millis(500);
const QUERY_ESCAPE: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~');

#[derive(Debug, thiserror::Error)]
pub enum VlcError {
    #[error("enter a VLC host and port, such as 127.0.0.1:8080")]
    InvalidEndpoint,
    #[error("enter the VLC HTTP password")]
    MissingPassword,
    #[error("VLC rejected the HTTP password")]
    Authentication,
    #[error("VLC returned HTTP {0}")]
    Http(StatusCode),
    #[error("VLC request timed out")]
    Timeout,
    #[error("could not query the VLC web interface: {0}")]
    Request(#[from] hyper_util::client::legacy::Error),
    #[error("invalid or oversized VLC HTTP response: {0}")]
    Body(#[source] Box<dyn std::error::Error + Send + Sync>),
    #[error("invalid VLC response: {0}")]
    Json(#[from] serde_json::Error),
    #[error("could not determine the VLC HTTP API version")]
    MissingVersion,
    #[error("unsupported VLC HTTP API version {0}")]
    UnsupportedVersion(u32),
    #[error("VLC connection is closed")]
    Disconnected,
    #[error("VLC command failed: {0}")]
    Control(String),
    #[error("VLC worker did not complete: {0}")]
    Worker(#[from] tokio::task::JoinError),
}

impl From<HttpError> for VlcError {
    fn from(error: HttpError) -> Self {
        match error {
            HttpError::Transport(error) => Self::Request(error),
            HttpError::Status(StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN) => {
                Self::Authentication
            }
            HttpError::Status(status) => Self::Http(status),
            HttpError::Body(error) => Self::Body(error),
            HttpError::Timeout => Self::Timeout,
        }
    }
}

/// The Lua interface serves HTTP and authenticates with an empty Basic username.
pub fn normalize_endpoint(input: &str) -> Result<String, VlcError> {
    let input = input.trim();
    let authority = input.strip_prefix("http://").unwrap_or(input);
    let authority = authority.strip_suffix('/').unwrap_or(authority);
    if authority.is_empty() || authority.contains(['/', '?', '#', '@']) {
        return Err(VlcError::InvalidEndpoint);
    }
    let authority = Authority::from_str(authority).map_err(|_| VlcError::InvalidEndpoint)?;
    let host = authority.host();
    if host.is_empty()
        || (host.starts_with('[')
            && !host
                .strip_prefix('[')
                .and_then(|host| host.strip_suffix(']'))
                .is_some_and(|host| host.parse::<Ipv6Addr>().is_ok()))
    {
        return Err(VlcError::InvalidEndpoint);
    }
    // A nonnumeric or overflowing explicit port must never fall back to 8080.
    let port = match authority.as_str().get(host.len()..) {
        Some("") => DEFAULT_PORT,
        Some(_) => authority
            .port_u16()
            .filter(|port| *port != 0)
            .ok_or(VlcError::InvalidEndpoint)?,
        None => return Err(VlcError::InvalidEndpoint),
    };
    Ok(format!("{host}:{port}"))
}

#[derive(Debug)]
pub enum VlcControl {
    Play(bool),
    Seek(TimeSpan),
    Speed(f64),
    Path(String),
}

impl VlcControl {
    fn query(&self) -> String {
        match self {
            Self::Play(true) => "pl_forceresume".into(),
            Self::Play(false) => "pl_forcepause".into(),
            Self::Seek(time) => format!("seek&val={}", time.seconds() as i32),
            Self::Speed(speed) => format!("rate&val={speed:.4}"),
            Self::Path(path) if path.trim().is_empty() => "pl_stop".into(),
            Self::Path(path) => {
                format!("in_play&input={}", utf8_percent_encode(path, QUERY_ESCAPE))
            }
        }
    }
}

#[derive(Clone, Debug)]
struct Http {
    client: HttpClient<Empty<Bytes>, HttpConnector>,
    authority: String,
    authorization: header::HeaderValue,
    timeout: Duration,
}

impl Http {
    fn new(endpoint: &str, password: &str, automatic: bool) -> Result<Self, VlcError> {
        let authority = normalize_endpoint(endpoint)?;
        if password.is_empty() {
            return Err(VlcError::MissingPassword);
        }
        let mut authorization = header::HeaderValue::from_str(&format!(
            "Basic {}",
            STANDARD.encode(format!(":{password}"))
        ))
        .map_err(|_| VlcError::Authentication)?;
        authorization.set_sensitive(true);
        Ok(Self {
            client: HttpClient::http(),
            authority,
            authorization,
            timeout: if automatic {
                AUTO_TIMEOUT
            } else {
                REQUEST_TIMEOUT
            },
        })
    }

    fn request(&self, path: &str) -> Result<Request<Empty<Bytes>>, VlcError> {
        let uri = Uri::builder()
            .scheme("http")
            .authority(self.authority.as_str())
            .path_and_query(path)
            .build()
            .map_err(|_| VlcError::InvalidEndpoint)?;
        let mut request = Request::new(Empty::new());
        *request.uri_mut() = uri;
        request
            .headers_mut()
            .insert(header::AUTHORIZATION, self.authorization.clone());
        Ok(request)
    }

    async fn get(&self, path: &str) -> Result<Bytes, VlcError> {
        let request = self.request(path)?;
        Ok(self.client.send(request, MAX_BODY, self.timeout).await?)
    }

    async fn json<T: DeserializeOwned>(&self, path: &str) -> Result<T, VlcError> {
        let request = self.request(path)?;
        self.client.send_json(request, MAX_BODY, self.timeout).await
    }
}

#[derive(Debug, Deserialize)]
struct Status {
    apiversion: Option<u32>,
    currentplid: Option<i64>,
    state: Option<String>,
    length: Option<f64>,
    position: Option<f64>,
    time: Option<f64>,
    rate: Option<f64>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Api {
    V3,
    V4,
}

impl Api {
    fn parse(status: &Status) -> Result<Self, VlcError> {
        match status.apiversion {
            Some(3) => Ok(Self::V3),
            Some(4) => Ok(Self::V4),
            Some(other) => Err(VlcError::UnsupportedVersion(other)),
            None => Err(VlcError::MissingVersion),
        }
    }
}

#[derive(Debug, Default)]
struct PlayerState {
    item: Option<i64>,
    playing: Option<bool>,
    duration: Option<TimeSpan>,
    position: Option<TimeSpan>,
    speed: Option<f64>,
}

impl PlayerState {
    async fn update(
        &mut self,
        api: Api,
        status: Status,
        http: &Http,
        events: &mpsc::Sender<MediaEvent>,
    ) -> Result<(), VlcError> {
        let active = status.currentplid.filter(|id| match api {
            Api::V3 => *id >= 0,
            Api::V4 => !status
                .state
                .as_ref()
                .is_some_and(|state| state.eq_ignore_ascii_case("stopped")),
        });
        let Some(item) = active else {
            return self.reset(events).await;
        };
        let changed = self.item != Some(item);
        if changed {
            let playlist: Playlist = http.json("/requests/playlist.json").await?;
            let Some(path) = playlist.current_path(item) else {
                // Status and playlist are separate snapshots. The peer may
                // have moved to another item between the two requests.
                return self.reset(events).await;
            };
            Self::emit(MediaEvent::Path(media_path(path).into()), events).await?;
            // Replay all fields on a new item. The playback owner resets its
            // media state when switching resources even if VLC values coincide.
            *self = Self {
                item: Some(item),
                ..Self::default()
            };
        }
        if let Some(state) = status.state {
            let playing = state.eq_ignore_ascii_case("playing");
            if self.playing != Some(playing) {
                Self::emit(MediaEvent::Playing(playing), events).await?;
                self.playing = Some(playing);
            }
        }
        let fraction = status.position.filter(|value| (0.0..=1.0).contains(value));
        if let Some(mut duration) = status.length.filter(|value| *value >= 0.0) {
            if api == Api::V3 && !changed {
                duration = self
                    .duration
                    .map_or(duration, |time| time.seconds().max(duration));
                if let (Some(time), Some(fraction)) =
                    (status.time, fraction.filter(|value| *value > 0.0))
                {
                    duration =
                        duration.max(((time / fraction) * 1000.0).round_ties_even() / 1000.0);
                }
            }
            if let Ok(duration) = TimeSpan::from_seconds(duration)
                && self.duration != Some(duration)
            {
                Self::emit(MediaEvent::Duration(duration), events).await?;
                self.duration = Some(duration);
            }
        }
        if let Some(speed) = status.rate.filter(|speed| *speed > 0.0)
            && self.speed != Some(speed)
        {
            Self::emit(MediaEvent::Speed(speed), events).await?;
            self.speed = Some(speed);
        }
        let position = match api {
            Api::V3 => fraction
                .zip(self.duration)
                .map(|(fraction, duration)| fraction * duration.seconds()),
            Api::V4 => status.time,
        };
        if let Some(position) = position.filter(|position| *position >= 0.0)
            && let Ok(time) = TimeSpan::from_seconds(position)
            && self.position != Some(time)
        {
            Self::emit(
                MediaEvent::Position {
                    time,
                    force_seek: false,
                },
                events,
            )
            .await?;
            self.position = Some(time);
        }
        Ok(())
    }

    async fn reset(&mut self, events: &mpsc::Sender<MediaEvent>) -> Result<(), VlcError> {
        if self.item.is_some() {
            *self = Self::default();
            Self::emit(MediaEvent::Reset, events).await?;
        }
        Ok(())
    }

    async fn emit(event: MediaEvent, events: &mpsc::Sender<MediaEvent>) -> Result<(), VlcError> {
        events.send(event).await.map_err(|_| VlcError::Disconnected)
    }
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum Playlist {
    Tree(PlaylistEntry),
    Items(Vec<PlaylistEntry>),
}

impl Playlist {
    fn current_path(&self, item: i64) -> Option<&str> {
        match self {
            Self::Tree(root) => root.current_path(item),
            Self::Items(entries) => entries.iter().find_map(|entry| entry.current_path(item)),
        }
    }
}

#[derive(Debug, Deserialize)]
struct PlaylistEntry {
    #[serde(rename = "type")]
    kind: Option<String>,
    id: Option<String>,
    current: Option<String>,
    uri: Option<String>,
    #[serde(default)]
    children: Vec<Self>,
}

impl PlaylistEntry {
    fn current_path(&self, item: i64) -> Option<&str> {
        if self.kind.as_deref() == Some("leaf") && self.current.as_deref() == Some("current") {
            let id = self.id.as_deref()?.parse::<i64>().ok()?;
            return (id == item)
                .then_some(self.uri.as_deref()?)
                .filter(|path| !path.trim().is_empty());
        }
        self.children
            .iter()
            .find_map(|entry| entry.current_path(item))
    }
}

fn media_path(path: &str) -> String {
    if let Ok(url) = Url::parse(path) {
        if url.scheme() == "file" {
            if let Some(windows) = windows_file_path(&url) {
                return windows;
            }
            if let Ok(local) = url.to_file_path() {
                return local.to_string_lossy().into_owned();
            }
        }
        return path.to_owned();
    }
    percent_decode_str(path).decode_utf8_lossy().into_owned()
}

/// Uri.LocalPath text for a drive-letter or UNC file URL from a VLC instance
/// on Windows. Remote path handling then reads it with the Windows flavor.
fn windows_file_path(url: &Url) -> Option<String> {
    let decoded = percent_decode_str(url.path()).decode_utf8_lossy();
    let local = match url.host_str().filter(|host| !host.is_empty()) {
        Some(host) => format!("//{host}{decoded}"),
        None => match decoded.as_bytes() {
            [b'/', drive, b':', ..] if drive.is_ascii_alphabetic() => decoded[1..].to_owned(),
            _ => return None,
        },
    };
    Some(local.replace('/', "\\"))
}

#[derive(Clone, Debug)]
pub struct VlcClient {
    requests: CommandSender<VlcControl, VlcError>,
}

impl VlcClient {
    pub fn queue(&self, control: VlcControl) -> Result<VlcReply, VlcError> {
        self.requests
            .queue(control)
            .map(VlcReply)
            .ok_or(VlcError::Disconnected)
    }
}

#[derive(Debug)]
pub struct VlcReply(Reply<VlcError>);

impl VlcReply {
    pub async fn wait(self) -> Result<(), VlcError> {
        self.0.await.map_err(|_| VlcError::Disconnected)?
    }
}

#[derive(Debug)]
pub struct VlcSession {
    task: SourceTask<VlcError>,
    client: VlcClient,
}

impl VlcSession {
    pub async fn connect(
        endpoint: &str,
        password: &str,
        automatic: bool,
    ) -> Result<(Self, MediaEvents), VlcError> {
        let http = Http::new(endpoint, password, automatic)?;
        let first = http.json::<Status>("/requests/status.json").await?;
        let api = Api::parse(&first)?;
        let (events, incoming) = mpsc::channel(EVENT_CAPACITY);
        let (requests, commands) = CommandSender::channel();
        let task = SourceTask::spawn(|stop| async move {
            let transfer = async {
                tokio::select! {
                    biased;
                    result = poll(&http, api, first, &events) => result,
                    result = write(&http, commands) => result,
                }
            };
            until_closed(&stop, &events, transfer).await
        });
        Ok((
            Self {
                client: VlcClient { requests },
                task,
            },
            MediaEvents::new(incoming),
        ))
    }

    pub fn client(&self) -> VlcClient {
        self.client.clone()
    }

    pub async fn shutdown(self) -> Result<(), VlcError> {
        self.task.shutdown().await
    }
}

async fn poll(
    http: &Http,
    api: Api,
    first: Status,
    events: &mpsc::Sender<MediaEvent>,
) -> Result<(), VlcError> {
    let mut player = PlayerState::default();
    player.update(api, first, http, events).await?;
    let mut timer = interval(POLL_INTERVAL);
    timer.set_missed_tick_behavior(MissedTickBehavior::Delay);
    timer.tick().await;
    loop {
        timer.tick().await;
        let status = http.json("/requests/status.json").await?;
        player.update(api, status, http, events).await?;
    }
}

async fn write(http: &Http, mut commands: Commands<VlcControl, VlcError>) -> Result<(), VlcError> {
    while let Some(Command { control, reply }) = commands.recv().await {
        let path = format!("/requests/status.json?command={}", control.query());
        let result = http.get(&path).await.map(|_| ());
        answer(reply, result, VlcError::Control)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::HttpRequest;
    use std::error::Error;
    use tokio::{net::TcpListener, time::timeout};

    #[test]
    fn authority_parsing_keeps_ports_and_rejects_implicit_url_changes() -> Result<(), VlcError> {
        assert_eq!(normalize_endpoint("  localhost  ")?, "localhost:8080");
        assert_eq!(normalize_endpoint("http://[::1]:18888/")?, "[::1]:18888");
        for endpoint in [
            "",
            ":80",
            "host:0",
            "host:91234",
            "host:x",
            "user@host",
            "http://host/path",
            "https://host",
            "[invalid]",
        ] {
            assert!(
                matches!(normalize_endpoint(endpoint), Err(VlcError::InvalidEndpoint)),
                "{endpoint}"
            );
        }
        Ok(())
    }

    #[test]
    fn media_controls_and_mixed_playlist_entries_use_original_protocol_shapes()
    -> Result<(), serde_json::Error> {
        assert_eq!(
            VlcControl::Path("file://../a & 🐈.wav".into()).query(),
            "in_play&input=file%3A%2F%2F..%2Fa%20%26%20%F0%9F%90%88.wav"
        );
        assert_eq!(VlcControl::Speed(1.25).query(), "rate&val=1.2500");
        assert_eq!(VlcControl::Path(" \t".into()).query(), "pl_stop");
        let regular: Playlist = serde_json::from_str(
            r#"{"type":"node","children":[
            {"type":"leaf","uri":"file:///other.wav"},
            {"type":"node","children":[{"type":"leaf","current":"current","id":"22","uri":"https://example.org/one%20two"}]}
        ]}"#,
        )?;
        assert_eq!(
            regular.current_path(22).map(media_path).as_deref(),
            Some("https://example.org/one%20two")
        );
        let flat: Playlist = serde_json::from_str(
            r#"[
            {"type":"leaf","uri":"https://example.org/old","id":"16"},
            {"type":"leaf","uri":"https://example.org/new","current":"current","id":"22"}
        ]"#,
        )?;
        assert_eq!(flat.current_path(22), Some("https://example.org/new"));
        assert_eq!(flat.current_path(16), None);
        Ok(())
    }

    #[test]
    fn remote_windows_file_urls_keep_their_local_path_text() {
        assert_eq!(
            media_path("file:///C:/Videos/a%20b.mp4"),
            r"C:\Videos\a b.mp4"
        );
        assert_eq!(
            media_path("file://nas/share/caf%C3%A9.mp4"),
            r"\\nas\share\café.mp4"
        );
        #[cfg(unix)]
        assert_eq!(
            media_path("file:///home/user/a%20b.mp4"),
            "/home/user/a b.mp4"
        );
        #[cfg(unix)]
        assert_eq!(
            media_path("file://localhost/home/user/a.mp4"),
            "/home/user/a.mp4"
        );
    }

    #[tokio::test]
    async fn api_four_accepts_flat_playlists_and_command_failure_ends_the_session()
    -> Result<(), Box<dyn Error>> {
        let server = TcpListener::bind("127.0.0.1:0").await?;
        let endpoint = server.local_addr()?.to_string();
        let peer = tokio::spawn(async move {
            loop {
                let exchange = HttpRequest::accept(&server).await?;
                let request = exchange.line();
                let (status, body) = if request.contains("?command=pl_forcepause") {
                    ("500 Peer failure", "{}")
                } else if request.contains("playlist.json") {
                    (
                        "200 OK",
                        r#"[{"type":"leaf","id":"22","current":"current","uri":"https://example.org/v4"}]"#,
                    )
                } else {
                    (
                        "200 OK",
                        r#"{"apiversion":4,"currentplid":22,"state":"playing","length":20.125,"position":0.25,"time":1.2345,"rate":1.25}"#,
                    )
                };
                exchange.reply(status, body).await?;
                if status.starts_with("500") {
                    return Ok::<_, std::io::Error>(());
                }
            }
        });
        let (session, mut events) = VlcSession::connect(&endpoint, "test", false).await?;
        let mut observed = Vec::new();
        for _ in 0..5 {
            observed.push(
                timeout(Duration::from_secs(2), events.recv())
                    .await?
                    .ok_or("VLC stream ended too soon")?,
            );
        }
        assert_eq!(
            observed,
            [
                MediaEvent::Path("https://example.org/v4".into()),
                MediaEvent::Playing(true),
                MediaEvent::Duration(TimeSpan::from_seconds(20.125)?),
                MediaEvent::Speed(1.25),
                MediaEvent::Position {
                    time: TimeSpan::from_seconds(1.2345)?,
                    force_seek: false
                },
            ]
        );
        assert!(matches!(
            session
                .client()
                .queue(VlcControl::Play(false))?
                .wait()
                .await,
            Err(VlcError::Http(StatusCode::INTERNAL_SERVER_ERROR))
        ));
        assert_eq!(
            timeout(Duration::from_secs(2), events.recv()).await?,
            Some(MediaEvent::Reset)
        );
        assert_eq!(events.recv().await, None);
        assert!(matches!(
            session.shutdown().await,
            Err(VlcError::Control(_))
        ));
        peer.await??;
        Ok(())
    }
}
