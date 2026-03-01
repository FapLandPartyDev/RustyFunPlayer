//! Device discovery and playback control for Emby and Jellyfin.

use std::{collections::HashSet, sync::Arc, time::Duration};

use futures_util::{StreamExt, stream};
use http_body_util::Empty;
use hyper::{Method, Request, StatusCode, body::Bytes, header};
use rfp_core::time::TimeSpan;
use serde::{Deserialize, de::DeserializeOwned};
use tokio::{
    sync::{mpsc, oneshot, watch},
    time::{MissedTickBehavior, interval},
};
use url::Url;

use crate::{
    http::{HttpClient, HttpError},
    session_task::SourceTask,
    sources::media::{MediaEvent, MediaEvents},
};

mod plex;
use plex::PlexRoute;

pub const DEFAULT_ENDPOINT: &str = "http://127.0.0.1:8096";
const MAX_BODY: usize = 8 * 1024 * 1024;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(3);
const AUTO_TIMEOUT: Duration = Duration::from_millis(500);
const POLL_INTERVAL: Duration = Duration::from_millis(500);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ServerKind {
    Emby,
    Jellyfin,
    Plex,
}

impl ServerKind {
    pub const ALL: [Self; 3] = [Self::Emby, Self::Jellyfin, Self::Plex];

    pub const fn index(self) -> usize {
        match self {
            Self::Emby => 0,
            Self::Jellyfin => 1,
            Self::Plex => 2,
        }
    }

    pub const fn endpoint(self) -> &'static str {
        match self {
            Self::Emby | Self::Jellyfin => DEFAULT_ENDPOINT,
            Self::Plex => "http://127.0.0.1:32400",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Emby => "Emby",
            Self::Jellyfin => "Jellyfin",
            Self::Plex => "Plex",
        }
    }

    pub const fn id(self) -> &'static str {
        match self {
            Self::Emby => "emby",
            Self::Jellyfin => "jellyfin",
            Self::Plex => "plex",
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ServerError {
    #[error("enter an HTTP or HTTPS server address")]
    InvalidEndpoint,
    #[error("enter a valid server API key")]
    InvalidKey,
    #[error("invalid media server controller ID")]
    InvalidController,
    #[error("select a server device")]
    MissingDevice,
    #[error("the selected device is no longer registered on the server")]
    UnknownDevice,
    #[error("cannot load the system certificates: {0}")]
    Certificates(#[source] std::io::Error),
    #[error("the server request timed out")]
    Timeout,
    #[error("the server rejected the API key or its permissions")]
    Authentication,
    #[error("the server returned HTTP {0}")]
    Http(StatusCode),
    #[error("cannot send request to the server: {0}")]
    Transport(#[from] hyper_util::client::legacy::Error),
    #[error("invalid or oversized server response: {0}")]
    Body(#[source] Box<dyn std::error::Error + Send + Sync>),
    #[error("invalid server response: {0}")]
    Json(#[from] serde_json::Error),
    #[error("the device has no active session")]
    NoSession,
    #[error("the device does not offer this remote control")]
    UnsupportedControl,
    #[error("the selected session has changed")]
    StaleSession,
    #[error("the server control queue is full")]
    Busy,
    #[error("the server session has stopped")]
    Disconnected,
    #[error("the server worker failed: {0}")]
    Worker(#[from] tokio::task::JoinError),
}

impl From<HttpError> for ServerError {
    fn from(error: HttpError) -> Self {
        match error {
            HttpError::Transport(error) => Self::Transport(error),
            HttpError::Status(StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN) => {
                Self::Authentication
            }
            HttpError::Status(status) => Self::Http(status),
            HttpError::Body(error) => Self::Body(error),
            HttpError::Timeout => Self::Timeout,
        }
    }
}

pub fn normalize_endpoint(value: &str) -> Result<Url, ServerError> {
    let mut url = Url::parse(value.trim()).map_err(|_| ServerError::InvalidEndpoint)?;
    if !matches!(url.scheme(), "http" | "https")
        || url.host().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(ServerError::InvalidEndpoint);
    }
    if !url.path().ends_with('/') {
        url.path_segments_mut()
            .map_err(|()| ServerError::InvalidEndpoint)?
            .push("");
    }
    Ok(url)
}

pub fn valid_plex_controller_id(id: &str) -> bool {
    match id.len() {
        32 => id.bytes().all(|byte| byte.is_ascii_hexdigit()),
        36 => id.bytes().enumerate().all(|(index, byte)| match index {
            8 | 13 | 18 | 23 => byte == b'-',
            _ => byte.is_ascii_hexdigit(),
        }),
        _ => false,
    }
}

#[derive(Clone, Debug)]
pub struct ServerApi {
    kind: ServerKind,
    endpoint: Url,
    header: (header::HeaderName, header::HeaderValue),
    client: HttpClient<Empty<Bytes>>,
    controller: header::HeaderValue,
    command: Arc<std::sync::atomic::AtomicU64>,
}

impl ServerApi {
    pub fn new(
        kind: ServerKind,
        endpoint: Url,
        token: &str,
        controller: &str,
    ) -> Result<Self, ServerError> {
        let token = token.trim();
        if token.is_empty() || token.contains(['"', '\\', ',']) {
            return Err(ServerError::InvalidKey);
        }
        let hex_controller =
            !controller.is_empty() && controller.bytes().all(|byte| byte.is_ascii_hexdigit());
        if !(hex_controller || (kind == ServerKind::Plex && valid_plex_controller_id(controller))) {
            return Err(ServerError::InvalidController);
        }
        let controller_value = header::HeaderValue::from_str(controller)
            .map_err(|_| ServerError::InvalidController)?;
        let (name, value) = match kind {
            ServerKind::Plex => (
                header::HeaderName::from_static("x-plex-token"),
                token.into(),
            ),
            ServerKind::Emby => (
                header::HeaderName::from_static("x-emby-token"),
                token.into(),
            ),
            ServerKind::Jellyfin => (
                header::AUTHORIZATION,
                format!(
                    r#"MediaBrowser Client="RustyFunPlayer", Device="RustyFunPlayer", DeviceId="{controller}", Version="{}", Token="{token}""#,
                    env!("CARGO_PKG_VERSION")
                ),
            ),
        };
        let mut value =
            header::HeaderValue::from_str(&value).map_err(|_| ServerError::InvalidKey)?;
        value.set_sensitive(true);
        let client = HttpClient::https().map_err(ServerError::Certificates)?;
        Ok(Self {
            kind,
            endpoint: normalize_endpoint(endpoint.as_str())?,
            header: (name, value),
            client,
            controller: controller_value,
            command: Arc::default(),
        })
    }

    async fn request(
        &self,
        method: Method,
        segments: &[&str],
        query: &[(&str, &str)],
        deadline: Duration,
        plex_target: Option<&str>,
    ) -> Result<Bytes, ServerError> {
        let request = self.build(method, segments, query, plex_target)?;
        Ok(self.client.send(request, MAX_BODY, deadline).await?)
    }

    fn build(
        &self,
        method: Method,
        segments: &[&str],
        query: &[(&str, &str)],
        plex_target: Option<&str>,
    ) -> Result<Request<Empty<Bytes>>, ServerError> {
        let mut url = self.endpoint.clone();
        url.path_segments_mut()
            .map_err(|()| ServerError::InvalidEndpoint)?
            .pop_if_empty()
            .extend(segments);
        if !query.is_empty() {
            url.query_pairs_mut().extend_pairs(query.iter().copied());
        }
        let mut request = Request::builder()
            .method(method)
            .uri(url.as_str())
            .header(self.header.0.clone(), self.header.1.clone());
        if self.kind == ServerKind::Plex {
            request = request
                .header(header::ACCEPT, "application/json")
                .header("x-plex-product", "RustyFunPlayer")
                .header("x-plex-device-name", "RustyFunPlayer")
                .header("x-plex-provides", "controller")
                .header("x-plex-client-identifier", self.controller.clone());
            if let Some(target) = plex_target {
                request = request.header("x-plex-target-client-identifier", target);
            }
        }
        request
            .body(Empty::new())
            .map_err(|_| ServerError::InvalidEndpoint)
    }

    async fn get<T: DeserializeOwned>(
        &self,
        segments: &[&str],
        query: &[(&str, &str)],
        deadline: Duration,
    ) -> Result<T, ServerError> {
        let request = self.build(Method::GET, segments, query, None)?;
        self.client.send_json(request, MAX_BODY, deadline).await
    }

    async fn device_list(&self, deadline: Duration) -> Result<Vec<DeviceInfo>, ServerError> {
        if self.kind == ServerKind::Plex {
            return self.plex_accounts(deadline).await;
        }
        let result: DeviceList = self.get(&["Devices"], &[], deadline).await?;
        Ok(result.items)
    }

    pub async fn devices(&self) -> Result<Vec<Device>, ServerError> {
        let items = self.device_list(REQUEST_TIMEOUT).await?;
        let mut seen = HashSet::new();
        let devices = items.into_iter().filter_map(|item| {
            let id = item.device_id(self.kind)?.to_owned();
            if !seen.insert(id.clone()) {
                return None;
            }
            let custom_name = item.custom_name.filter(|name| !name.trim().is_empty());
            let options_id = item.id.filter(|id| {
                self.kind != ServerKind::Plex && custom_name.is_none() && !id.trim().is_empty()
            });
            Some((
                options_id,
                Device {
                    id,
                    name: custom_name.or(item.name).unwrap_or_default(),
                    app_name: item.app_name.unwrap_or_default(),
                    app_version: item.app_version.unwrap_or_default(),
                },
            ))
        });
        Ok(stream::iter(devices)
            .map(|(options_id, mut device)| async move {
                if let Some(id) = options_id
                    && let Ok(options) = self
                        .get::<DeviceOptions>(
                            &["Devices", "Options"],
                            &[("id", &id)],
                            REQUEST_TIMEOUT,
                        )
                        .await
                    && let Some(name) = options.custom_name.filter(|name| !name.trim().is_empty())
                {
                    device.name = name;
                }
                device
            })
            .buffered(8)
            .collect()
            .await)
    }

    async fn active_session(
        &self,
        device: &DeviceScope,
        deadline: Duration,
    ) -> Result<Option<Session>, ServerError> {
        if self.kind == ServerKind::Plex {
            return self.plex_active_session(&device.id, deadline).await;
        }
        let query = [("DeviceId", device.id.as_str())];
        let primary = self.get::<Vec<Session>>(&["Sessions"], &query, deadline);
        let (primary, alternate) = if let Some(alias) = &device.alias {
            let query = [("DeviceId", alias.as_str())];
            tokio::try_join!(
                primary,
                self.get::<Vec<Session>>(&["Sessions"], &query, deadline)
            )?
        } else {
            (primary.await?, Vec::new())
        };
        Ok(primary
            .into_iter()
            .chain(alternate)
            .filter(|session| !session.id.is_empty() && device.contains(session))
            .max_by_key(|session| {
                let has_item = session.playable_path().is_some();
                (
                    has_item && session.position().is_some(),
                    has_item,
                    session.device_id.as_ref() == Some(&device.id),
                )
            }))
    }

    async fn control(&self, target: &Target, control: ServerControl) -> Result<(), ServerError> {
        if let Some(route) = &target.plex_route {
            return self.plex_control(route, control).await;
        }
        let ticks;
        let (command, query) = match control {
            ServerControl::Play(true) => ("Unpause", &[][..]),
            ServerControl::Play(false) => ("Pause", &[][..]),
            ServerControl::Seek(time) => {
                ticks = time.ticks().to_string();
                ("Seek", &[("SeekPositionTicks", ticks.as_str())][..])
            }
        };
        self.request(
            Method::POST,
            &["Sessions", &target.id, "Playing", command],
            query,
            REQUEST_TIMEOUT,
            None,
        )
        .await
        .map(|_| ())
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub app_name: String,
    pub app_version: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct DeviceList {
    items: Vec<DeviceInfo>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct DeviceInfo {
    id: Option<String>,
    reported_device_id: Option<String>,
    name: Option<String>,
    custom_name: Option<String>,
    app_name: Option<String>,
    app_version: Option<String>,
    last_user_id: Option<String>,
}

impl DeviceInfo {
    fn device_id(&self, kind: ServerKind) -> Option<&str> {
        match kind {
            ServerKind::Emby => self.reported_device_id.as_deref(),
            ServerKind::Jellyfin | ServerKind::Plex => self.id.as_deref(),
        }
        .filter(|id| !id.trim().is_empty())
    }
}

struct DeviceScope {
    id: String,
    alias: Option<String>,
}

impl DeviceScope {
    fn new(kind: ServerKind, id: String, devices: &[DeviceInfo]) -> Result<Self, ServerError> {
        let device = devices
            .iter()
            .find(|device| device.device_id(kind) == Some(&id))
            .ok_or(ServerError::UnknownDevice)?;
        // Jellyfin's integrated Android player appends LastUserId to the
        // listed device's ID. Restrict selection to these exact identities.
        let alias = device
            .last_user_id
            .as_deref()
            .filter(|user| {
                kind == ServerKind::Jellyfin
                    && device.app_name.as_deref().is_some_and(|name| {
                        [
                            "Jellyfin Android",
                            "Jellyfin Android TV",
                            "Jellyfin for Android TV",
                        ]
                        .iter()
                        .any(|client| name.eq_ignore_ascii_case(client))
                    })
                    && user.len() == 32
                    && user.bytes().all(|byte| byte.is_ascii_hexdigit())
            })
            .map(|user| format!("{id}{user}"));
        Ok(Self { id, alias })
    }

    fn contains(&self, session: &Session) -> bool {
        session
            .device_id
            .as_ref()
            .is_some_and(|id| *id == self.id || Some(id) == self.alias.as_ref())
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct DeviceOptions {
    custom_name: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Session {
    id: String,
    device_id: Option<String>,
    supports_remote_control: Option<bool>,
    now_playing_item: Option<Item>,
    play_state: Option<State>,
    #[serde(skip)]
    plex_route: Option<PlexRoute>,
}

impl Session {
    fn position(&self) -> Option<TimeSpan> {
        self.play_state
            .as_ref()?
            .position_ticks
            .filter(|&ticks| ticks >= 0)
            .map(TimeSpan::from_ticks)
    }

    fn playable_path(&self) -> Option<&str> {
        self.play_state.as_ref()?;
        self.now_playing_item
            .as_ref()?
            .path
            .as_deref()
            .filter(|path| !path.is_empty())
    }

    fn playback(&self, revision: u64) -> Option<Observation> {
        let item = self.now_playing_item.as_ref()?;
        let state = self.play_state.as_ref()?;
        let path = self.playable_path()?;
        let position = self.position();
        Some(Observation {
            revision,
            path: Arc::from(path),
            duration: item
                .run_time_ticks
                .filter(|&ticks| ticks > 0)
                .map(TimeSpan::from_ticks),
            position,
            playing: !state.is_paused && position.is_some(),
            speed: state
                .playback_rate
                .filter(|speed| speed.is_finite() && *speed > 0.0)
                .unwrap_or(1.0),
        })
    }

    fn target(&self) -> Option<Target> {
        Some(Target {
            id: Arc::from(self.id.as_str()),
            plex_route: self.plex_route.clone(),
            path: Arc::from(self.playable_path()?),
            item_id: self.now_playing_item.as_ref()?.id.as_deref().map(Arc::from),
            play_pause: self.supports_remote_control.unwrap_or(true),
            seek: self.supports_remote_control.unwrap_or(true)
                && self
                    .play_state
                    .as_ref()
                    .and_then(|state| state.can_seek)
                    .unwrap_or(true),
        })
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Item {
    id: Option<String>,
    path: Option<String>,
    run_time_ticks: Option<i64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct State {
    position_ticks: Option<i64>,
    #[serde(default)]
    is_paused: bool,
    playback_rate: Option<f64>,
    can_seek: Option<bool>,
}

struct Observation {
    revision: u64,
    path: Arc<str>,
    duration: Option<TimeSpan>,
    position: Option<TimeSpan>,
    playing: bool,
    speed: f64,
}

fn observe(current: Option<&Observation>, previous: Option<&Observation>) -> Vec<MediaEvent> {
    let Some(current) = current else {
        return previous.map_or_else(Vec::new, |_| vec![MediaEvent::Reset]);
    };
    let new_item = previous.is_none_or(|previous| previous.revision != current.revision);
    let mut events = Vec::with_capacity(6);
    if new_item {
        if previous.is_some() {
            events.push(MediaEvent::Reset);
        }
        events.push(MediaEvent::ItemChanged {
            path: current.path.clone(),
            revision: current.revision,
        });
    }
    if new_item || previous.is_some_and(|previous| previous.duration != current.duration) {
        if let Some(duration) = current.duration {
            events.push(MediaEvent::Duration(duration));
        } else if !new_item {
            events.push(MediaEvent::DurationCleared);
        }
    }
    if (new_item || previous.is_some_and(|previous| previous.position != current.position))
        && let Some(time) = current.position
    {
        events.push(MediaEvent::Position {
            time,
            force_seek: new_item || previous.is_some_and(|previous| previous.position.is_none()),
        });
    }
    if new_item || previous.is_some_and(|previous| (previous.speed - current.speed).abs() > 0.00001)
    {
        events.push(MediaEvent::Speed(current.speed));
    }
    if new_item || previous.is_some_and(|previous| previous.playing != current.playing) {
        events.push(MediaEvent::Playing(current.playing));
    }
    events
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct Target {
    id: Arc<str>,
    path: Arc<str>,
    item_id: Option<Arc<str>>,
    play_pause: bool,
    seek: bool,
    plex_route: Option<PlexRoute>,
}

impl Target {
    fn identity(&self) -> (&str, &str, Option<&str>, Option<(&str, &str)>) {
        (
            &self.id,
            &self.path,
            self.item_id.as_deref(),
            self.plex_route
                .as_ref()
                .map(|route| (route.machine.as_str(), route.stream)),
        )
    }

    fn supports(&self, control: ServerControl) -> bool {
        match control {
            ServerControl::Play(_) => self.play_pause,
            ServerControl::Seek(_) => self.seek,
        }
    }
}

#[derive(Debug, Default)]
struct TargetState {
    item_revision: u64,
    control_revision: u64,
    target: Option<Target>,
}

impl TargetState {
    fn observe(&mut self, candidate: Option<Target>) -> bool {
        if self.target == candidate {
            return false;
        }
        if self.target.as_ref().map(Target::identity) != candidate.as_ref().map(Target::identity) {
            self.item_revision = self.item_revision.wrapping_add(1);
        }
        // A temporarily unavailable route invalidates every older command,
        // even if the same player later advertises the same capability.
        self.control_revision = self.control_revision.wrapping_add(1);
        self.target = candidate;
        true
    }
}

#[derive(Clone, Copy, Debug)]
pub enum ServerControl {
    Play(bool),
    Seek(TimeSpan),
}

struct Command {
    control_revision: u64,
    control: ServerControl,
    reply: oneshot::Sender<Result<(), ServerError>>,
}

#[derive(Clone, Debug)]
pub struct ServerClient {
    target: watch::Receiver<TargetState>,
    commands: mpsc::Sender<Command>,
}

impl ServerClient {
    pub fn can_control(&self, control: ServerControl) -> bool {
        self.target
            .borrow()
            .target
            .as_ref()
            .is_some_and(|target| target.supports(control))
    }

    pub fn queue(&self, control: ServerControl) -> Result<ServerReply, ServerError> {
        let revision = self.target.borrow().item_revision;
        self.queue_at(control, revision)
    }

    pub fn queue_at(
        &self,
        control: ServerControl,
        revision: u64,
    ) -> Result<ServerReply, ServerError> {
        let state = self.target.borrow();
        let target = state.target.as_ref().ok_or(ServerError::NoSession)?;
        if state.item_revision != revision {
            return Err(ServerError::StaleSession);
        }
        if !target.supports(control) {
            return Err(ServerError::UnsupportedControl);
        }
        let (reply, receipt) = oneshot::channel();
        self.commands
            .try_send(Command {
                control_revision: state.control_revision,
                control,
                reply,
            })
            .map_err(|error| match error {
                mpsc::error::TrySendError::Full(_) => ServerError::Busy,
                mpsc::error::TrySendError::Closed(_) => ServerError::Disconnected,
            })?;
        Ok(ServerReply(receipt))
    }
}

#[derive(Debug)]
pub struct ServerReply(oneshot::Receiver<Result<(), ServerError>>);

impl ServerReply {
    pub async fn wait(self) -> Result<(), ServerError> {
        self.0.await.map_err(|_| ServerError::Disconnected)?
    }
}

#[derive(Debug)]
pub struct ServerSession {
    task: SourceTask<ServerError>,
    client: ServerClient,
}

impl ServerSession {
    pub async fn connect(
        api: ServerApi,
        device: String,
        automatic: bool,
    ) -> Result<(Self, MediaEvents), ServerError> {
        if device.trim().is_empty() {
            return Err(ServerError::MissingDevice);
        }
        let limit = if automatic {
            AUTO_TIMEOUT
        } else {
            REQUEST_TIMEOUT
        };
        let device = DeviceScope::new(api.kind, device, &api.device_list(limit).await?)?;
        let initial = api.active_session(&device, limit).await?;
        let (events, incoming) = mpsc::channel(32);
        let (commands, requests) = mpsc::channel(32);
        let (target, current) = watch::channel(TargetState::default());
        let writer_target = current.clone();
        let task = SourceTask::spawn(|stop| async move {
            tokio::select! {
                biased;
                () = stop.cancelled() => Ok(()),
                result = read(&api, &device, initial, &events, &target) => result,
                () = write(&api, requests, writer_target) => Ok(()),
            }
        });
        Ok((
            Self {
                client: ServerClient {
                    target: current,
                    commands,
                },
                task,
            },
            MediaEvents::new(incoming),
        ))
    }

    pub fn client(&self) -> ServerClient {
        self.client.clone()
    }

    pub async fn shutdown(self) -> Result<(), ServerError> {
        self.task.shutdown().await
    }
}

async fn read(
    api: &ServerApi,
    device: &DeviceScope,
    initial: Option<Session>,
    outgoing: &mpsc::Sender<MediaEvent>,
    target: &watch::Sender<TargetState>,
) -> Result<(), ServerError> {
    let mut clock = interval(POLL_INTERVAL);
    clock.set_missed_tick_behavior(MissedTickBehavior::Skip);
    clock.tick().await;
    let mut session = initial;
    let mut previous = None;
    let mut previous_controls = (false, false);
    loop {
        let candidate = session.as_ref().and_then(Session::target);
        let controls = candidate
            .as_ref()
            .map_or((false, false), |target| (target.play_pause, target.seek));
        target.send_if_modified(|state| state.observe(candidate));
        let revision = target.borrow().item_revision;
        let current = session
            .as_ref()
            .and_then(|session| session.playback(revision));
        for event in observe(current.as_ref(), previous.as_ref()) {
            if outgoing.send(event).await.is_err() {
                return Ok(());
            }
        }
        if api.kind == ServerKind::Plex && controls != previous_controls {
            if outgoing.send(MediaEvent::ControlsChanged).await.is_err() {
                return Ok(());
            }
            previous_controls = controls;
        }
        previous = current;
        clock.tick().await;
        session = api.active_session(device, REQUEST_TIMEOUT).await?;
    }
}

async fn write(
    api: &ServerApi,
    mut incoming: mpsc::Receiver<Command>,
    mut current: watch::Receiver<TargetState>,
) {
    while let Some(Command {
        control_revision,
        control,
        reply,
    }) = incoming.recv().await
    {
        let target = {
            let active = current.borrow();
            active
                .target
                .as_ref()
                .filter(|target| {
                    active.control_revision == control_revision && target.supports(control)
                })
                .cloned()
        };
        let result = match target {
            Some(target) => tokio::select! {
                biased;
                _ = current.wait_for(|state| state.control_revision != control_revision) => {
                    Err(ServerError::StaleSession)
                }
                result = api.control(&target, control) => result,
            },
            None => Err(ServerError::StaleSession),
        };
        let _ = reply.send(result);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::HttpRequest;
    use tokio::{net::TcpListener, time::timeout};

    async fn next_event(
        events: &mut MediaEvents,
    ) -> Result<MediaEvent, Box<dyn std::error::Error>> {
        let event = timeout(Duration::from_secs(3), events.recv()).await?;
        event.ok_or_else(|| "server session ended before its observation".into())
    }

    #[tokio::test]
    async fn jellyfin_uses_header_auth_selects_the_active_device_and_resets_on_stop()
    -> Result<(), Box<dyn std::error::Error>> {
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let address = listener.local_addr()?;
        let peer = tokio::spawn(async move {
            let mut sought = false;
            let active = r#"[{"Id":"other","DeviceId":"irrelevant"},{"Id":"stale","DeviceId":"room one"},{"Id":"room/play","DeviceId":"room one","SupportsRemoteControl":true,"PlayState":{"PositionTicks":12345678,"IsPaused":true,"CanSeek":true},"NowPlayingItem":{"Path":"/library/File.mkv","RunTimeTicks":300000000}}]"#;
            loop {
                let exchange = HttpRequest::accept(&listener).await?;
                let headers = &exchange.head;
                assert!(headers.contains("authorization: MediaBrowser"));
                assert!(headers.contains("Token=\"fixture-key\""));
                let request = exchange.line();
                assert!(!request.contains("fixture-key"));
                let (status, body) = match request {
                    "GET /jellyfin/Devices HTTP/1.1" => (
                        "200 OK",
                        r#"{"Items":[{"Id":"room one","Name":"TV","CustomName":"Living room","AppName":"Jellyfin Android TV"},{"Id":"room one","Name":"Duplicate"}]}"#,
                    ),
                    "GET /jellyfin/Sessions?DeviceId=room+one HTTP/1.1" if !sought => {
                        ("200 OK", active)
                    }
                    "GET /jellyfin/Sessions?DeviceId=room+one HTTP/1.1" => ("200 OK", "[]"),
                    "POST /jellyfin/Sessions/room%2Fplay/Playing/Seek?SeekPositionTicks=42000000 HTTP/1.1" =>
                    {
                        sought = true;
                        ("204 No Content", "")
                    }
                    other => panic!("unexpected server request {other}"),
                };
                exchange.reply(status, body).await?;
                if sought && body == "[]" {
                    break;
                }
            }
            Ok::<_, std::io::Error>(())
        });
        let endpoint = normalize_endpoint(&format!("http://{address}/jellyfin"))?;
        let api = ServerApi::new(
            ServerKind::Jellyfin,
            endpoint,
            "fixture-key",
            "0123456789abcdef",
        )?;
        let devices = api.devices().await?;
        assert_eq!(devices.len(), 1);
        assert_eq!(devices[0].name, "Living room");
        assert_eq!(devices[0].app_name, "Jellyfin Android TV");
        let (session, mut events) =
            ServerSession::connect(api, devices[0].id.clone(), false).await?;
        assert_eq!(
            next_event(&mut events).await?,
            MediaEvent::ItemChanged {
                path: Arc::from("/library/File.mkv"),
                revision: 1
            }
        );
        assert_eq!(
            next_event(&mut events).await?,
            MediaEvent::Duration(TimeSpan::from_ticks(300000000))
        );
        assert_eq!(
            next_event(&mut events).await?,
            MediaEvent::Position {
                time: TimeSpan::from_ticks(12345678),
                force_seek: true,
            }
        );
        assert_eq!(next_event(&mut events).await?, MediaEvent::Speed(1.0));
        assert_eq!(next_event(&mut events).await?, MediaEvent::Playing(false));
        session
            .client()
            .queue(ServerControl::Seek(TimeSpan::from_ticks(42000000)))?
            .wait()
            .await?;
        assert_eq!(next_event(&mut events).await?, MediaEvent::Reset);
        assert!(matches!(
            session.client().queue(ServerControl::Play(true)),
            Err(ServerError::NoSession)
        ));
        session.shutdown().await?;
        peer.await??;
        Ok(())
    }

    #[tokio::test]
    async fn plex_observes_account_without_remote_and_routes_controls_when_advertised()
    -> Result<(), Box<dyn std::error::Error>> {
        use std::sync::atomic::{AtomicU8, Ordering};

        const CONTROLLER: &str = "D0BC1C28-e1ad-431a-bcd9-ce1230aa22c9";
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let address = listener.local_addr()?;
        let advertised = Arc::new(AtomicU8::new(0));
        let advertise = advertised.clone();
        let peer = tokio::spawn(async move {
            loop {
                let exchange = HttpRequest::accept(&listener).await?;
                let headers = &exchange.head;
                assert!(headers.contains("x-plex-token: fixture-key"));
                assert!(headers.lines().any(
                    |line| line.strip_prefix("x-plex-client-identifier: ") == Some(CONTROLLER)
                ));
                assert!(headers.contains("accept: application/json"));
                assert!(headers.contains("x-plex-device-name: RustyFunPlayer"));
                let request = exchange.line();
                assert!(!request.contains("fixture-key"));
                let mut complete = false;
                let body = match request {
                    "GET /plex/accounts HTTP/1.1" => {
                        r#"{"MediaContainer":{"Account":[{"id":8,"name":"Alice"},{"id":8,"name":"Repeat"},{"id":9,"name":"   "}]}}"#
                    }
                    "GET /plex/clients HTTP/1.1" if advertise.load(Ordering::Acquire) == 1 => {
                        r#"{"MediaContainer":{"Server":[{"machineIdentifier":"different","protocolCapabilities":"playback"},{"machineIdentifier":"living-room","protocolCapabilities":"timeline,playback,navigation"}]}}"#
                    }
                    "GET /plex/clients HTTP/1.1" if advertise.load(Ordering::Acquire) == 2 => {
                        r#"{"MediaContainer":{"Server":[{"machineIdentifier":"living-room","protocolCapabilities":"playback"}]}}"#
                    }
                    "GET /plex/clients HTTP/1.1" => r#"{"MediaContainer":{"size":0}}"#,
                    "GET /plex/status/sessions HTTP/1.1" => {
                        r#"{"MediaContainer":{"Metadata":[{"sessionKey":"42","ratingKey":"1","type":"movie","viewOffset":1234,"duration":30000,"User":{"id":"8","title":"Alice"},"Player":{"machineIdentifier":"living-room","state":"paused"},"Media":[{"Part":[{"file":"/library/previous.mkv"}]},{"selected":true,"Part":[{"file":"/library/scene.mkv","selected":true}]}]},{"sessionKey":"98","ratingKey":"2","type":"movie","viewOffset":10000,"User":{"id":7},"Player":{"machineIdentifier":"different","state":"playing"},"Media":[{"Part":[{"file":"/library/another-account.mkv"}]}]}]}}"#
                    }
                    "GET /plex/player/timeline/poll?wait=0&commandID=1 HTTP/1.1" => {
                        assert!(headers.contains("x-plex-target-client-identifier: living-room"));
                        ""
                    }
                    "GET /plex/player/playback/seekTo?type=video&commandID=2&offset=4200 HTTP/1.1" =>
                    {
                        assert!(headers.contains("x-plex-target-client-identifier: living-room"));
                        ""
                    }
                    "GET /plex/player/playback/play?type=video&commandID=3 HTTP/1.1" => {
                        assert!(headers.contains("x-plex-target-client-identifier: living-room"));
                        complete = true;
                        ""
                    }
                    other => panic!("unexpected request {other}"),
                };
                exchange.reply("200 OK", body).await?;
                if complete {
                    return Ok::<_, std::io::Error>(());
                }
            }
        });

        let endpoint = normalize_endpoint(&format!("http://{address}/plex"))?;
        let api = ServerApi::new(ServerKind::Plex, endpoint, "fixture-key", CONTROLLER)?;
        let accounts = api.devices().await?;
        assert_eq!(accounts.len(), 1);
        assert_eq!(
            (accounts[0].id.as_str(), accounts[0].name.as_str()),
            ("8", "Alice")
        );
        let (session, mut events) = ServerSession::connect(api, "8".into(), false).await?;
        let client = session.client();
        assert_eq!(
            next_event(&mut events).await?,
            MediaEvent::ItemChanged {
                path: Arc::from("/library/scene.mkv"),
                revision: 1,
            }
        );
        assert_eq!(
            next_event(&mut events).await?,
            MediaEvent::Duration(TimeSpan::from_ticks(300000000))
        );
        assert_eq!(
            next_event(&mut events).await?,
            MediaEvent::Position {
                time: TimeSpan::from_ticks(12340000),
                force_seek: true,
            }
        );
        assert_eq!(next_event(&mut events).await?, MediaEvent::Speed(1.0));
        assert_eq!(next_event(&mut events).await?, MediaEvent::Playing(false));
        let seek = ServerControl::Seek(TimeSpan::from_ticks(42000000));
        assert!(matches!(
            client.queue(seek),
            Err(ServerError::UnsupportedControl)
        ));
        advertised.store(1, Ordering::Release);
        timeout(Duration::from_secs(3), async {
            loop {
                match client.queue_at(seek, 1) {
                    Ok(reply) => return reply.wait().await,
                    Err(ServerError::UnsupportedControl) => {
                        tokio::time::sleep(Duration::from_millis(25)).await
                    }
                    Err(error) => return Err(error),
                }
            }
        })
        .await??;
        advertised.store(2, Ordering::Release);
        let mut current = client.target.clone();
        let state = timeout(
            Duration::from_secs(3),
            current.wait_for(|state| {
                state.target.as_ref().is_some_and(|target| {
                    target.play_pause
                        && target
                            .plex_route
                            .as_ref()
                            .is_some_and(|route| !route.timeline)
                })
            }),
        )
        .await??;
        assert_eq!(state.item_revision, 1);
        drop(state);
        client
            .queue_at(ServerControl::Play(true), 1)?
            .wait()
            .await?;
        session.shutdown().await?;
        peer.await??;
        Ok(())
    }

    #[test]
    fn rejects_embedded_credentials_or_query() -> Result<(), ServerError> {
        for endpoint in [
            "file:///tmp/script",
            "https://user:key@server",
            "https://server/?api_key=value",
            "https://server/#fragment",
        ] {
            assert!(normalize_endpoint(endpoint).is_err());
        }
        assert_eq!(
            normalize_endpoint("https://[::1]:8999/media")?.as_str(),
            "https://[::1]:8999/media/"
        );
        Ok(())
    }

    #[test]
    fn android_integrated_session_is_correlated_to_registered_device_and_user()
    -> Result<(), Box<dyn std::error::Error>> {
        let devices: Vec<DeviceInfo> = serde_json::from_str(
            r#"[
          {"Id":"test-device","AppName":"Jellyfin Android","LastUserId":"1234567890abcdef1234567890abcdef"},
          {"Id":"other-device","AppName":"Jellyfin Web","LastUserId":"1234567890abcdef1234567890abcdef"}
        ]"#,
        )?;
        let selected = DeviceScope::new(ServerKind::Jellyfin, "test-device".into(), &devices)?;
        let alias = "test-device1234567890abcdef1234567890abcdef";
        assert_eq!(selected.alias.as_deref(), Some(alias));
        let session: Session = serde_json::from_value(serde_json::json!({
            "Id": "native-player", "DeviceId": alias,
        }))?;
        assert!(selected.contains(&session));
        let unrelated: Session =
            serde_json::from_str(r#"{"Id":"wrong","DeviceId":"test-deviceunrelated"}"#)?;
        assert!(!selected.contains(&unrelated));
        assert!(matches!(
            DeviceScope::new(ServerKind::Jellyfin, "missing".into(), &devices),
            Err(ServerError::UnknownDevice)
        ));
        assert!(
            DeviceScope::new(ServerKind::Jellyfin, "other-device".into(), &devices)?
                .alias
                .is_none()
        );
        Ok(())
    }

    #[test]
    fn lost_position_pauses_motion_and_the_next_observation_forces_a_seek()
    -> Result<(), Box<dyn std::error::Error>> {
        let parse = |position| -> Result<Observation, Box<dyn std::error::Error>> {
            let session: Session = serde_json::from_value(serde_json::json!({
                "Id": "peer",
                "PlayState": { "PositionTicks": position, "IsPaused": false },
                "NowPlayingItem": { "Id": "item", "Path": "/fixture.mp4", "RunTimeTicks": 100000000 },
            }))?;
            session
                .playback(1)
                .ok_or_else(|| "missing active observation".into())
        };
        let prior = parse(Some(20_000_000))?;
        let missing = parse(None)?;
        let resumed = parse(Some(21_000_000))?;
        assert_eq!(
            observe(Some(&missing), Some(&prior)),
            [MediaEvent::Playing(false)]
        );
        assert_eq!(
            observe(Some(&resumed), Some(&missing)),
            [
                MediaEvent::Position {
                    time: TimeSpan::from_ticks(21_000_000),
                    force_seek: true
                },
                MediaEvent::Playing(true),
            ]
        );
        Ok(())
    }

    #[test]
    fn control_from_an_older_presentation_cannot_admit_on_replacement()
    -> Result<(), Box<dyn std::error::Error>> {
        let session: Session = serde_json::from_str(
            r#"{
          "Id":"same-session","NowPlayingItem":{"Id":"file-b","Path":"/fixture.mp4"},
          "PlayState":{"CanSeek":true,"PositionTicks":0}
        }"#,
        )?;
        let (_, target) = watch::channel(TargetState {
            item_revision: 2,
            control_revision: 4,
            target: session.target(),
        });
        let (commands, mut admitted) = mpsc::channel(1);
        let client = ServerClient { target, commands };
        let seek = ServerControl::Seek(TimeSpan::from_ticks(123456));
        assert!(matches!(
            client.queue_at(seek, 1),
            Err(ServerError::StaleSession)
        ));
        assert!(admitted.try_recv().is_err());
        drop(client.queue_at(seek, 2)?);
        assert_eq!(admitted.try_recv()?.control_revision, 4);
        Ok(())
    }
    #[tokio::test]
    async fn queued_controls_do_not_survive_capability_or_player_replacement()
    -> Result<(), Box<dyn std::error::Error>> {
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let api = ServerApi::new(
            ServerKind::Plex,
            normalize_endpoint(&format!("http://{}", listener.local_addr()?))?,
            "fixture-token",
            "0123456789abcdef",
        )?;
        let mut session: Session = serde_json::from_str(
            r#"{"Id":"same-session","NowPlayingItem":{"Id":"same-item","Path":"/fixture.mp4"},"PlayState":{"CanSeek":true,"PositionTicks":0}}"#,
        )?;
        session.plex_route = Some(PlexRoute {
            machine: "player-a".into(),
            stream: "video",
            timeline: false,
        });
        let mut initial = TargetState::default();
        assert!(initial.observe(session.target()));
        let (updates, target) = watch::channel(initial);
        let (commands, admitted) = mpsc::channel(4);
        let client = ServerClient { target, commands };
        let seek = ServerControl::Seek(TimeSpan::from_ticks(100_000));
        let observed = client.queue_at(seek, 1)?;
        session.supports_remote_control = Some(false);
        updates.send_modify(|state| {
            state.observe(session.target());
        });
        assert!(matches!(
            client.queue_at(seek, 1),
            Err(ServerError::UnsupportedControl)
        ));
        session.supports_remote_control = Some(true);
        updates.send_modify(|state| {
            state.observe(session.target());
        });
        assert_eq!(updates.borrow().item_revision, 1);
        let queued = client.queue_at(seek, 1)?;
        session.plex_route = Some(PlexRoute {
            machine: "player-b".into(),
            stream: "video",
            timeline: false,
        });
        updates.send_modify(|state| {
            state.observe(session.target());
        });
        assert_eq!(updates.borrow().item_revision, 2);
        let current = client.target.clone();
        drop(client);
        let actor = tokio::spawn(async move { write(&api, admitted, current).await });
        assert!(matches!(
            observed.wait().await,
            Err(ServerError::StaleSession)
        ));
        assert!(matches!(
            queued.wait().await,
            Err(ServerError::StaleSession)
        ));
        // Neither blocked command reaches either player.
        assert!(
            timeout(Duration::from_millis(30), listener.accept())
                .await
                .is_err()
        );
        actor.await?;
        Ok(())
    }
}
