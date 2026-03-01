//! Internal source. A playlist clock emits the same media events as a socket
//! adapter, and the playback owner supplies duration after repository matching.

use std::{
    io,
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

use rfp_core::time::TimeSpan;
use serde::{Deserialize, Serialize};
use tokio::{
    sync::{mpsc, oneshot, watch},
    time::MissedTickBehavior,
};

use crate::{
    session_task::{SourceTask, until_cancelled},
    sources::media::{MediaEvent, MediaEvents},
};

pub mod playlist;

use playlist::{Direction, Playlist, PlaylistInput};

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct InternalSettings {
    pub playlist: Option<PlaylistInput>,
    pub shuffle: bool,
    pub looping: bool,
    #[serde(skip)]
    pub load_additional_scripts: bool,
}

#[derive(Clone, Debug)]
pub struct PlaylistState {
    pub playlist: Option<Arc<Playlist>>,
    pub current: Option<usize>,
    pub revision: u64,
    pub shuffle: bool,
    pub looping: bool,
    pub load_additional_scripts: bool,
}

impl PlaylistState {
    pub fn settings(&self) -> InternalSettings {
        InternalSettings {
            playlist: self.playlist.as_deref().map(Playlist::input),
            shuffle: self.shuffle,
            looping: self.looping,
            load_additional_scripts: self.load_additional_scripts,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub enum PlaylistMode {
    Shuffle,
    Looping,
    LoadAdditionalScripts,
}

impl PlaylistMode {
    fn change(
        self,
        shuffle: &mut bool,
        looping: &mut bool,
        additional: &mut bool,
        enabled: Option<bool>,
    ) {
        let (active, competing) = match self {
            Self::Shuffle => (shuffle, looping),
            Self::Looping => (looping, shuffle),
            Self::LoadAdditionalScripts => {
                *additional = enabled.unwrap_or(!*additional);
                return;
            }
        };
        *active = enabled.unwrap_or(!*active);
        if *active {
            *competing = false;
        }
    }
}

impl InternalSettings {
    pub fn change_mode(&mut self, mode: PlaylistMode, enabled: Option<bool>) {
        mode.change(
            &mut self.shuffle,
            &mut self.looping,
            &mut self.load_additional_scripts,
            enabled,
        );
    }
}

#[derive(Debug)]
pub enum InternalControl {
    Play(bool),
    Seek(TimeSpan),
    Speed(f64),
    ChangePath(Option<PathBuf>),
    Load(PlaylistInput),
    Select(usize),
    SelectName(String),
    Step(Direction),
    Remove(usize),
    Refresh,
    Cleanup,
    Clear,
    ChangeMode(PlaylistMode, Option<bool>),
    Barrier,
    /// A result for an item that has since been replaced is ignored.
    ActiveScriptDuration {
        revision: u64,
        selection: u64,
        duration: Option<TimeSpan>,
    },
    CompleteItem {
        revision: u64,
        attempt: u64,
        repeat: Option<TimeSpan>,
    },
}

struct Request {
    control: InternalControl,
    revision: Option<u64>,
    reply: oneshot::Sender<io::Result<()>>,
}

#[derive(Clone, Debug)]
pub struct InternalClient {
    requests: mpsc::Sender<Request>,
    state: watch::Receiver<PlaylistState>,
}

impl InternalClient {
    pub fn subscribe(&self) -> watch::Receiver<PlaylistState> {
        self.state.clone()
    }

    pub fn queue(&self, control: InternalControl) -> io::Result<oneshot::Receiver<io::Result<()>>> {
        self.queue_for_item(control, None)
    }

    pub fn queue_for_item(
        &self,
        control: InternalControl,
        revision: Option<u64>,
    ) -> io::Result<oneshot::Receiver<io::Result<()>>> {
        let (reply, completed) = oneshot::channel();
        self.requests
            .try_send(Request {
                control,
                revision,
                reply,
            })
            .map_err(|error| match error {
                mpsc::error::TrySendError::Closed(_) => stopped(),
                mpsc::error::TrySendError::Full(_) => {
                    io::Error::new(io::ErrorKind::WouldBlock, "Internal playback queue is full")
                }
            })?;
        Ok(completed)
    }

    pub async fn send(&self, control: InternalControl) -> io::Result<()> {
        let (reply, completed) = oneshot::channel();
        self.requests
            .send(Request {
                control,
                revision: None,
                reply,
            })
            .await
            .map_err(|_| stopped())?;
        completed.await.map_err(|_| stopped())?
    }
}

fn stopped() -> io::Error {
    io::Error::new(io::ErrorKind::BrokenPipe, "Internal media source stopped")
}

#[derive(Debug)]
pub struct InternalSession {
    task: SourceTask<io::Error>,
    client: InternalClient,
}

impl InternalSession {
    pub async fn connect(settings: InternalSettings) -> io::Result<(Self, MediaEvents)> {
        let playlist = Self::prepare(settings.playlist.clone()).await?;
        Ok(Self::start(
            playlist,
            &settings,
            &tokio::runtime::Handle::current(),
        ))
    }

    pub async fn prepare(input: Option<PlaylistInput>) -> io::Result<Option<Playlist>> {
        match input {
            Some(input) => load(input).await.map(Some),
            None => Ok(None),
        }
    }

    pub fn start(
        playlist: Option<Playlist>,
        settings: &InternalSettings,
        runtime: &tokio::runtime::Handle,
    ) -> (Self, MediaEvents) {
        let playlist = PlaylistState {
            playlist: playlist.map(Arc::new),
            current: None,
            revision: 0,
            shuffle: settings.shuffle && !settings.looping,
            looping: settings.looping,
            load_additional_scripts: settings.load_additional_scripts,
        };
        let (state, changes) = watch::channel(playlist.clone());
        let (requests, incoming) = mpsc::channel(32);
        let (outgoing, events) = mpsc::channel(32);
        let clock = Clock::new(playlist, outgoing, state);
        let task = SourceTask::spawn_on(runtime, |stop| async move {
            until_cancelled(&stop, clock.run(incoming)).await
        });
        (
            Self {
                client: InternalClient {
                    requests,
                    state: changes,
                },
                task,
            },
            MediaEvents::new(events),
        )
    }

    pub fn client(&self) -> InternalClient {
        self.client.clone()
    }

    pub async fn shutdown(self) -> io::Result<InternalSettings> {
        let barrier = tokio::time::timeout(
            Duration::from_secs(3),
            self.client.send(InternalControl::Barrier),
        )
        .await;
        self.task.join().await.map_err(io::Error::other)??;
        barrier.map_err(|_| {
            io::Error::new(
                io::ErrorKind::TimedOut,
                "Internal playlist did not finish saving",
            )
        })??;
        Ok(self.client.state.borrow().settings())
    }
}

async fn load(input: PlaylistInput) -> io::Result<Playlist> {
    tokio::task::spawn_blocking(move || Playlist::load(input))
        .await
        .map_err(io::Error::other)?
}

struct Clock {
    playlist: PlaylistState,
    outgoing: mpsc::Sender<MediaEvent>,
    state: watch::Sender<PlaylistState>,
    position: f64,
    duration: Option<f64>,
    selection: Option<u64>,
    finishing: Option<u64>,
    end_attempt: u64,
    speed: f64,
    playing: bool,
    observed: Instant,
}

impl Clock {
    fn new(
        playlist: PlaylistState,
        outgoing: mpsc::Sender<MediaEvent>,
        state: watch::Sender<PlaylistState>,
    ) -> Self {
        Self {
            playlist,
            outgoing,
            state,
            position: 0.0,
            duration: None,
            selection: None,
            finishing: None,
            end_attempt: 0,
            speed: 1.0,
            playing: false,
            observed: Instant::now(),
        }
    }

    async fn run(mut self, mut incoming: mpsc::Receiver<Request>) -> io::Result<()> {
        self.step(Direction::Next).await?;
        self.publish();
        let mut clock = tokio::time::interval(Duration::from_millis(100));
        clock.set_missed_tick_behavior(MissedTickBehavior::Skip);
        let mut ticking = true;
        loop {
            // A tick only advances a playing timed item or retries the first
            // shuffled selection. Otherwise wait for requests alone. Every
            // transition that resumes the clock also restarts `observed`, and
            // a resumed interval starts a full period later, as one tick of
            // the free-running original could.
            let needed = self.clock_needed();
            if needed && !ticking {
                clock.reset();
            }
            ticking = needed;
            tokio::select! {
                request = incoming.recv() => {
                    let Some(Request { control, revision, reply }) = request else { return Ok(()); };
                    let applied = if revision.is_none_or(|revision| revision == self.playlist.revision) {
                        self.control(control).await
                    } else {
                        Ok(())
                    };
                    self.publish();
                    let _ = reply.send(applied);
                }
                _ = clock.tick(), if ticking => {
                    self.tick().await?;
                }
            }
        }
    }

    fn publish(&self) {
        self.state.send_replace(self.playlist.clone());
    }

    async fn emit(&self, event: MediaEvent) {
        // The window can drop its event receiver before saving. The session
        // still owns queued playlist edits until its shutdown barrier.
        let _ = self.outgoing.send(event).await;
    }

    async fn set_position(&mut self, seconds: f64, force_seek: bool) -> io::Result<()> {
        let position = TimeSpan::from_seconds(seconds).map_err(io::Error::other)?;
        self.position = seconds;
        self.emit(MediaEvent::Position {
            time: position,
            force_seek,
        })
        .await;
        Ok(())
    }

    async fn set_playing(&mut self, playing: bool) {
        self.playing = playing && self.playlist.current.is_some();
        self.observed = Instant::now();
        self.emit(MediaEvent::Playing(
            self.playing && self.duration.is_some() && self.finishing.is_none(),
        ))
        .await
    }

    async fn select(&mut self, index: Option<usize>) -> io::Result<()> {
        self.select_from(self.current_path().cloned(), index).await
    }

    async fn select_from(&mut self, old: Option<PathBuf>, index: Option<usize>) -> io::Result<()> {
        self.playlist.current = index;
        let new = self.current_path().cloned();
        self.observed = Instant::now();
        self.finishing = None;
        if old == new && new.is_some() {
            self.publish();
            self.set_position(0.0, true).await?;
            self.emit(MediaEvent::Playing(self.playing && self.duration.is_some()))
                .await;
            return Ok(());
        }
        if old == new {
            return Ok(());
        }
        self.load_current_item(new, old.is_some()).await;
        Ok(())
    }

    async fn load_current_item(&mut self, path: Option<PathBuf>, replace: bool) {
        self.duration = None;
        self.selection = None;
        self.position = 0.0;
        self.observed = Instant::now();
        self.finishing = None;
        self.playlist.revision += 1;
        self.publish();
        match path {
            Some(path) => {
                if replace {
                    self.emit(MediaEvent::Reset).await;
                } else {
                    self.emit(MediaEvent::Playing(false)).await;
                }
                self.emit(MediaEvent::InternalItemChanged {
                    path,
                    revision: self.playlist.revision,
                    load_additional_scripts: self.playlist.load_additional_scripts,
                })
                .await
            }
            None => {
                self.playing = false;
                self.emit(MediaEvent::Reset).await;
            }
        }
    }

    fn current_path(&self) -> Option<&PathBuf> {
        Some(
            &self
                .playlist
                .playlist
                .as_ref()?
                .items()
                .get(self.playlist.current?)?
                .path,
        )
    }

    async fn step(&mut self, direction: Direction) -> io::Result<()> {
        self.refresh().await?;
        let Some(playlist) = self.playlist.playlist.as_ref() else {
            return Ok(());
        };
        let shuffle = self
            .playlist
            .shuffle
            .then(getrandom::u64)
            .transpose()
            .map_err(|error| io::Error::other(error.to_string()))?;
        let next = playlist.advance(
            self.playlist.current,
            direction,
            self.playlist.looping,
            shuffle,
        );
        if let Some(index) = next {
            let playable = playlist.items()[index].exists;
            return self.select(playable.then_some(index)).await;
        }
        if shuffle.is_some() {
            return Ok(());
        }
        self.set_playing(false).await;
        if let Some(duration) = self.duration {
            let position = match direction {
                Direction::Previous => 0.0,
                Direction::Next => duration,
            };
            self.set_position(position, true).await?;
        }
        Ok(())
    }

    async fn replace(&mut self, playlist: Playlist) -> io::Result<()> {
        self.select(None).await?;
        self.playlist.playlist = Some(Arc::new(playlist));
        self.step(Direction::Next).await
    }

    fn clock_needed(&self) -> bool {
        (self.playlist.current.is_none()
            && self.playlist.shuffle
            && self.playlist.playlist.is_some())
            || (self.playing && self.duration.is_some() && self.finishing.is_none())
    }

    async fn tick(&mut self) -> io::Result<()> {
        if self.playlist.current.is_none()
            && self.playlist.shuffle
            && self.playlist.playlist.is_some()
        {
            self.step(Direction::Next).await?;
        }
        let now = Instant::now();
        let elapsed = now.duration_since(self.observed).as_secs_f64();
        self.observed = now;
        if let Some(duration) = self
            .duration
            .filter(|_| self.playing && self.finishing.is_none())
        {
            let next = self.position + elapsed * self.speed;
            if next >= duration {
                self.set_position(duration, false).await?;
                self.end_attempt = self.end_attempt.wrapping_add(1);
                self.finishing = Some(self.end_attempt);
                self.emit(MediaEvent::Playing(false)).await;
                self.emit(MediaEvent::PlaylistEnd {
                    revision: self.playlist.revision,
                    attempt: self.end_attempt,
                })
                .await;
            } else {
                self.set_position(next, false).await?;
            }
        }
        Ok(())
    }

    async fn control(&mut self, control: InternalControl) -> io::Result<()> {
        match control {
            InternalControl::Barrier => {}
            InternalControl::Play(playing) => {
                self.tick().await?;
                self.set_playing(playing).await;
            }
            InternalControl::Seek(position) => {
                if let Some(duration) = self.duration {
                    self.observed = Instant::now();
                    let finishing = self.finishing.take().is_some();
                    self.set_position(position.seconds().clamp(0.0, duration), true)
                        .await?;
                    if finishing {
                        self.emit(MediaEvent::Playing(self.playing)).await;
                    }
                }
            }
            InternalControl::Speed(speed) if speed.is_finite() && speed > 0.0 => {
                self.tick().await?;
                self.speed = speed;
                self.emit(MediaEvent::Speed(speed)).await;
            }
            InternalControl::Speed(_) => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "Invalid internal playback speed",
                ));
            }
            InternalControl::ChangePath(path) => {
                if let Some(path) = path {
                    let index = self
                        .playlist
                        .playlist
                        .as_ref()
                        .and_then(|playlist| playlist.find(&path.to_string_lossy()));
                    let selected = match index {
                        Some(index) => self.control_select(index).await?,
                        None => false,
                    };
                    if !selected {
                        self.replace(load(PlaylistInput::dropped(vec![path])).await?)
                            .await?;
                    }
                } else {
                    self.select(None).await?;
                    self.playlist.playlist = None;
                }
            }
            InternalControl::Load(input) => self.replace(load(input).await?).await?,
            InternalControl::Select(index) => {
                self.control_select(index).await?;
            }
            InternalControl::SelectName(name) => {
                let index = self
                    .playlist
                    .playlist
                    .as_ref()
                    .and_then(|list| list.find(&name));
                if let Some(index) = index {
                    self.control_select(index).await?;
                }
            }
            InternalControl::Step(direction) => self.step(direction).await?,
            InternalControl::Remove(index) => self.remove(index).await?,
            InternalControl::Refresh => self.refresh().await?,
            InternalControl::Cleanup => {
                self.refresh().await?;
                let old = self.current_path().cloned();
                if let Some(playlist) = self.playlist.playlist.as_mut() {
                    let next = Arc::make_mut(playlist).cleanup(self.playlist.current);
                    if old.is_some() && next.is_none() {
                        let next = playlist.advance(None, Direction::Next, false, None);
                        self.select_from(old, next).await?;
                    } else {
                        self.playlist.current = next;
                    }
                }
            }
            InternalControl::Clear => {
                self.select(None).await?;
                self.playlist.playlist = None;
            }
            InternalControl::ChangeMode(mode, enabled) => {
                let previous = self.playlist.load_additional_scripts;
                mode.change(
                    &mut self.playlist.shuffle,
                    &mut self.playlist.looping,
                    &mut self.playlist.load_additional_scripts,
                    enabled,
                );
                if self.playlist.load_additional_scripts != previous
                    && let Some(path) = self.current_path().cloned()
                {
                    self.load_current_item(Some(path), true).await;
                }
            }
            InternalControl::ActiveScriptDuration {
                revision,
                selection,
                duration,
            } if revision == self.playlist.revision
                && self.selection.is_none_or(|previous| selection > previous) =>
            {
                self.selection = Some(selection);
                self.finishing = None;
                self.duration = duration
                    .map(TimeSpan::seconds)
                    .filter(|&duration| duration > 0.0);
                if let Some(duration) = duration.filter(|duration| duration.seconds() > 0.0) {
                    self.observed = Instant::now();
                    self.emit(MediaEvent::Duration(duration)).await;
                    self.emit(MediaEvent::Speed(self.speed)).await;
                    self.set_position(self.position.clamp(0.0, duration.seconds()), true)
                        .await?;
                    self.emit(MediaEvent::Playing(self.playing)).await;
                } else {
                    self.emit(MediaEvent::Playing(false)).await;
                    self.emit(MediaEvent::DurationCleared).await;
                }
            }
            InternalControl::ActiveScriptDuration { .. } => {}
            InternalControl::CompleteItem {
                revision,
                attempt,
                repeat,
            } if revision == self.playlist.revision && self.finishing == Some(attempt) => {
                self.finishing = None;
                if let Some(time) = repeat {
                    self.observed = Instant::now();
                    self.set_position(time.seconds(), true).await?;
                    self.emit(MediaEvent::Playing(self.playing)).await;
                } else {
                    self.step(Direction::Next).await?;
                }
            }
            InternalControl::CompleteItem { .. } => {}
        }
        Ok(())
    }

    async fn refresh(&mut self) -> io::Result<()> {
        if let Some(playlist) = self.playlist.playlist.as_mut() {
            let mut copy = Arc::clone(playlist);
            *playlist = tokio::task::spawn_blocking(move || {
                Arc::make_mut(&mut copy).refresh();
                copy
            })
            .await
            .map_err(io::Error::other)?;
        }
        Ok(())
    }

    async fn remove(&mut self, index: usize) -> io::Result<()> {
        let current = self.playlist.current;
        let old = self.current_path().cloned();
        let Some(playlist) = self.playlist.playlist.as_mut() else {
            return Ok(());
        };
        Arc::make_mut(playlist).remove(index);
        match current {
            Some(current) if current == index => {
                let next = playlist
                    .advance(index.checked_sub(1), Direction::Next, false, None)
                    .or_else(|| playlist.advance(None, Direction::Previous, false, None));
                self.select_from(old, next).await?;
            }
            Some(current) if current > index => self.playlist.current = Some(current - 1),
            _ => {}
        }
        Ok(())
    }

    async fn control_select(&mut self, index: usize) -> io::Result<bool> {
        self.refresh().await?;
        if self
            .playlist
            .playlist
            .as_ref()
            .and_then(|playlist| playlist.items().get(index))
            .is_some_and(|item| item.exists)
        {
            self.select(Some(index)).await?;
            return Ok(true);
        }
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn next_event(
        events: &mut MediaEvents,
    ) -> Result<Option<MediaEvent>, tokio::time::error::Elapsed> {
        tokio::time::timeout(Duration::from_secs(2), events.recv()).await
    }

    async fn next_end(
        events: &mut MediaEvents,
        revision: u64,
    ) -> Result<u64, Box<dyn std::error::Error>> {
        loop {
            match next_event(events).await? {
                Some(MediaEvent::PlaylistEnd {
                    revision: ending,
                    attempt,
                }) if ending == revision => {
                    return Ok(attempt);
                }
                None => return Err("Internal media stream ended".into()),
                _ => {}
            }
        }
    }

    #[tokio::test]
    async fn repository_duration_only_applies_to_the_current_playlist_item()
    -> Result<(), Box<dyn std::error::Error>> {
        let folder = tempfile::tempdir()?;
        let first = folder.path().join("first.funscript");
        let second = folder.path().join("second.funscript");
        for path in [&first, &second] {
            // The internal clock leaves all script parsing to repositories.
            std::fs::write(path, b"placeholder")?;
        }
        let settings = InternalSettings {
            playlist: Some(PlaylistInput::Paths(vec![first.clone(), second.clone()])),
            shuffle: true,
            ..InternalSettings::default()
        };
        let (session, mut events) = InternalSession::connect(settings).await?;
        let client = session.client();
        let state = client.subscribe();
        assert_eq!(
            next_event(&mut events).await?,
            Some(MediaEvent::Playing(false))
        );
        let Some(MediaEvent::InternalItemChanged {
            path: current,
            revision: initial,
            load_additional_scripts: false,
        }) = next_event(&mut events).await?
        else {
            return Err("Missing playlist path".into());
        };
        assert_eq!(initial, state.borrow().revision);
        assert!(initial > 0);
        assert!(current == first || current == second);

        let time = TimeSpan::from_seconds(6.0)?;
        client
            .send(InternalControl::ActiveScriptDuration {
                revision: initial,
                selection: 1,
                duration: Some(time),
            })
            .await?;
        assert_eq!(
            next_event(&mut events).await?,
            Some(MediaEvent::Duration(time))
        );
        assert_eq!(next_event(&mut events).await?, Some(MediaEvent::Speed(1.0)));
        let start = MediaEvent::Position {
            time: TimeSpan::from_seconds(0.0)?,
            force_seek: true,
        };
        assert_eq!(next_event(&mut events).await?, Some(start.clone()));
        assert_eq!(
            next_event(&mut events).await?,
            Some(MediaEvent::Playing(false))
        );

        client.send(InternalControl::Speed(2.0)).await?;
        assert_eq!(next_event(&mut events).await?, Some(MediaEvent::Speed(2.0)));
        let next_index = usize::from(current == first);
        client.send(InternalControl::Select(next_index)).await?;
        assert_eq!(next_event(&mut events).await?, Some(MediaEvent::Reset));
        let Some(MediaEvent::InternalItemChanged {
            path: next,
            revision,
            load_additional_scripts: false,
        }) = next_event(&mut events).await?
        else {
            return Err("Missing next playlist path".into());
        };
        assert_ne!(current, next);
        assert_eq!(revision, state.borrow().revision);
        assert!(revision > initial);

        client
            .send(InternalControl::ActiveScriptDuration {
                revision: initial,
                selection: 2,
                duration: Some(time),
            })
            .await?;
        assert!(
            tokio::time::timeout(Duration::from_millis(160), events.recv())
                .await
                .is_err()
        );
        client
            .send(InternalControl::ActiveScriptDuration {
                revision,
                selection: 2,
                duration: Some(time),
            })
            .await?;
        assert_eq!(
            next_event(&mut events).await?,
            Some(MediaEvent::Duration(time))
        );
        assert_eq!(next_event(&mut events).await?, Some(MediaEvent::Speed(2.0)));
        assert_eq!(next_event(&mut events).await?, Some(start));
        assert_eq!(
            next_event(&mut events).await?,
            Some(MediaEvent::Playing(false))
        );
        client
            .send(InternalControl::ActiveScriptDuration {
                revision,
                selection: 3,
                duration: None,
            })
            .await?;
        assert_eq!(
            next_event(&mut events).await?,
            Some(MediaEvent::Playing(false))
        );
        assert_eq!(
            next_event(&mut events).await?,
            Some(MediaEvent::DurationCleared)
        );
        client
            .send(InternalControl::ActiveScriptDuration {
                revision,
                selection: 2,
                duration: Some(time),
            })
            .await?;
        assert!(
            tokio::time::timeout(Duration::from_millis(160), events.recv())
                .await
                .is_err()
        );
        client
            .send(InternalControl::ChangeMode(
                PlaylistMode::LoadAdditionalScripts,
                Some(true),
            ))
            .await?;
        assert_eq!(next_event(&mut events).await?, Some(MediaEvent::Reset));
        assert_eq!(
            next_event(&mut events).await?,
            Some(MediaEvent::InternalItemChanged {
                path: next,
                revision: revision + 1,
                load_additional_scripts: true,
            })
        );
        client
            .send(InternalControl::ActiveScriptDuration {
                revision,
                selection: 4,
                duration: Some(time),
            })
            .await?;
        assert!(
            tokio::time::timeout(Duration::from_millis(160), events.recv())
                .await
                .is_err()
        );
        assert!(session.shutdown().await?.load_additional_scripts);
        Ok(())
    }

    #[tokio::test]
    async fn loop_at_item_end_does_not_advance_and_previous_item_seeks_are_ignored()
    -> Result<(), Box<dyn std::error::Error>> {
        let directory = tempfile::tempdir()?;
        let items =
            ["first.funscript", "second.funscript"].map(|filename| directory.path().join(filename));
        for item in &items {
            std::fs::write(item, b"fixture")?;
        }
        let settings = InternalSettings {
            playlist: Some(PlaylistInput::Paths(items.to_vec())),
            ..InternalSettings::default()
        };
        let (session, mut events) = InternalSession::connect(settings).await?;
        let client = session.client();
        let state = client.subscribe();
        let _ = next_event(&mut events).await?;
        let Some(MediaEvent::InternalItemChanged { revision, .. }) =
            next_event(&mut events).await?
        else {
            return Err("Missing first item".into());
        };
        let duration = TimeSpan::from_seconds(0.05)?;
        client
            .send(InternalControl::ActiveScriptDuration {
                revision,
                selection: 1,
                duration: Some(duration),
            })
            .await?;
        client.send(InternalControl::Play(true)).await?;
        let stale = next_end(&mut events, revision).await?;
        client
            .send(InternalControl::Seek(TimeSpan::from_seconds(0.01)?))
            .await?;
        let attempt = next_end(&mut events, revision).await?;
        assert_ne!(stale, attempt);
        client
            .send(InternalControl::CompleteItem {
                revision,
                attempt: stale,
                repeat: None,
            })
            .await?;
        assert_eq!(state.borrow().current, Some(0));
        // The owner resolves AB before the source can advance the playlist.
        let repeat = TimeSpan::from_seconds(0.02)?;
        client
            .send(InternalControl::CompleteItem {
                revision,
                attempt,
                repeat: Some(repeat),
            })
            .await?;
        assert_eq!(
            next_event(&mut events).await?,
            Some(MediaEvent::Position {
                time: repeat,
                force_seek: true
            })
        );
        assert_eq!(state.borrow().current, Some(0));

        client.send(InternalControl::Step(Direction::Next)).await?;
        let next_revision = state.borrow().revision;
        assert_eq!(state.borrow().current, Some(1));
        assert!(next_revision > revision);
        client.send(InternalControl::Play(false)).await?;
        client
            .send(InternalControl::ActiveScriptDuration {
                revision: next_revision,
                selection: 2,
                duration: Some(TimeSpan::from_seconds(1.0)?),
            })
            .await?;
        client
            .queue_for_item(InternalControl::Seek(repeat), Some(revision))?
            .await??;
        for _ in 0..8 {
            match tokio::time::timeout(Duration::from_millis(40), events.recv()).await {
                Ok(Some(event)) => assert_ne!(
                    event,
                    MediaEvent::Position {
                        time: repeat,
                        force_seek: true
                    }
                ),
                _ => break,
            }
        }
        session.shutdown().await?;
        Ok(())
    }

    #[tokio::test]
    async fn closing_drains_accepted_playlist_settings_after_the_event_receiver_stops()
    -> Result<(), Box<dyn std::error::Error>> {
        let (session, events) = InternalSession::connect(InternalSettings::default()).await?;
        let client = session.client();
        drop(events);
        drop(client.queue(InternalControl::ChangeMode(
            PlaylistMode::Looping,
            Some(true),
        ))?);
        drop(client.queue(InternalControl::ChangeMode(
            PlaylistMode::Shuffle,
            Some(true),
        ))?);
        let final_settings = session.shutdown().await?;
        assert!(final_settings.shuffle);
        assert!(!final_settings.looping);
        Ok(())
    }

    #[tokio::test]
    async fn one_item_repeat_resumes_playback_after_end() -> Result<(), Box<dyn std::error::Error>>
    {
        let directory = tempfile::tempdir()?;
        let script = directory.path().join("only.funscript");
        std::fs::write(&script, b"fixture")?;
        for looping in [false, true] {
            let settings = InternalSettings {
                playlist: Some(PlaylistInput::Paths(vec![script.clone()])),
                shuffle: !looping,
                looping,
                ..InternalSettings::default()
            };
            let (session, mut events) = InternalSession::connect(settings).await?;
            let client = session.client();
            let _ = next_event(&mut events).await?;
            let Some(MediaEvent::InternalItemChanged { revision, .. }) =
                next_event(&mut events).await?
            else {
                return Err("Missing singleton playlist item".into());
            };
            client
                .send(InternalControl::ActiveScriptDuration {
                    revision,
                    selection: 1,
                    duration: Some(TimeSpan::from_seconds(0.05)?),
                })
                .await?;
            client.send(InternalControl::Play(true)).await?;
            let attempt = next_end(&mut events, revision).await?;
            client
                .send(InternalControl::CompleteItem {
                    revision,
                    attempt,
                    repeat: None,
                })
                .await?;
            assert_eq!(
                next_event(&mut events).await?,
                Some(MediaEvent::Position {
                    time: TimeSpan::from_seconds(0.0)?,
                    force_seek: true,
                })
            );
            assert_eq!(
                next_event(&mut events).await?,
                Some(MediaEvent::Playing(true))
            );
            session.shutdown().await?;
        }
        Ok(())
    }
}
