//! A local Handy API peer and playback owner for motion loop tests.

use std::{
    convert::Infallible,
    io,
    sync::{Arc, Mutex},
};

use rfp_core::{
    axis::AxisId,
    keyframes::{Keyframe, Keyframes},
    playback::{CadenceEvent, Engine, ScriptChange, providers::ProviderBank},
    script::Resource,
};
use serde_json::Value;
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::TcpListener,
    task::JoinHandle,
};

use super::Api;
use crate::playback::{PlaybackDispatch, PlaybackOwner};

pub(super) type Requests = Arc<Mutex<Vec<(String, Value)>>>;

/// Answer every request with `respond` and record its method, path and body.
pub(super) async fn serve(
    mut respond: impl FnMut(&str, &Value) -> Value + Send + 'static,
) -> io::Result<(Api, Requests, JoinHandle<io::Result<()>>)> {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await?;
    let address = listener.local_addr()?;
    let mut api = Api::with_root(&format!("http://{address}"), "app-id", "connection-key")
        .map_err(io::Error::other)?;
    api.set_hosting(&format!("http://{address}/upload"));
    let requests = Requests::default();
    let recorded = requests.clone();
    let task = tokio::spawn(async move {
        loop {
            let (stream, _) = listener.accept().await?;
            let mut stream = BufReader::new(stream);
            let mut headers = String::new();
            loop {
                if stream.read_line(&mut headers).await? == 0 {
                    return Err(io::ErrorKind::UnexpectedEof.into());
                }
                if headers.ends_with("\r\n\r\n") {
                    break;
                }
            }
            let request = headers
                .lines()
                .next()
                .and_then(|line| line.strip_suffix(" HTTP/1.1"))
                .ok_or(io::ErrorKind::InvalidData)?;
            let request = request
                .split_once('?')
                .map_or(request, |(path, _)| path)
                .to_owned();
            let length = headers
                .lines()
                .find_map(|line| line.strip_prefix("content-length: "))
                .and_then(|value| value.parse::<usize>().ok())
                .unwrap_or(0);
            let mut body = vec![0; length];
            stream.read_exact(&mut body).await?;
            let body = if body.is_empty() {
                Value::Null
            } else {
                serde_json::from_slice(&body)
                    .unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&body).into()))
            };
            let response = respond(&request, &body).to_string();
            recorded
                .lock()
                .map_err(|_| io::Error::other("poisoned request log"))?
                .push((request, body));
            stream
                .get_mut()
                .write_all(
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{response}",
                        response.len(),
                    )
                    .as_bytes(),
                )
                .await?;
        }
    });
    Ok((api, requests, task))
}

pub(super) fn recorded(requests: &Requests) -> Vec<(String, Value)> {
    requests
        .lock()
        .map(|requests| requests.clone())
        .unwrap_or_default()
}

struct Dispatch;

impl PlaybackDispatch for Dispatch {
    type Error = io::Error;

    fn script_changed(&self, _: &mut Engine, _: ScriptChange) -> io::Result<()> {
        Ok(())
    }
    fn reload_scripts(&self, _: &mut Engine) -> io::Result<()> {
        Ok(())
    }
    fn duration_changed(&self, _: &mut Engine) -> io::Result<()> {
        Ok(())
    }
    fn play_pause(&self, _: &mut Engine, _: bool, _: Option<u64>) -> io::Result<()> {
        Ok(())
    }
    fn change_speed(&self, _: &mut Engine, _: f64, _: Option<u64>) -> io::Result<()> {
        Ok(())
    }
    fn effect(&self, _: &mut Engine, _: CadenceEvent, _: Option<u64>) -> io::Result<()> {
        Ok(())
    }
}

/// A playback owner whose stroke axis rests at its midpoint.
pub(super) fn playback() -> Result<PlaybackOwner<io::Error>, Box<dyn std::error::Error>> {
    let axis = AxisId::STROKE;
    let mut engine = Engine::new([(axis, 0.5)])?;
    engine.set_axis_value(axis, 0.5)?;
    Ok(PlaybackOwner::start(
        engine,
        ProviderBank::new([(axis, 42)])?,
        Dispatch,
    )?)
}

/// A playback owner playing a stroke script that rises from 0 at 1 s to 1 at
/// 2 s and falls back by 3 s, starting at media position `position`.
pub(super) fn scripted(
    position: f64,
) -> Result<PlaybackOwner<io::Error>, Box<dyn std::error::Error>> {
    let axis = AxisId::STROKE;
    let mut engine = Engine::new([(axis, 0.5)])?;
    engine.set_axis_value(axis, 0.5)?;
    engine.set_script(
        axis,
        Some(Arc::new(Resource {
            keyframes: Some(Arc::new(Keyframes::from_frames([
                Keyframe::new(1.0, 0.0),
                Keyframe::new(2.0, 1.0),
                Keyframe::new(3.0, 0.0),
            ]))),
            ..Resource::default()
        })),
        &mut |_, _| Ok::<_, Infallible>(()),
    )?;
    engine.media_position_changed(position, false)?;
    engine.media_playing_changed(true)?;
    Ok(PlaybackOwner::start(
        engine,
        ProviderBank::new([(axis, 42)])?,
        Dispatch,
    )?)
}
