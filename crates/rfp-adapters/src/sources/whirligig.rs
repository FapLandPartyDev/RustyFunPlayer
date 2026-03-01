//! Native client for the read-only Whirligig TimeCodeServer.

use std::{io, time::Duration};

use futures_util::StreamExt;
use rfp_core::time::TimeSpan;
use tokio::{net::TcpStream, sync::mpsc, time::timeout};
use tokio_util::codec::{FramedRead, LinesCodec, LinesCodecError};

use crate::{
    session_task::{SourceTask, until_closed},
    sources::media::{MediaEvent, MediaEvents, tcp_endpoint},
};

pub const DEFAULT_ENDPOINT: &str = "127.0.0.1:2000";
const DEFAULT_PORT: u16 = 2000;
const MAX_LINE_BYTES: usize = 128 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum WhirligigError {
    #[error("Enter a valid host and port for Whirligig")]
    InvalidEndpoint,
    #[error("Whirligig connection timed out")]
    Timeout,
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error("Invalid Whirligig timecode line: {0}")]
    Timestamp(#[from] LinesCodecError),
    #[error("Whirligig worker did not complete: {0}")]
    Worker(#[from] tokio::task::JoinError),
}

pub fn normalize_endpoint(endpoint: &str) -> Result<String, WhirligigError> {
    tcp_endpoint(endpoint, DEFAULT_PORT).ok_or(WhirligigError::InvalidEndpoint)
}

#[derive(Debug)]
pub struct WhirligigSession {
    task: SourceTask<WhirligigError>,
}

impl WhirligigSession {
    pub async fn connect(
        endpoint: &str,
        automatic: bool,
    ) -> Result<(Self, MediaEvents), WhirligigError> {
        let endpoint = normalize_endpoint(endpoint)?;
        let deadline = Duration::from_millis(if automatic { 500 } else { 5000 });
        let socket = timeout(deadline, TcpStream::connect(endpoint))
            .await
            .map_err(|_| WhirligigError::Timeout)??;
        let (events, incoming) = mpsc::channel(32);
        let task = SourceTask::spawn(|stop| async move {
            until_closed(&stop, &events, receive(socket, &events)).await
        });
        Ok((Self { task }, MediaEvents::new(incoming)))
    }

    pub async fn shutdown(self) -> Result<(), WhirligigError> {
        self.task.shutdown().await
    }
}

async fn receive(
    socket: TcpStream,
    events: &mpsc::Sender<MediaEvent>,
) -> Result<(), WhirligigError> {
    let mut lines =
        FramedRead::new(socket, LinesCodec::new_with_max_length(MAX_LINE_BYTES)).enumerate();
    while let Some((index, line)) = lines.next().await {
        // A reset is a disconnect, not a malformed timecode line.
        let line = line.map_err(|error| match error {
            LinesCodecError::Io(error) => WhirligigError::Io(error),
            error => WhirligigError::Timestamp(error),
        })?;
        let record = if index == 0 {
            line.strip_prefix('\u{feff}').unwrap_or(&line)
        } else {
            &line
        };
        for event in decode(record).into_iter().flatten() {
            if events.send(event).await.is_err() {
                return Ok(());
            }
        }
    }
    Ok(())
}

fn decode(line: &str) -> [Option<MediaEvent>; 2] {
    let (_, argument) = line.split_once(' ').unwrap_or((line, ""));
    if line.starts_with('C') {
        let path = argument.trim_matches('"');
        let event = if path.trim().is_empty() {
            MediaEvent::Reset
        } else {
            MediaEvent::Path(path.into())
        };
        return [Some(event), None];
    }
    if line.starts_with('S') {
        return [Some(MediaEvent::Playing(false)), None];
    }
    if line.starts_with('P') {
        return [
            Some(MediaEvent::Playing(true)),
            seconds(argument).map(|time| MediaEvent::Position {
                time,
                force_seek: false,
            }),
        ];
    }
    if line.starts_with("duration")
        && let Some((_, value)) = line.split_once('=')
    {
        return [seconds(value).map(MediaEvent::Duration), None];
    }
    [None, None]
}

fn seconds(value: &str) -> Option<TimeSpan> {
    let value = value.trim();
    let seconds: f64 = if value.contains(',') {
        value.replace(',', ".").parse()
    } else {
        value.parse()
    }
    .ok()?;
    if seconds < 0.0 {
        return None;
    }
    TimeSpan::from_seconds(seconds).ok()
}

#[cfg(test)]
mod tests {
    use std::error::Error;

    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
    };

    use super::*;

    #[tokio::test]
    async fn ordered_timecode_stream_remains_read_only() -> Result<(), Box<dyn Error>> {
        assert_eq!(normalize_endpoint("127.0.0.1")?, DEFAULT_ENDPOINT);
        assert_eq!(normalize_endpoint("[::1]:2200")?, "[::1]:2200");
        assert!(normalize_endpoint("local:0").is_err());
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let (source, mut events) =
            WhirligigSession::connect(&listener.local_addr()?.to_string(), false).await?;
        let (mut peer, _) = listener.accept().await?;
        let path = r"D:\Folder\Clip café.mp4";
        let header = format!("\u{feff}C \"{path}\"\r\ndometype = 8\r\nS\r\nduration = 40,25\r\nP ");
        peer.write_all(header.as_bytes()).await?;
        peer.write_all(b"4,125\r\nP malformed\r\nS\r\nC\r\n")
            .await?;
        let expected = [
            MediaEvent::Path(path.into()),
            MediaEvent::Playing(false),
            MediaEvent::Duration(TimeSpan::from_seconds(40.25)?),
            MediaEvent::Playing(true),
            MediaEvent::Position {
                time: TimeSpan::from_seconds(4.125)?,
                force_seek: false,
            },
            MediaEvent::Playing(true),
            MediaEvent::Playing(false),
            MediaEvent::Reset,
        ];
        let deadline = Duration::from_secs(3);
        for event in expected {
            assert_eq!(timeout(deadline, events.recv()).await?, Some(event));
        }
        assert!(
            timeout(Duration::from_millis(1100), peer.read(&mut [0]))
                .await
                .is_err()
        );
        peer.shutdown().await?;
        assert_eq!(
            timeout(deadline, events.recv()).await?,
            Some(MediaEvent::Reset)
        );
        assert_eq!(events.recv().await, None);
        source.shutdown().await?;
        Ok(())
    }
}
