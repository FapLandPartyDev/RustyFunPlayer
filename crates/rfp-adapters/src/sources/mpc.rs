//! Media Player Classic's HTTP variables and control interface.

use std::{str, time::Duration};

use http_body_util::Empty;
use hyper::{Request, StatusCode, Uri, body::Bytes};
use hyper_util::client::legacy::connect::HttpConnector;
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, percent_decode_str, utf8_percent_encode};
use rfp_core::time::TimeSpan;
use tokio::{
    sync::mpsc,
    time::{Instant, MissedTickBehavior, interval_at},
};

use crate::{
    http::{HttpClient, HttpError},
    session_task::{Command, CommandSender, Commands, Reply, SourceTask, answer, until_closed},
    sources::media::{MediaEvent, MediaEvents, tcp_endpoint},
};

pub const DEFAULT_ENDPOINT: &str = "127.0.0.1:13579";
const DEFAULT_PORT: u16 = 13579;
const VARIABLES: &str = "/variables.html";
const POLL_INTERVAL: Duration = Duration::from_millis(200);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(3);
const AUTO_TIMEOUT: Duration = Duration::from_millis(500);
const MAX_BODY: usize = 8 * 1024 * 1024;
const QUERY_ESCAPE: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~');

#[derive(Debug, thiserror::Error)]
pub enum MpcError {
    #[error("enter an MPC host and port, such as 127.0.0.1:13579")]
    InvalidEndpoint,
    #[error("MPC request timed out")]
    Timeout,
    #[error("MPC returned HTTP {0}")]
    Http(StatusCode),
    #[error("could not query the MPC web interface: {0}")]
    Request(#[from] hyper_util::client::legacy::Error),
    #[error("invalid or oversized MPC response: {0}")]
    Body(#[source] Box<dyn std::error::Error + Send + Sync>),
    #[error("invalid MPC variables response")]
    Variables,
    #[error("MPC connection is closed")]
    Disconnected,
    #[error("MPC command failed: {0}")]
    Control(String),
    #[error("MPC worker did not complete: {0}")]
    Worker(#[from] tokio::task::JoinError),
}

impl From<HttpError> for MpcError {
    fn from(error: HttpError) -> Self {
        match error {
            HttpError::Transport(error) => Self::Request(error),
            HttpError::Status(status) => Self::Http(status),
            HttpError::Body(error) => Self::Body(error),
            HttpError::Timeout => Self::Timeout,
        }
    }
}

pub fn normalize_endpoint(endpoint: &str) -> Result<String, MpcError> {
    let endpoint = endpoint.trim();
    let authority = endpoint.strip_prefix("http://").unwrap_or(endpoint);
    let authority = authority.strip_suffix('/').unwrap_or(authority);
    tcp_endpoint(authority, DEFAULT_PORT).ok_or(MpcError::InvalidEndpoint)
}

#[derive(Debug)]
pub enum MpcControl {
    Play(bool),
    Seek(TimeSpan),
    Path(String),
}

impl MpcControl {
    fn route(&self) -> Option<String> {
        Some(match self {
            Self::Play(true) => "/command.html?wm_command=887".into(),
            Self::Play(false) => "/command.html?wm_command=888".into(),
            Self::Seek(time) => {
                let seconds = time.ticks().unsigned_abs() / 10_000_000;
                let hour = seconds / 3600 % 24;
                let minute = seconds / 60 % 60;
                let second = seconds % 60;
                format!("/command.html?wm_command=-1&position={hour:02}:{minute:02}:{second:02}")
            }
            Self::Path(path) if path.trim().is_empty() => return None,
            Self::Path(path) => format!(
                "/browser.html?path={}",
                utf8_percent_encode(path, QUERY_ESCAPE)
            ),
        })
    }
}

struct Http {
    client: HttpClient<Empty<Bytes>, HttpConnector>,
    authority: String,
    deadline: Duration,
}

impl Http {
    fn new(endpoint: &str, automatic: bool) -> Result<Self, MpcError> {
        Ok(Self {
            client: HttpClient::http(),
            authority: normalize_endpoint(endpoint)?,
            deadline: if automatic {
                AUTO_TIMEOUT
            } else {
                REQUEST_TIMEOUT
            },
        })
    }

    async fn get(&self, route: &str) -> Result<Bytes, MpcError> {
        let uri = Uri::builder()
            .scheme("http")
            .authority(self.authority.as_str())
            .path_and_query(route)
            .build()
            .map_err(|_| MpcError::InvalidEndpoint)?;
        let mut request = Request::new(Empty::new());
        *request.uri_mut() = uri;
        Ok(self.client.send(request, MAX_BODY, self.deadline).await?)
    }

    async fn status(&self) -> Result<Option<Status>, MpcError> {
        let bytes = self.get(VARIABLES).await?;
        Status::parse(str::from_utf8(&bytes).map_err(|_| MpcError::Variables)?)
    }
}

#[derive(Debug, PartialEq)]
struct Status {
    path: String,
    playing: bool,
    duration: Option<TimeSpan>,
    position: TimeSpan,
    speed: Option<f64>,
}

fn field<'a>(page: &'a str, name: &str) -> Option<&'a str> {
    let (_, rest) = page.split_once(name)?;
    let (value, _) = rest.split_once("</p>")?;
    Some(value)
}

fn milliseconds(text: &str) -> Option<TimeSpan> {
    let count = text.trim().parse::<u64>().ok()?;
    let ticks = i64::try_from(count).ok()?.checked_mul(10_000)?;
    Some(TimeSpan::from_ticks(ticks))
}

fn path(page: &str) -> Option<String> {
    if let Some(argument) =
        field(page, r#"<p id="filepatharg">"#).filter(|value| !value.trim().is_empty())
    {
        return percent_decode_str(argument)
            .decode_utf8()
            .ok()
            .map(|path| path.into_owned());
    }
    let raw = field(page, r#"<p id="filepath">"#)?.trim();
    if raw.is_empty() {
        return None;
    }
    Some(
        raw.replace("&quot;", "\"")
            .replace("&#39;", "'")
            .replace("&apos;", "'")
            .replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&amp;", "&"),
    )
}

impl Status {
    fn parse(page: &str) -> Result<Option<Self>, MpcError> {
        let state = field(page, r#"<p id="state">"#)
            .and_then(|state| state.trim().parse::<i32>().ok())
            .ok_or(MpcError::Variables)?;
        if state < 0 {
            return Ok(None);
        }
        let Some(path) = path(page) else {
            return Ok(None);
        };
        let Some(position) = field(page, r#"<p id="position">"#).and_then(milliseconds) else {
            return Ok(None);
        };
        let duration = field(page, r#"<p id="duration">"#).and_then(milliseconds);
        let speed = field(page, r#"<p id="playbackrate">"#)
            .and_then(|value| {
                let value = value.trim();
                value
                    .parse::<f64>()
                    .or_else(|_| value.replace(',', ".").parse())
                    .ok()
            })
            .filter(|value| value.is_finite() && *value > 0.0);
        Ok(Some(Self {
            path,
            playing: state == 2,
            duration,
            position,
            speed,
        }))
    }

    async fn publish(
        &self,
        previous: Option<&Self>,
        events: &mpsc::Sender<MediaEvent>,
    ) -> Result<(), MpcError> {
        let previous = if previous.is_some_and(|previous| previous.path == self.path) {
            previous
        } else {
            emit(events, MediaEvent::Path(self.path.as_str().into())).await?;
            None
        };
        if previous.is_none_or(|status| self.duration != status.duration) {
            let update = self
                .duration
                .map_or(MediaEvent::DurationCleared, MediaEvent::Duration);
            emit(events, update).await?;
        }
        if previous.is_none_or(|old| old.position != self.position) {
            emit(
                events,
                MediaEvent::Position {
                    time: self.position,
                    force_seek: false,
                },
            )
            .await?;
        }
        let speed = self.speed.or_else(|| previous.is_none().then_some(1.0));
        if let Some(speed) = speed
            && previous.and_then(|old| old.speed) != Some(speed)
        {
            emit(events, MediaEvent::Speed(speed)).await?;
        }
        if previous.is_none_or(|old| old.playing != self.playing) {
            emit(events, MediaEvent::Playing(self.playing)).await?;
        }
        Ok(())
    }
}

async fn emit(events: &mpsc::Sender<MediaEvent>, event: MediaEvent) -> Result<(), MpcError> {
    events.send(event).await.map_err(|_| MpcError::Disconnected)
}

#[derive(Clone, Debug)]
pub struct MpcClient(CommandSender<MpcControl, MpcError>);

impl MpcClient {
    pub fn queue(&self, control: MpcControl) -> Result<MpcReply, MpcError> {
        self.0
            .queue(control)
            .map(MpcReply)
            .ok_or(MpcError::Disconnected)
    }
}

#[derive(Debug)]
pub struct MpcReply(Reply<MpcError>);

impl MpcReply {
    pub async fn wait(self) -> Result<(), MpcError> {
        self.0.await.map_err(|_| MpcError::Disconnected)?
    }
}

#[derive(Debug)]
pub struct MpcSession {
    task: SourceTask<MpcError>,
    client: MpcClient,
}

impl MpcSession {
    pub async fn connect(endpoint: &str, automatic: bool) -> Result<(Self, MediaEvents), MpcError> {
        let http = Http::new(endpoint, automatic)?;
        let first = http.status().await?;
        let (events, incoming) = mpsc::channel(32);
        let (requests, commands) = CommandSender::channel();
        let task = SourceTask::spawn(|stop| async move {
            let transfer = async {
                tokio::select! {
                    biased;
                    result = poll(&http, first, &events) => result,
                    result = write(&http, commands) => result,
                }
            };
            until_closed(&stop, &events, transfer).await
        });
        Ok((
            Self {
                client: MpcClient(requests),
                task,
            },
            MediaEvents::new(incoming),
        ))
    }

    pub fn client(&self) -> MpcClient {
        self.client.clone()
    }

    pub async fn shutdown(self) -> Result<(), MpcError> {
        self.task.shutdown().await
    }
}

async fn poll(
    http: &Http,
    first: Option<Status>,
    events: &mpsc::Sender<MediaEvent>,
) -> Result<(), MpcError> {
    if let Some(first) = &first {
        first.publish(None, events).await?;
    }
    let mut previous = first;
    let mut timer = interval_at(Instant::now() + POLL_INTERVAL, POLL_INTERVAL);
    timer.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        timer.tick().await;
        let current = http.status().await?;
        if let Some(current) = &current {
            current.publish(previous.as_ref(), events).await?;
        } else if previous.is_some() {
            emit(events, MediaEvent::Reset).await?;
        }
        previous = current;
    }
}

async fn write(http: &Http, mut commands: Commands<MpcControl, MpcError>) -> Result<(), MpcError> {
    while let Some(Command { control, reply }) = commands.recv().await {
        let result = match control.route() {
            Some(route) => http.get(&route).await.map(|_| ()),
            None => Ok(()),
        };
        answer(reply, result, MpcError::Control)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_preserves_windows_unicode_and_exact_ticks() -> Result<(), MpcError> {
        let status = Status::parse(concat!(
            r#"<p id="filepatharg">C%3A%5CVideo%5Ccaf%C3%A9%20%26%20test.mp4</p>"#,
            r#"<p id="filepath">C:\Video\café &amp; test.mp4</p>"#,
            r#"<p id="state">2</p><p id="position">6249</p>"#,
            r#"<p id="duration">30123</p><p id="playbackrate">1,25</p>"#,
        ))?;
        assert_eq!(
            status,
            Some(Status {
                path: r"C:\Video\café & test.mp4".into(),
                playing: true,
                position: TimeSpan::from_ticks(62_490_000),
                duration: Some(TimeSpan::from_ticks(301_230_000)),
                speed: Some(1.25),
            }),
        );
        assert_eq!(
            Status::parse(r#"<p id="state">-1</p><p id="filepath">stale.mp4</p>"#)?,
            None,
        );
        assert!(matches!(
            Status::parse("<html></html>"),
            Err(MpcError::Variables)
        ));
        Ok(())
    }

    #[tokio::test]
    async fn changing_items_clears_a_duration_and_rate_missing_on_the_replacement()
    -> Result<(), MpcError> {
        let previous = Status {
            path: "one.mp4".into(),
            playing: true,
            duration: Some(TimeSpan::from_ticks(300_000_000)),
            position: TimeSpan::from_ticks(62_500_000),
            speed: Some(1.25),
        };
        let replacement = Status {
            path: "two.mp4".into(),
            duration: None,
            speed: None,
            ..previous
        };
        let (events, mut received) = mpsc::channel(8);
        replacement.publish(Some(&previous), &events).await?;
        let observed: Vec<_> = std::iter::from_fn(|| received.try_recv().ok()).collect();
        assert_eq!(
            observed,
            [
                MediaEvent::Path("two.mp4".into()),
                MediaEvent::DurationCleared,
                MediaEvent::Position {
                    time: previous.position,
                    force_seek: false
                },
                MediaEvent::Speed(1.0),
                MediaEvent::Playing(true),
            ]
        );
        Ok(())
    }

    #[test]
    fn controls_use_original_paths_and_integer_seconds() {
        assert_eq!(
            MpcControl::Play(true).route().as_deref(),
            Some("/command.html?wm_command=887"),
        );
        assert_eq!(
            MpcControl::Play(false).route().as_deref(),
            Some("/command.html?wm_command=888"),
        );
        assert_eq!(
            MpcControl::Seek(TimeSpan::from_ticks(81_234_567))
                .route()
                .as_deref(),
            Some("/command.html?wm_command=-1&position=00:00:08"),
        );
        assert_eq!(
            MpcControl::Path(r"C:\Video\café & +.mp4".into())
                .route()
                .as_deref(),
            Some("/browser.html?path=C%3A%5CVideo%5Ccaf%C3%A9%20%26%20%2B.mp4"),
        );

        assert_eq!(
            MpcControl::Seek(TimeSpan::from_ticks(-61_234_567))
                .route()
                .as_deref(),
            Some("/command.html?wm_command=-1&position=00:00:06"),
        );
        assert_eq!(
            MpcControl::Seek(TimeSpan::from_ticks(i64::MIN))
                .route()
                .as_deref(),
            Some("/command.html?wm_command=-1&position=02:48:05"),
        );
        assert_eq!(MpcControl::Path(String::new()).route(), None);
    }

    #[test]
    fn endpoint_authority_validates_explicit_port() -> Result<(), MpcError> {
        assert_eq!(normalize_endpoint("localhost")?, "localhost:13579");
        assert_eq!(normalize_endpoint("http://[::1]:13600/")?, "[::1]:13600");
        for input in [
            "http://",
            "https://127.0.0.1",
            "local:0",
            "local:65536",
            "x@y",
        ] {
            assert!(normalize_endpoint(input).is_err(), "{input}");
        }
        Ok(())
    }
}
