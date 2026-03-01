//! DeoVR's remote control protocol, which HereSphere also speaks.
//!
//! Both players exchange JSON states over TCP, each framed by its length as a
//! little-endian 32-bit integer. A zero length is a keep-alive from either
//! side, or a stopped player when the player sends it.

use std::{io, sync::Arc, time::Duration};

use rfp_core::time::TimeSpan;
use serde::Serialize;
use serde_json::{Map, Value};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{
        TcpStream,
        tcp::{OwnedReadHalf, OwnedWriteHalf},
    },
    sync::mpsc,
    time::timeout,
};

use crate::{
    session_task::{Command, CommandSender, Commands, Reply, SourceTask, until_closed},
    sources::media::{MediaEvent, MediaEvents, tcp_endpoint},
};

pub const DEFAULT_ENDPOINT: &str = "127.0.0.1:23554";
const DEFAULT_PORT: u16 = 23554;
const KEEP_ALIVE: Duration = Duration::from_secs(1);
const MAX_FRAME_BYTES: usize = 16 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Player {
    DeoVr,
    HereSphere,
}

impl Player {
    pub const fn name(self) -> &'static str {
        match self {
            Self::DeoVr => "DeoVR",
            Self::HereSphere => "HereSphere",
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum DeoVrError {
    #[error("Enter a valid host and port, such as {DEFAULT_ENDPOINT}")]
    InvalidEndpoint,
    #[error("Connection to the player timed out")]
    Timeout,
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error("The player sent a frame of {0} bytes")]
    Frame(i64),
    #[error("The player connection is closed")]
    Disconnected,
    #[error("Player worker did not complete: {0}")]
    Worker(#[from] tokio::task::JoinError),
}

pub fn normalize_endpoint(endpoint: &str) -> Result<String, DeoVrError> {
    tcp_endpoint(endpoint, DEFAULT_PORT).ok_or(DeoVrError::InvalidEndpoint)
}

#[derive(Debug)]
pub enum DeoVrControl {
    Play(bool),
    Seek(TimeSpan),
    Path(String),
    Speed(f64),
}

/// The state both directions share. The original sends every field, with
/// `null` for the ones a control leaves alone.
#[derive(Debug, Default, Serialize)]
struct Outgoing {
    path: Option<String>,
    #[serde(rename = "currentTime")]
    position: Option<f64>,
    #[serde(rename = "playbackSpeed")]
    speed: Option<f64>,
    #[serde(rename = "playerState")]
    state: Option<i64>,
    duration: Option<f64>,
}

impl From<DeoVrControl> for Outgoing {
    fn from(control: DeoVrControl) -> Self {
        let mut state = Self::default();
        match control {
            DeoVrControl::Play(playing) => state.state = Some(if playing { 0 } else { 1 }),
            DeoVrControl::Seek(time) => state.position = Some(time.seconds()),
            DeoVrControl::Path(path) => state.path = Some(path),
            DeoVrControl::Speed(speed) => state.speed = Some(speed),
        }
        state
    }
}

#[derive(Clone, Debug)]
pub struct DeoVrClient(CommandSender<DeoVrControl, DeoVrError>);

impl DeoVrClient {
    pub fn queue(&self, control: DeoVrControl) -> Result<DeoVrReply, DeoVrError> {
        self.0
            .queue(control)
            .map(DeoVrReply)
            .ok_or(DeoVrError::Disconnected)
    }
}

#[derive(Debug)]
pub struct DeoVrReply(Reply<DeoVrError>);

impl DeoVrReply {
    pub async fn wait(self) -> Result<(), DeoVrError> {
        self.0.await.map_err(|_| DeoVrError::Disconnected)?
    }
}

#[derive(Debug)]
pub struct DeoVrSession {
    task: SourceTask<DeoVrError>,
    client: DeoVrClient,
}

impl DeoVrSession {
    pub async fn connect(
        player: Player,
        endpoint: &str,
        automatic: bool,
    ) -> Result<(Self, MediaEvents), DeoVrError> {
        let endpoint = normalize_endpoint(endpoint)?;
        let deadline = Duration::from_millis(if automatic { 500 } else { 5000 });
        let socket = timeout(deadline, TcpStream::connect(endpoint))
            .await
            .map_err(|_| DeoVrError::Timeout)??;
        let (reader, writer) = socket.into_split();
        let (events, incoming) = mpsc::channel(32);
        let (requests, commands) = CommandSender::channel();
        let task = SourceTask::spawn(|stop| async move {
            let transfer = async {
                tokio::select! {
                    biased;
                    result = receive(player, reader, &events) => result,
                    result = write(writer, commands) => result,
                }
            };
            until_closed(&stop, &events, transfer).await
        });
        Ok((
            Self {
                task,
                client: DeoVrClient(requests),
            },
            MediaEvents::new(incoming),
        ))
    }

    pub fn client(&self) -> DeoVrClient {
        self.client.clone()
    }

    pub async fn shutdown(self) -> Result<(), DeoVrError> {
        self.task.shutdown().await
    }
}

async fn receive(
    player: Player,
    mut reader: OwnedReadHalf,
    events: &mpsc::Sender<MediaEvent>,
) -> Result<(), DeoVrError> {
    let mut state = State::default();
    loop {
        let length = match reader.read_i32_le().await {
            Ok(length) => length,
            Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => return Ok(()),
            Err(error) => return Err(error.into()),
        };
        let updates = if length <= 0 {
            state.reset()
        } else {
            let length = usize::try_from(length)
                .ok()
                .filter(|&length| length <= MAX_FRAME_BYTES)
                .ok_or(DeoVrError::Frame(length.into()))?;
            let mut data = vec![0; length];
            reader.read_exact(&mut data).await?;
            match serde_json::from_slice::<Value>(&data) {
                Ok(Value::Object(document)) => state.update(player, &document),
                _ => Vec::new(),
            }
        };
        for event in updates {
            if events.send(event).await.is_err() {
                return Ok(());
            }
        }
    }
}

async fn write(
    mut writer: OwnedWriteHalf,
    mut commands: Commands<DeoVrControl, DeoVrError>,
) -> Result<(), DeoVrError> {
    loop {
        let frame = match timeout(KEEP_ALIVE, commands.recv()).await {
            Ok(None) => return Ok(()),
            Ok(Some(Command { control, reply })) => {
                let message = match serde_json::to_vec(&Outgoing::from(control)) {
                    Ok(message) => message,
                    Err(error) => {
                        let _ = reply.send(Err(io::Error::other(error).into()));
                        continue;
                    }
                };
                let length = u32::try_from(message.len()).unwrap_or(u32::MAX);
                let mut frame = length.to_le_bytes().to_vec();
                frame.extend(message);
                Some((frame, reply))
            }
            Err(_) => None,
        };
        let Some((frame, reply)) = frame else {
            writer.write_all(&[0; 4]).await?;
            continue;
        };
        // An I/O failure ends the source quietly, as a reset does.
        if let Err(error) = writer.write_all(&frame).await {
            let _ = reply.send(Err(DeoVrError::Disconnected));
            return Err(error.into());
        }
        let _ = reply.send(Ok(()));
    }
}

/// The last values published for the loaded media, if any.
#[derive(Debug, Default)]
struct State {
    path: Option<Arc<str>>,
    playing: Option<bool>,
    duration: Option<f64>,
    position: Option<f64>,
    speed: Option<f64>,
}

impl State {
    fn reset(&mut self) -> Vec<MediaEvent> {
        let loaded = self.path.is_some();
        *self = Self::default();
        if loaded {
            vec![MediaEvent::Reset]
        } else {
            Vec::new()
        }
    }

    fn update(&mut self, player: Player, document: &Map<String, Value>) -> Vec<MediaEvent> {
        // HereSphere reports streamed media as a resource and falls back to
        // its local path. A null resource is absent, as in the original.
        let path = match player {
            Player::HereSphere => text(document.get("resource")).or_else(|| {
                document
                    .get("resource")
                    .is_none_or(Value::is_null)
                    .then(|| text(document.get("path")))
                    .flatten()
            }),
            Player::DeoVr => text(document.get("path")),
        };
        let Some(path) = path.filter(|path| !path.trim().is_empty()) else {
            return self.reset();
        };
        let mut events = Vec::new();
        if self.path.as_deref() != Some(path) {
            let path: Arc<str> = path.into();
            events.push(MediaEvent::Path(path.clone()));
            self.path = Some(path);
        }
        if let Some(state) = number(document.get("playerState"))
            && state.fract() == 0.0
        {
            let playing = state == 0.0;
            if self.playing != Some(playing) {
                events.push(MediaEvent::Playing(playing));
                self.playing = Some(playing);
            }
        }
        if let Some(duration) = number(document.get("duration")).filter(|&value| value >= 0.0)
            && self.duration != Some(duration)
            && let Ok(time) = TimeSpan::from_seconds(duration)
        {
            events.push(MediaEvent::Duration(time));
            self.duration = Some(duration);
        }
        if let Some(position) = number(document.get("currentTime")).filter(|&value| value >= 0.0)
            && self.position != Some(position)
            && let Ok(time) = TimeSpan::from_seconds(position)
        {
            events.push(MediaEvent::Position {
                time,
                force_seek: false,
            });
            self.position = Some(position);
        }
        if let Some(speed) = number(document.get("playbackSpeed")).filter(|&value| value > 0.0)
            && self.speed != Some(speed)
        {
            events.push(MediaEvent::Speed(speed));
            self.speed = Some(speed);
        }
        events
    }
}

fn text(value: Option<&Value>) -> Option<&str> {
    value?.as_str()
}

/// A number, or a string holding one, as Newtonsoft converts both.
fn number(value: Option<&Value>) -> Option<f64> {
    match value? {
        Value::Number(number) => number.as_f64(),
        Value::String(text) => text.trim().parse().ok(),
        _ => None,
    }
    .filter(|value: &f64| value.is_finite())
}

#[cfg(test)]
mod tests {
    use std::error::Error;

    use tokio::net::TcpListener;

    use super::*;

    async fn frame(peer: &mut TcpStream, json: &str) -> io::Result<()> {
        let length = u32::try_from(json.len()).map_err(io::Error::other)?;
        peer.write_all(&length.to_le_bytes()).await?;
        peer.write_all(json.as_bytes()).await
    }

    async fn next_frame(peer: &mut TcpStream) -> Result<Vec<u8>, Box<dyn Error>> {
        loop {
            let length = peer.read_u32_le().await?;
            if length == 0 {
                continue;
            }
            let mut data = vec![0; usize::try_from(length)?];
            peer.read_exact(&mut data).await?;
            return Ok(data);
        }
    }

    #[tokio::test]
    async fn deovr_states_and_controls_round_trip() -> Result<(), Box<dyn Error>> {
        assert_eq!(normalize_endpoint("127.0.0.1")?, DEFAULT_ENDPOINT);
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let (session, mut events) =
            DeoVrSession::connect(Player::DeoVr, &listener.local_addr()?.to_string(), false)
                .await?;
        let (mut peer, _) = listener.accept().await?;
        let deadline = Duration::from_secs(3);

        // A keep-alive arrives within about a second without any control.
        assert_eq!(timeout(deadline, peer.read_u32_le()).await??, 0);

        frame(
            &mut peer,
            r#"{"path":"C:\\VR\\clip.mp4","playerState":"1","duration":"30","currentTime":2.5,"playbackSpeed":1}"#,
        )
        .await?;
        frame(
            &mut peer,
            r#"{"path":"C:\\VR\\clip.mp4","playerState":0,"currentTime":3}"#,
        )
        .await?;
        peer.write_all(&[0; 4]).await?;
        for event in [
            MediaEvent::Path(r"C:\VR\clip.mp4".into()),
            MediaEvent::Playing(false),
            MediaEvent::Duration(TimeSpan::from_seconds(30.0)?),
            MediaEvent::Position {
                time: TimeSpan::from_seconds(2.5)?,
                force_seek: false,
            },
            MediaEvent::Speed(1.0),
            MediaEvent::Playing(true),
            MediaEvent::Position {
                time: TimeSpan::from_seconds(3.0)?,
                force_seek: false,
            },
            MediaEvent::Reset,
        ] {
            assert_eq!(timeout(deadline, events.recv()).await?, Some(event));
        }

        let client = session.client();
        client
            .queue(DeoVrControl::Seek(TimeSpan::from_seconds(12.5)?))?
            .wait()
            .await?;
        assert_eq!(
            timeout(deadline, next_frame(&mut peer)).await??,
            br#"{"path":null,"currentTime":12.5,"playbackSpeed":null,"playerState":null,"duration":null}"#
        );
        client.queue(DeoVrControl::Play(false))?.wait().await?;
        let paused: Value =
            serde_json::from_slice(&timeout(deadline, next_frame(&mut peer)).await??)?;
        assert_eq!(paused["playerState"], 1);

        drop(peer);
        assert_eq!(
            timeout(deadline, events.recv()).await?,
            Some(MediaEvent::Reset)
        );
        assert_eq!(timeout(deadline, events.recv()).await?, None);
        session.shutdown().await?;
        Ok(())
    }

    #[test]
    fn heresphere_prefers_its_resource_and_falls_back_on_null() {
        let mut state = State::default();
        let document = |json: &str| match serde_json::from_str(json) {
            Ok(Value::Object(document)) => document,
            _ => Map::new(),
        };
        assert_eq!(
            state.update(
                Player::HereSphere,
                &document(r#"{"resource":"http://host/scene.mp4","path":"wrong.mp4"}"#)
            ),
            [MediaEvent::Path("http://host/scene.mp4".into())]
        );
        assert_eq!(
            state.update(
                Player::HereSphere,
                &document(r#"{"resource":null,"path":"/media/local.mp4"}"#)
            ),
            [MediaEvent::Path("/media/local.mp4".into())]
        );
        assert_eq!(
            state.update(
                Player::HereSphere,
                &document(r#"{"resource":"","path":"/media/local.mp4"}"#)
            ),
            [MediaEvent::Reset]
        );
        // DeoVR has no resource field.
        assert_eq!(
            state.update(Player::DeoVr, &document(r#"{"resource":"ignored.mp4"}"#)),
            []
        );
    }
}
