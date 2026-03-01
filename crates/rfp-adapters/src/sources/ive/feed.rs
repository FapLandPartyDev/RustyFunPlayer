//! The OFS WebSocket API that RustyFunPlayer's OFS source connects to: the
//! loaded video, its scripts by name and the browser's playback. A client
//! that connects receives the current state first.

use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex, MutexGuard},
    time::Instant,
};

use futures_util::{SinkExt, StreamExt};
use serde_json::{Map, Value, json};
use tokio::{
    net::{TcpListener, TcpStream},
    sync::broadcast,
};
use tokio_tungstenite::tungstenite::Message;
use tokio_util::sync::CancellationToken;

use crate::inputs::web_pages::{self, PageGate};

const BACKLOG: usize = 256;

#[derive(Debug)]
struct State {
    media: Option<String>,
    /// Where the Companion loaded the script from, such as its URL.
    source: Option<String>,
    scripts: BTreeMap<String, Map<String, Value>>,
    playing: bool,
    /// Seconds at `at`.
    time: f64,
    at: Instant,
    speed: f64,
}

impl State {
    fn time(&self) -> f64 {
        if self.playing {
            self.time + self.at.elapsed().as_secs_f64() * self.speed
        } else {
            self.time
        }
    }
}

#[derive(Debug)]
pub(super) struct Feed {
    state: Mutex<State>,
    events: broadcast::Sender<Arc<str>>,
}

fn event(name: &str, data: Value) -> Arc<str> {
    json!({ "type": "event", "name": name, "data": data })
        .to_string()
        .into()
}

impl Default for Feed {
    fn default() -> Self {
        Self {
            state: Mutex::new(State {
                media: None,
                source: None,
                scripts: BTreeMap::new(),
                playing: false,
                time: 0.0,
                at: Instant::now(),
                speed: 1.0,
            }),
            events: broadcast::channel(BACKLOG).0,
        }
    }
}

impl Feed {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Events are sent while the state is locked, so a client that takes a
    /// snapshot sees every later change exactly once.
    fn send(&self, event: Arc<str>) {
        let _ = self.events.send(event);
    }

    /// The loaded video's path, if any.
    pub fn media(&self) -> Option<String> {
        self.lock().media.clone()
    }

    /// Loads `path` with `scripts` from `source`, replacing every script of
    /// the last video.
    pub fn load(&self, path: &str, source: &str, scripts: Vec<(String, Map<String, Value>)>) {
        let mut state = self.lock();
        let changed = state.media.as_deref() != Some(path);
        if changed {
            state.media = Some(path.to_owned());
            state.playing = false;
            state.time = 0.0;
            state.at = Instant::now();
            self.send(event("media_change", json!({ "path": path })));
        }
        if changed || state.source.as_deref() != Some(source) {
            state.source = Some(source.to_owned());
            self.send(event("script_source", json!({ "url": source })));
        }
        let names: Vec<&String> = scripts.iter().map(|(name, _)| name).collect();
        let removed: Vec<String> = state
            .scripts
            .keys()
            .filter(|name| !names.contains(name))
            .cloned()
            .collect();
        for name in removed {
            state.scripts.remove(&name);
            self.send(event("funscript_remove", json!({ "name": name })));
        }
        Self::write(&mut state, &self.events, scripts);
    }

    fn write(
        state: &mut State,
        events: &broadcast::Sender<Arc<str>>,
        scripts: Vec<(String, Map<String, Value>)>,
    ) {
        for (name, script) in scripts {
            if state.scripts.get(&name) == Some(&script) {
                continue;
            }
            let _ = events.send(event(
                "funscript_change",
                json!({ "name": name, "funscript": script }),
            ));
            state.scripts.insert(name, script);
        }
    }

    /// Nothing is loaded.
    pub fn reset(&self) {
        let mut state = self.lock();
        if state.media.is_none() && state.scripts.is_empty() {
            return;
        }
        state.media = None;
        state.source = None;
        state.scripts.clear();
        state.playing = false;
        self.send(event("project_change", json!({})));
    }

    pub fn playing(&self, playing: bool, time: Option<f64>) {
        let mut state = self.lock();
        if let Some(time) = time {
            state.time = time;
            state.at = Instant::now();
            self.send(event("time_change", json!({ "time": time })));
        } else {
            state.time = state.time();
            state.at = Instant::now();
        }
        if state.playing != playing {
            state.playing = playing;
            self.send(event("play_change", json!({ "playing": playing })));
        }
    }

    pub fn time(&self, time: f64) {
        let mut state = self.lock();
        state.time = time;
        state.at = Instant::now();
        self.send(event("time_change", json!({ "time": time })));
    }

    pub fn speed(&self, speed: f64) {
        if speed <= 0.0 || !speed.is_finite() {
            return;
        }
        let mut state = self.lock();
        state.time = state.time();
        state.at = Instant::now();
        if state.speed != speed {
            state.speed = speed;
            self.send(event("playbackspeed_change", json!({ "speed": speed })));
        }
    }

    /// The state as the events that rebuild it, and the changes after it.
    fn subscribe(&self) -> (Vec<Arc<str>>, broadcast::Receiver<Arc<str>>) {
        let state = self.lock();
        let receiver = self.events.subscribe();
        let mut snapshot = Vec::new();
        if let Some(media) = &state.media {
            snapshot.push(event("media_change", json!({ "path": media })));
            if let Some(source) = &state.source {
                snapshot.push(event("script_source", json!({ "url": source })));
            }
            for (name, script) in &state.scripts {
                snapshot.push(event(
                    "funscript_change",
                    json!({ "name": name, "funscript": script }),
                ));
            }
            snapshot.push(event(
                "playbackspeed_change",
                json!({ "speed": state.speed }),
            ));
            snapshot.push(event("time_change", json!({ "time": state.time() })));
            snapshot.push(event("play_change", json!({ "playing": state.playing })));
        }
        (snapshot, receiver)
    }

    /// Serves clients on `listener` until `stop`. `pages` decides about web
    /// pages, which could read the video playing.
    pub async fn serve(
        self: Arc<Self>,
        listener: TcpListener,
        pages: Arc<dyn PageGate>,
        stop: CancellationToken,
    ) {
        loop {
            let stream = tokio::select! {
                () = stop.cancelled() => return,
                accepted = listener.accept() => match accepted {
                    Ok((stream, _)) => stream,
                    Err(error) => {
                        log::warn!("IVE feed cannot accept a client: {error}");
                        continue;
                    }
                },
            };
            let feed = self.clone();
            let stop = stop.clone();
            let pages = pages.clone();
            tokio::spawn(async move {
                tokio::select! {
                    () = stop.cancelled() => {}
                    () = feed.client(stream, pages.as_ref()) => {}
                }
            });
        }
    }

    async fn client(&self, stream: TcpStream, pages: &dyn PageGate) {
        let Some(socket) = web_pages::accept(stream, pages).await else {
            return;
        };
        let (mut writer, mut reader) = socket.split();
        let (snapshot, mut events) = self.subscribe();
        for event in snapshot {
            if writer
                .send(Message::Text(event.as_ref().into()))
                .await
                .is_err()
            {
                return;
            }
        }
        loop {
            tokio::select! {
                // Commands such as play or seek cannot reach the browser.
                message = reader.next() => match message {
                    Some(Ok(Message::Close(_)) | Err(_)) | None => return,
                    Some(Ok(_)) => {}
                },
                event = events.recv() => match event {
                    Ok(event) => {
                        if writer.send(Message::Text(event.as_ref().into())).await.is_err() {
                            return;
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => {
                        let (snapshot, newer) = self.subscribe();
                        events = newer;
                        for event in snapshot {
                            if writer.send(Message::Text(event.as_ref().into())).await.is_err() {
                                return;
                            }
                        }
                    }
                    Err(broadcast::error::RecvError::Closed) => return,
                },
            }
        }
    }
}
