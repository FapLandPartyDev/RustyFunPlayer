//! A dedicated Chromium window and private browser IPC for HTML video playback.

#![cfg(unix)]

use std::{
    fs::DirBuilder,
    io,
    os::unix::fs::DirBuilderExt,
    path::PathBuf,
    process::Stdio,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

use rfp_core::time::TimeSpan;
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    process::{Child, ChildStdin, ChildStdout, Command},
    sync::mpsc,
    time::{Instant, MissedTickBehavior, interval, timeout},
};
use tokio_util::sync::CancellationToken;
use url::Url;

use crate::{
    session_task::{SourceTask, until_cancelled},
    sources::media::{MediaEvent, MediaEvents},
};

// Cold Chromium and renderer startup can be slow on software-rendered desktops.
// Cancellation is independent of this allowance, and motion starts after it.
const START_TIMEOUT: Duration = Duration::from_secs(75);
const COMMAND_TIMEOUT: Duration = Duration::from_secs(5);
const RECOVERY_TIMEOUT: Duration = Duration::from_secs(60);
// A stalled browser cannot continue driving extrapolated motion for the full
// desktop command deadline.
const ACTIVE_TIMEOUT: Duration = Duration::from_millis(750);
const SAMPLE_INTERVAL: Duration = Duration::from_millis(100);
const MAX_MESSAGE: usize = 1024 * 1024;
const WORLD_NAME: &str = "RustyFunPlayer";
const PLAYER: &str = include_str!("web/player.js");

#[derive(Clone, Debug)]
pub struct BrowserSettings {
    pub executable: PathBuf,
    pub profile: PathBuf,
    pub start_page: String,
    pub private: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum WebError {
    #[error("Enter an HTTP or HTTPS start page")]
    StartPage,
    #[error("Could not start the native browser")]
    Launch(#[source] io::Error),
    #[error("The native browser connection closed")]
    Closed,
    #[error("The native browser did not respond")]
    Timeout,
    #[error("Native browser startup cancelled")]
    Cancelled,
    #[error("The browser returned an invalid response")]
    Response,
    #[error("The native browser connection failed")]
    Io(#[from] io::Error),
    #[error("The native browser session failed")]
    Worker(#[from] tokio::task::JoinError),
}

pub fn start_url(value: &str) -> Result<Url, WebError> {
    let value = value.trim();
    if value.is_empty() || value == "about:blank" {
        return Url::parse("about:blank").map_err(|_| WebError::StartPage);
    }
    let url = Url::parse(value).map_err(|_| WebError::StartPage)?;
    if !matches!(url.scheme(), "http" | "https")
        || url.host().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err(WebError::StartPage);
    }
    Ok(url)
}

#[derive(Clone, Debug)]
pub enum WebControl {
    Play(bool),
    Seek(TimeSpan),
    Speed(f64),
    Navigate(String),
}

#[derive(Debug)]
pub struct Session {
    task: SourceTask<WebError>,
    client: Client,
}

impl Session {
    pub async fn start(
        settings: BrowserSettings,
        stop: CancellationToken,
    ) -> Result<(Self, MediaEvents), WebError> {
        let start = start_url(&settings.start_page)?;
        let profile = settings.profile.clone();
        tokio::task::spawn_blocking(move || {
            DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(profile)
        })
        .await??;
        if stop.is_cancelled() {
            return Err(WebError::Cancelled);
        }
        let mut profile_flag = std::ffi::OsString::from("--user-data-dir=");
        profile_flag.push(settings.profile);
        // Chromium consumes protocol messages on fd 3 and writes replies on
        // fd 4. Duplicate the owned child pipes with a constant shell command.
        // User configuration is passed only as separate arguments.
        let mut command = Command::new("/bin/sh");
        command
            .args([
                "-c",
                "exec 3<&0 4>&1 </dev/null >/dev/null; exec \"$@\"",
                "rfp-web",
            ])
            .arg(settings.executable)
            .arg(profile_flag)
            .args([
                "--remote-debugging-pipe",
                "--no-first-run",
                "--no-default-browser-check",
                "--disable-background-mode",
                "--new-window",
            ]);
        if settings.private {
            command.arg("--incognito");
        }
        let mut child = command
            .arg(start.as_str())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .map_err(WebError::Launch)?;
        let mut browser = Protocol::new(&mut child)?;
        let handshake = timeout(START_TIMEOUT, async {
            browser.call(None, "Browser.getVersion", json!({})).await?;
            loop {
                let targets = browser.call(None, "Target.getTargets", json!({})).await?;
                let pages = targets["targetInfos"]
                    .as_array()
                    .ok_or(WebError::Response)?;
                if pages.iter().any(|page| page["type"] == "page") {
                    break Ok::<_, WebError>(());
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        });
        let ready = tokio::select! {
            biased;
            () = stop.cancelled() => Err(WebError::Cancelled),
            result = handshake => result.unwrap_or(Err(WebError::Timeout)),
        };
        if let Err(error) = ready {
            let _ = child.kill().await;
            return Err(error);
        }
        browser.deadline = COMMAND_TIMEOUT;
        let (events, incoming) = mpsc::channel(64);
        let (controls, pending) = mpsc::channel(32);
        let revision = Arc::new(AtomicU64::new(0));
        let signals = revision.clone();
        let task = SourceTask::spawn_with(stop, |cancelled| async move {
            let result =
                until_cancelled(&cancelled, run(&mut browser, &events, pending, &signals)).await;
            if cancelled.is_cancelled() || events.is_closed() {
                let _ = timeout(
                    Duration::from_secs(1),
                    browser.call(None, "Browser.close", json!({})),
                )
                .await;
            }
            if timeout(Duration::from_secs(2), child.wait()).await.is_err() {
                child.kill().await?;
            }
            result
        });
        Ok((
            Self {
                client: Client { controls, revision },
                task,
            },
            MediaEvents::new(incoming),
        ))
    }

    pub fn client(&self) -> Client {
        self.client.clone()
    }

    pub async fn shutdown(self) -> Result<(), WebError> {
        self.task.shutdown().await
    }
}

#[derive(Clone, Debug)]
pub struct Client {
    controls: mpsc::Sender<(u64, WebControl)>,
    revision: Arc<AtomicU64>,
}

impl Client {
    pub fn revision(&self) -> Option<u64> {
        let revision = self.revision.load(Ordering::Acquire);
        (revision != 0).then_some(revision)
    }

    pub fn send(&self, control: WebControl) -> Result<(), WebError> {
        self.send_at(self.revision(), control)
    }

    pub fn send_at(&self, expected: Option<u64>, control: WebControl) -> Result<(), WebError> {
        let revision = expected.unwrap_or_default();
        if revision == 0 && !matches!(control, WebControl::Navigate(_)) {
            return Err(WebError::Response);
        }
        self.controls
            .try_send((revision, control))
            .map_err(|error| {
                if matches!(error, mpsc::error::TrySendError::Full(_)) {
                    WebError::Timeout
                } else {
                    WebError::Closed
                }
            })
    }
}

struct Protocol {
    input: ChildStdin,
    output: BufReader<ChildStdout>,
    message: Vec<u8>,
    /// Set while skipping a message over [`MAX_MESSAGE`], with its reply ID.
    oversized: Option<Option<u64>>,
    pending_write: Vec<u8>,
    written: usize,
    next_id: u64,
    deadline: Duration,
    attached_session: Option<String>,
    world: Option<IsolatedContext>,
}

struct IsolatedContext {
    id: u64,
    frame: String,
    unique: String,
}

impl Protocol {
    fn new(child: &mut Child) -> Result<Self, WebError> {
        Ok(Self {
            input: child.stdin.take().ok_or(WebError::Closed)?,
            output: BufReader::new(child.stdout.take().ok_or(WebError::Closed)?),
            message: Vec::new(),
            oversized: None,
            pending_write: Vec::new(),
            written: 0,
            next_id: 0,
            deadline: START_TIMEOUT,
            attached_session: None,
            world: None,
        })
    }

    async fn call(
        &mut self,
        session: Option<&str>,
        method: &str,
        params: Value,
    ) -> Result<Value, WebError> {
        self.next_id += 1;
        let id = self.next_id;
        let mut request = json!({"id": id, "method": method, "params": params});
        if let Some(session) = session {
            request["sessionId"] = json!(session);
        }
        let mut encoded = serde_json::to_vec(&request).map_err(|_| WebError::Response)?;
        encoded.push(0);
        timeout(self.deadline, async {
            self.flush_request().await?;
            self.pending_write = encoded;
            self.flush_request().await?;
            loop {
                let value = self.read().await?;
                if value["id"].as_u64() != Some(id) {
                    self.observe_context(&value);
                    continue;
                }
                if value.get("error").is_some() {
                    return Err(WebError::Response);
                }
                return value.get("result").cloned().ok_or(WebError::Response);
            }
        })
        .await
        .map_err(|_| WebError::Timeout)?
    }

    async fn flush_request(&mut self) -> Result<(), WebError> {
        // A timed-out request can leave a partial write. Finish its frame
        // before sending anything else so Chromium can parse the next ID.
        while self.written < self.pending_write.len() {
            let count = self
                .input
                .write(&self.pending_write[self.written..])
                .await?;
            if count == 0 {
                return Err(io::Error::from(io::ErrorKind::WriteZero).into());
            }
            self.written += count;
        }
        self.pending_write.clear();
        self.written = 0;
        Ok(())
    }

    async fn read(&mut self) -> Result<Value, WebError> {
        loop {
            let chunk = self.output.fill_buf().await?;
            if chunk.is_empty() {
                return Err(WebError::Closed);
            }
            let zero = chunk.iter().position(|byte| *byte == 0);
            let count = zero.unwrap_or(chunk.len());
            if let Some(reply) = self.oversized {
                // Skip the rest of an oversized message up to its delimiter.
                self.output.consume(count + usize::from(zero.is_some()));
                if zero.is_some() {
                    self.oversized = None;
                    if let Some(id) = reply {
                        // Fails the call waiting for this reply. Other
                        // readers ignore a message without a method.
                        return Ok(json!({"id": id, "error": {"message": "oversized reply"}}));
                    }
                }
                continue;
            }
            if self.message.len() + count > MAX_MESSAGE {
                let mut start = std::mem::take(&mut self.message);
                start.extend_from_slice(&chunk[..count.min(64)]);
                self.oversized = Some(leading_id(&start));
                continue;
            }
            self.message.extend_from_slice(&chunk[..count]);
            self.output.consume(count + usize::from(zero.is_some()));
            if zero.is_some() {
                let result = serde_json::from_slice(&self.message).map_err(|_| WebError::Response);
                self.message.clear();
                return result;
            }
        }
    }

    fn observe_context(&mut self, event: &Value) {
        if self.attached_session.as_deref() != event["sessionId"].as_str() {
            return;
        }
        let params = &event["params"];
        match event["method"].as_str() {
            Some("Runtime.executionContextCreated") => {
                let context = &params["context"];
                if context["name"] == WORLD_NAME
                    && let (Some(id), Some(frame), Some(unique)) = (
                        context["id"].as_u64(),
                        context["auxData"]["frameId"].as_str(),
                        context["uniqueId"].as_str(),
                    )
                {
                    self.world = Some(IsolatedContext {
                        id,
                        frame: frame.to_owned(),
                        unique: unique.to_owned(),
                    });
                }
            }
            Some("Runtime.executionContextDestroyed") => {
                if self.world.as_ref().is_some_and(|world| {
                    params["executionContextUniqueId"] == world.unique.as_str()
                }) {
                    self.world = None;
                }
            }
            Some("Runtime.executionContextsCleared") => self.world = None,
            _ => {}
        }
    }

    async fn unique_context(&mut self, id: u64, frame: &str) -> Result<String, WebError> {
        timeout(self.deadline, async {
            loop {
                if let Some(world) = self
                    .world
                    .as_ref()
                    .filter(|world| world.id == id && world.frame == frame)
                {
                    return Ok(world.unique.clone());
                }
                let event = self.read().await?;
                self.observe_context(&event);
            }
        })
        .await
        .map_err(|_| WebError::Timeout)?
    }

    async fn expression(
        &mut self,
        session: &str,
        context: &str,
        expression: &str,
        user_gesture: bool,
    ) -> Result<Value, WebError> {
        let response = self
            .call(
                Some(session),
                "Runtime.evaluate",
                json!({
                    "expression": expression, "uniqueContextId": context,
                    "returnByValue": true, "awaitPromise": true, "userGesture": user_gesture,
                }),
            )
            .await?;
        if response.get("exceptionDetails").is_some() {
            return Err(WebError::Response);
        }
        Ok(response["result"]["value"].clone())
    }
}

/// The reply ID at the start of a message. Chromium writes `id` first in
/// replies and leaves it out of events.
fn leading_id(message: &[u8]) -> Option<u64> {
    let text = std::str::from_utf8(message)
        .or_else(|error| std::str::from_utf8(&message[..error.valid_up_to()]))
        .ok()?;
    let rest = text.trim_start().strip_prefix('{')?.trim_start();
    let rest = rest.strip_prefix("\"id\"")?.trim_start();
    let rest = rest.strip_prefix(':')?.trim_start();
    let digits = rest.find(|character: char| !character.is_ascii_digit())?;
    rest[..digits].parse().ok()
}

struct Page {
    target: String,
    session: String,
    runtime_enabled: bool,
    context: Option<String>,
}

impl Page {
    async fn prepare_context(&mut self, browser: &mut Protocol) -> Result<(), WebError> {
        if self.context.is_some() {
            return Ok(());
        }
        let tree = browser
            .call(Some(&self.session), "Page.getFrameTree", json!({}))
            .await?;
        let frame = tree["frameTree"]["frame"]["id"]
            .as_str()
            .ok_or(WebError::Response)?;
        let world = browser
            .call(
                Some(&self.session),
                "Page.createIsolatedWorld",
                json!({"frameId": frame, "worldName": WORLD_NAME}),
            )
            .await?;
        let context = world["executionContextId"]
            .as_u64()
            .ok_or(WebError::Response)?;
        let context = browser.unique_context(context, frame).await?;
        browser
            .expression(
                &self.session,
                &context,
                &format!("void (globalThis.rfpReadVideo = ({PLAYER}))"),
                false,
            )
            .await?;
        self.context = Some(context);
        Ok(())
    }

    async fn evaluate(
        &mut self,
        browser: &mut Protocol,
        argument: &str,
        user_gesture: bool,
    ) -> Result<Value, WebError> {
        self.prepare_context(browser).await?;
        let context = self.context.as_deref().ok_or(WebError::Response)?;
        let result = browser
            .expression(
                &self.session,
                context,
                &format!("globalThis.rfpReadVideo({argument})"),
                user_gesture,
            )
            .await;
        if matches!(result, Err(WebError::Response)) {
            self.context = None;
        }
        result
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Sample {
    media: String,
    item: String,
    time: f64,
    duration: Option<f64>,
    playing: bool,
    seeking: bool,
    speed: f64,
}

struct Playback {
    revision: u64,
    observed: Option<(Sample, Instant)>,
}

impl Playback {
    fn response_window(&self) -> Duration {
        if self
            .observed
            .as_ref()
            .is_some_and(|(sample, _)| sample.playing)
        {
            ACTIVE_TIMEOUT
        } else {
            COMMAND_TIMEOUT
        }
    }

    async fn update(
        &mut self,
        sample: Option<Sample>,
        events: &mpsc::Sender<MediaEvent>,
        revision: &AtomicU64,
    ) -> Result<(), WebError> {
        let previous = self.observed.take();
        let now = Instant::now();
        let Some(sample) = sample else {
            revision.store(0, Ordering::Release);
            if previous.is_some() {
                emit(events, MediaEvent::Reset).await?;
            }
            return Ok(());
        };
        let changed = previous
            .as_ref()
            .is_none_or(|(old, _)| old.item != sample.item || old.media != sample.media);
        if changed {
            self.revision = self.revision.wrapping_add(1).max(1);
            revision.store(self.revision, Ordering::Release);
            emit(
                events,
                MediaEvent::ItemChanged {
                    path: Arc::from(sample.media.as_str()),
                    revision: self.revision,
                },
            )
            .await?;
            emit(events, MediaEvent::ControlsChanged).await?;
        }
        if changed
            || previous
                .as_ref()
                .is_none_or(|(old, _)| old.duration != sample.duration)
        {
            let duration = sample
                .duration
                .and_then(|value| TimeSpan::from_seconds(value).ok());
            emit(
                events,
                duration.map_or(MediaEvent::DurationCleared, MediaEvent::Duration),
            )
            .await?;
        }
        if changed
            || previous
                .as_ref()
                .is_none_or(|(old, _)| old.speed != sample.speed)
        {
            emit(events, MediaEvent::Speed(sample.speed)).await?;
        }
        let force_seek = changed
            || sample.seeking
            || previous.as_ref().is_some_and(|(last, sent)| {
                let elapsed = if last.playing {
                    (now - *sent).as_secs_f64() * last.speed
                } else {
                    0.0
                };
                (sample.time - last.time - elapsed).abs() > 0.35
            });
        if let Ok(time) = TimeSpan::from_seconds(sample.time) {
            emit(events, MediaEvent::Position { time, force_seek }).await?;
        }
        if changed
            || previous
                .as_ref()
                .is_none_or(|(old, _)| old.playing != sample.playing)
        {
            emit(events, MediaEvent::Playing(sample.playing)).await?;
        }
        self.observed = Some((sample, now));
        Ok(())
    }
}

async fn emit(events: &mpsc::Sender<MediaEvent>, event: MediaEvent) -> Result<(), WebError> {
    events.send(event).await.map_err(|_| WebError::Closed)
}

async fn sample_page(
    browser: &mut Protocol,
    attached: &mut Option<Page>,
) -> Result<Option<Sample>, WebError> {
    let found = browser.call(None, "Target.getTargets", json!({})).await?;
    let targets = found["targetInfos"].as_array().ok_or(WebError::Response)?;
    let pages = || targets.iter().filter(|info| info["type"] == "page");
    let page = attached
        .as_ref()
        .and_then(|page| pages().find(|info| info["targetId"] == page.target.as_str()))
        .or_else(|| pages().min_by_key(|page| page["openerId"].is_string()));
    let Some(page) = page else {
        return Err(WebError::Closed);
    };
    let target = page["targetId"].as_str().ok_or(WebError::Response)?;
    if attached.as_ref().is_none_or(|page| page.target != target) {
        let response = browser
            .call(
                None,
                "Target.attachToTarget",
                json!({"targetId": target, "flatten": true}),
            )
            .await?;
        let session = response["sessionId"].as_str().ok_or(WebError::Response)?;
        browser.attached_session = Some(session.to_owned());
        browser.world = None;
        *attached = Some(Page {
            target: target.to_owned(),
            session: session.to_owned(),
            runtime_enabled: false,
            context: None,
        });
    }
    let page = attached.as_mut().ok_or(WebError::Response)?;
    if !page.runtime_enabled {
        browser
            .call(Some(&page.session), "Runtime.enable", json!({}))
            .await?;
        page.runtime_enabled = true;
    }
    match page.evaluate(browser, "null", false).await {
        Ok(value) => serde_json::from_value(value).map_err(|_| WebError::Response),
        // Navigation can destroy the isolated JavaScript context mid-call.
        Err(WebError::Response) => Ok(None),
        Err(error) => Err(error),
    }
}

async fn run(
    browser: &mut Protocol,
    events: &mpsc::Sender<MediaEvent>,
    mut controls: mpsc::Receiver<(u64, WebControl)>,
    revision: &AtomicU64,
) -> Result<(), WebError> {
    let mut sample_time = interval(SAMPLE_INTERVAL);
    sample_time.set_missed_tick_behavior(MissedTickBehavior::Skip);
    let mut playback = Playback {
        revision: 0,
        observed: None,
    };
    let mut attached: Option<Page> = None;
    let mut recovery_started = None;
    loop {
        tokio::select! {
            _ = events.closed() => return Ok(()),
            // Navigation can be queued as soon as startup finds a tab.
            // Leave controls in the bounded queue until the tab is attached.
            command = controls.recv(), if attached.is_some() => {
                let Some((generation, command)) = command else { return Ok(()) };
                let Some(page) = &mut attached else { continue };
                if let WebControl::Navigate(path) = command {
                    if let Ok(url) = start_url(&path) {
                        playback.update(None, events, revision).await?;
                        let navigated = browser
                            .call(Some(&page.session), "Page.navigate", json!({"url": url.as_str()}))
                            .await;
                        page.context = None;
                        match navigated {
                            Ok(_) => {}
                            Err(WebError::Timeout) => {
                                recover(&mut recovery_started, &mut playback, events, revision).await?;
                            }
                            Err(error) => return Err(error),
                        }
                    }
                    continue;
                }
                if let Some((sample, _)) = &playback.observed
                    && revision.load(Ordering::Acquire) == generation
                {
                    let user_gesture = matches!(command, WebControl::Play(true));
                    let action = match command {
                        WebControl::Play(playing) => json!(["play", playing]),
                        WebControl::Seek(time) => json!(["seek", time.seconds()]),
                        WebControl::Speed(speed) if speed.is_finite() && (0.0625..=16.0).contains(&speed) => json!(["speed", speed]),
                        WebControl::Speed(_) | WebControl::Navigate(_) => continue,
                    };
                    let request = json!({"item": sample.item, "media": sample.media, "action": action});
                    let expression = request.to_string();
                    let response = timeout(
                        playback.response_window(),
                        page.evaluate(browser, &expression, user_gesture),
                    ).await.unwrap_or(Err(WebError::Timeout));
                    match response {
                        Ok(_) | Err(WebError::Response) => {}
                        // A slow reply drops this control like a slow poll:
                        // motion stops and the session keeps its browser.
                        Err(WebError::Timeout) => {
                            recover(&mut recovery_started, &mut playback, events, revision).await?;
                        }
                        Err(error) => {
                            playback.update(None, events, revision).await?;
                            return Err(error);
                        }
                    }
                }
            },

            _ = sample_time.tick() => {
                let response = timeout(playback.response_window(), sample_page(browser, &mut attached))
                    .await.unwrap_or(Err(WebError::Timeout));
                match response {
                    Ok(sample) => {
                        recovery_started = None;
                        playback.update(sample, events, revision).await?;
                    }
                    Err(WebError::Timeout) => {
                        recover(&mut recovery_started, &mut playback, events, revision).await?;
                    }
                    Err(error) => {
                        playback.update(None, events, revision).await?;
                        return if matches!(error, WebError::Closed) { Ok(()) } else { Err(error) };
                    }
                }
            }
        }
    }
}

/// Stops driving motion before retrying a cold, suspended or temporarily busy
/// renderer. No control is replayed. Only a browser that stays unresponsive
/// for the whole recovery window ends the session.
async fn recover(
    started: &mut Option<Instant>,
    playback: &mut Playback,
    events: &mpsc::Sender<MediaEvent>,
    revision: &AtomicU64,
) -> Result<(), WebError> {
    let started = started.get_or_insert_with(Instant::now);
    playback.update(None, events, revision).await?;
    if started.elapsed() >= RECOVERY_TIMEOUT {
        return Err(WebError::Timeout);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::PermissionsExt};

    #[test]
    fn web_start_pages_reject_local_files_and_embedded_credentials() -> Result<(), WebError> {
        for address in [
            "file:///tmp/clip.webm",
            "https://user:secret@example.invalid",
            "data:text/html,media",
        ] {
            assert!(matches!(start_url(address), Err(WebError::StartPage)));
        }
        assert_eq!(start_url("")?.as_str(), "about:blank");
        assert_eq!(start_url("http://127.0.0.1:8765/")?.port(), Some(8765));
        Ok(())
    }

    #[tokio::test]
    async fn queued_navigation_survives_initial_tab_attachment()
    -> Result<(), Box<dyn std::error::Error>> {
        let directory = tempfile::tempdir()?;
        let navigation = directory.path().join("navigation");
        let mut child = Command::new("bash")
            .args([
                "-c",
                r#"
                retry=yes
                while IFS= read -r -d '' request; do
                    id=${request#*'"id":'}
                    id=${id%%,*}
                    result='{}'
                    case "$request" in
                        *'"method":"Target.getTargets"'*)
                            result='{"targetInfos":[{"type":"page","targetId":"tab"}]}'
                            ;;
                        *'"method":"Target.attachToTarget"'*)
                            if [ "$retry" = yes ]; then
                                retry=no
                                continue
                            fi
                            result='{"sessionId":"attached"}'
                            ;;
                        *'"method":"Page.navigate"'*)
                            printf '%s\n' "$request" > "$1"
                            ;;
                    esac
                    printf '{"id":%s,"result":%s}\000' "$id" "$result"
                done
                "#,
                "rfp-web-fixture",
            ])
            .arg(&navigation)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .kill_on_drop(true)
            .spawn()?;
        let mut browser = Protocol::new(&mut child)?;
        // Drop one attachment reply and let the worker retry on its next tick.
        browser.deadline = Duration::from_millis(25);
        let (controls, pending) = mpsc::channel(1);
        let revision = Arc::new(AtomicU64::new(0));
        let client = Client {
            controls,
            revision: revision.clone(),
        };
        let url = "https://example.invalid/start";
        client.send(WebControl::Navigate(url.into()))?;
        let (events, _incoming) = mpsc::channel(1);
        let request = timeout(Duration::from_secs(5), async {
            tokio::select! {
                result = run(&mut browser, &events, pending, &revision) => {
                    result?;
                    Err(WebError::Closed)
                }
                request = async {
                    loop {
                        if let Ok(request) = fs::read_to_string(&navigation)
                            && !request.is_empty()
                        {
                            break request;
                        }
                        tokio::time::sleep(Duration::from_millis(10)).await;
                    }
                } => Ok(request),
            }
        })
        .await??;
        let request: Value = serde_json::from_str(&request)?;
        assert_eq!(request["sessionId"], "attached");
        assert_eq!(request["params"]["url"], url);
        drop(browser);
        assert!(
            timeout(Duration::from_secs(5), child.wait())
                .await??
                .success()
        );
        Ok(())
    }

    #[tokio::test]
    async fn a_slow_control_reply_keeps_the_playing_session()
    -> Result<(), Box<dyn std::error::Error>> {
        let directory = tempfile::tempdir()?;
        let controls_seen = directory.path().join("controls");
        let mut child = Command::new("bash")
            .args([
                "-c",
                r#"
                while IFS= read -r -d '' request; do
                    id=${request#*'"id":'}
                    id=${id%%,*}
                    result='{}'
                    case "$request" in
                        *'"method":"Target.getTargets"'*)
                            result='{"targetInfos":[{"type":"page","targetId":"tab"}]}'
                            ;;
                        *'"method":"Target.attachToTarget"'*)
                            result='{"sessionId":"attached"}'
                            ;;
                        *'"method":"Page.getFrameTree"'*)
                            result='{"frameTree":{"frame":{"id":"frame"}}}'
                            ;;
                        *'"method":"Page.createIsolatedWorld"'*)
                            printf '{"id":%s,"result":{"executionContextId":7}}\000' "$id"
                            printf '{"method":"Runtime.executionContextCreated","sessionId":"attached","params":{"context":{"id":7,"name":"RustyFunPlayer","uniqueId":"world","auxData":{"frameId":"frame"}}}}\000'
                            continue
                            ;;
                        *'\"action\"'*)
                            printf x >> "$1"
                            # Slower than a playing control may take.
                            sleep 1.5
                            ;;
                        *'rfpReadVideo(null)'*)
                            result='{"result":{"value":{"media":"clip","item":"1","time":1,"duration":10,"playing":true,"seeking":false,"speed":1}}}'
                            ;;
                    esac
                    printf '{"id":%s,"result":%s}\000' "$id" "$result"
                done
                "#,
                "rfp-web-fixture",
            ])
            .arg(&controls_seen)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .kill_on_drop(true)
            .spawn()?;
        let mut browser = Protocol::new(&mut child)?;
        browser.deadline = COMMAND_TIMEOUT;
        let (controls, pending) = mpsc::channel(4);
        let revision = Arc::new(AtomicU64::new(0));
        let client = Client {
            controls,
            revision: revision.clone(),
        };
        let (events, mut incoming) = mpsc::channel(64);
        let mut session = Box::pin(run(&mut browser, &events, pending, &revision));
        // Before the fix the control timeout ended the session here.
        timeout(Duration::from_secs(20), async {
            let mut playing = 0;
            let mut reset = false;
            loop {
                tokio::select! {
                    result = &mut session => return Err(format!("session ended: {result:?}")),
                    event = incoming.recv() => match event {
                        Some(MediaEvent::Playing(true)) => {
                            playing += 1;
                            if playing == 1 {
                                client.send(WebControl::Play(false)).map_err(|error| error.to_string())?;
                            } else if reset {
                                return Ok(());
                            }
                        }
                        Some(MediaEvent::Reset) => reset = true,
                        Some(_) => {}
                        None => return Err("events closed".into()),
                    },
                }
            }
        })
        .await??;
        drop(session);
        assert_eq!(fs::read_to_string(&controls_seen)?, "x");
        assert!(revision.load(Ordering::Acquire) > 1);
        drop(browser);
        // The fixture may still be answering a poll and end on a closed pipe.
        timeout(Duration::from_secs(5), child.wait()).await??;
        Ok(())
    }

    #[tokio::test]
    async fn oversized_messages_are_skipped_without_blocking_later_replies()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut child = Command::new("bash")
            .args([
                "-c",
                r#"
                big=$(head -c 1572864 /dev/zero | tr '\0' x)
                while IFS= read -r -d '' request; do
                    id=${request#*'"id":'}
                    id=${id%%,*}
                    case "$id" in
                        1)
                            printf '{"method":"Big.event","params":{"value":"%s"}}\000' "$big"
                            printf '{"id":%s,"result":{"after":"event"}}\000' "$id"
                            ;;
                        2) printf '{"id":%s,"result":{"value":"%s"}}\000' "$id" "$big" ;;
                        *) printf '{"id":%s,"result":{"after":"reply"}}\000' "$id" ;;
                    esac
                done
                "#,
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .kill_on_drop(true)
            .spawn()?;
        let mut browser = Protocol::new(&mut child)?;
        browser.deadline = Duration::from_secs(10);
        assert_eq!(
            browser.call(None, "First", json!({})).await?,
            json!({"after": "event"})
        );
        assert!(matches!(
            browser.call(None, "Second", json!({})).await,
            Err(WebError::Response)
        ));
        assert_eq!(
            browser.call(None, "Third", json!({})).await?,
            json!({"after": "reply"})
        );
        assert_eq!(leading_id(b" { \"id\" : 42 ,"), Some(42));
        assert_eq!(leading_id(b"{\"method\":\"x\",\"id\":3}"), None);
        drop(browser);
        assert!(
            timeout(Duration::from_secs(5), child.wait())
                .await??
                .success()
        );
        Ok(())
    }

    #[tokio::test]
    async fn timed_out_pipe_write_preserves_frame_boundaries()
    -> Result<(), Box<dyn std::error::Error>> {
        let fixture = tempfile::tempdir()?;
        let ready = fixture.path().join("ready");
        let bytes = fixture.path().join("bytes");
        let mut child = Command::new("/bin/sh")
            .args([
                "-c",
                "while [ ! -f \"$1\" ]; do sleep 0.02; done; exec cat > \"$2\"",
                "rfp-pipe",
            ])
            .arg(&ready)
            .arg(&bytes)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .kill_on_drop(true)
            .spawn()?;
        let mut protocol = Protocol::new(&mut child)?;
        let first = format!("{{\"id\":1,\"value\":\"{}\"}}\0", "x".repeat(256 * 1024));
        protocol.pending_write = first.as_bytes().to_vec();
        assert!(
            timeout(Duration::from_millis(35), protocol.flush_request())
                .await
                .is_err()
        );
        assert!(protocol.written > 0 && protocol.written < first.len());

        fs::write(ready, [])?;
        timeout(Duration::from_secs(5), protocol.flush_request()).await??;
        let second = b"{\"id\":2}\0";
        protocol.pending_write = second.to_vec();
        timeout(Duration::from_secs(5), protocol.flush_request()).await??;
        drop(protocol);
        assert!(
            timeout(Duration::from_secs(5), child.wait())
                .await??
                .success()
        );
        assert_eq!(fs::read(bytes)?, [first.as_bytes(), second].concat());
        Ok(())
    }

    #[tokio::test]
    async fn cancelling_a_pending_handshake_reaps_its_process()
    -> Result<(), Box<dyn std::error::Error>> {
        let directory = tempfile::tempdir()?;
        let profile = directory.path().join("profile");
        let browser = directory.path().join("browser");
        let pid_path = profile.join("started");
        fs::write(
            &browser,
            "#!/bin/sh\nprintf '%s' \"$$\" > \"${1#--user-data-dir=}/started\"\nexec sleep 60\n",
        )?;
        fs::set_permissions(&browser, fs::Permissions::from_mode(0o700))?;

        let stop = CancellationToken::new();
        let task = tokio::spawn(Session::start(
            BrowserSettings {
                executable: browser,
                profile,
                start_page: String::new(),
                private: true,
            },
            stop.clone(),
        ));
        let process = timeout(Duration::from_secs(5), async {
            loop {
                if let Ok(pid) = fs::read_to_string(&pid_path)
                    && let Ok(pid) = pid.parse::<u32>()
                {
                    break pid;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await;
        stop.cancel();
        assert!(matches!(
            timeout(Duration::from_secs(2), task).await??,
            Err(WebError::Cancelled)
        ));
        let process = process?;
        let alive = Command::new("kill")
            .args(["-0", &process.to_string()])
            .stderr(Stdio::null())
            .status()
            .await?;
        assert!(!alive.success());
        Ok(())
    }
}
