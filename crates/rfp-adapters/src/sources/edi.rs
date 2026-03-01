//! Native replacement for EDI (Easy Device Integration): games call it over
//! HTTP to play named scenes from a gallery of funscripts, and the player
//! follows it as a media source whose clock this module owns.

use std::{io, path::PathBuf, sync::Arc};

use rfp_core::time::TimeSpan;
use tokio::{
    sync::{mpsc, oneshot, watch},
    time::{Duration, Instant, sleep_until},
};
use tokio_util::sync::CancellationToken;

use crate::{
    catalog::CatalogSender,
    session_task::{CommandSender, Commands, Reply, SourceTask, answer},
    sources::media::{MediaEvent, MediaEvents},
};

#[cfg(any(target_os = "linux", target_os = "macos"))]
pub mod detect;
pub mod gallery;
pub mod game;
pub mod icon;
pub mod launch;
mod player;
#[cfg(any(target_os = "linux", target_os = "macos"))]
pub mod processes;
mod server;
pub mod steam;
mod vdf;

pub use gallery::{DefinitionKind, Gallery, GalleryError, MUTED_VARIANT};
pub use server::EdiRequest;

use gallery::Snapshot;
use player::{Output, Player};

/// The port games expect EDI on.
pub const DEFAULT_PORT: u16 = 5000;
/// How often the player hears the scene clock between changes.
const CLOCK_INTERVAL: Duration = Duration::from_millis(500);

#[derive(Debug, thiserror::Error)]
pub enum EdiError {
    #[error("Port {0} is in use. Close EDI or the program using it, or choose another port")]
    InUse(u16),
    #[error("Port {0} needs administrator rights. Choose a port from 1024 up, such as 5000")]
    Privileged(u16),
    #[error("Cannot listen on port {port}: {source}")]
    Bind { port: u16, source: io::Error },
    #[error(transparent)]
    Gallery(#[from] GalleryError),
    #[error("Cannot write EDI scene scripts: {0}")]
    Scripts(io::Error),
    #[error("EDI has stopped")]
    Stopped,
    #[error("EDI worker did not complete: {0}")]
    Worker(#[from] tokio::task::JoinError),
}

/// What the integration is doing, for display.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EdiStatus {
    pub port: u16,
    pub scene: Option<String>,
    pub kind: Option<DefinitionKind>,
    pub variant: Option<String>,
    pub playing: bool,
    pub paused: bool,
    pub intensity: u8,
    pub requests: u64,
    pub last_request: Option<String>,
    /// The last scene a game asked for that the gallery does not have.
    pub unknown: Option<String>,
}

#[derive(Debug)]
pub enum EdiControl {
    /// A request made from the player itself, such as a scene preview.
    Request(EdiRequest),
    Gallery(Arc<Gallery>),
    Variant(String),
}

#[derive(Clone, Debug)]
pub struct EdiOptions {
    pub port: u16,
    /// The device variant to play; the gallery's first when unset.
    pub variant: Option<String>,
    /// A folder owned by this session for the scene scripts it writes.
    pub cache: PathBuf,
    /// Receives every scene's scripts for the selected variant, so outputs
    /// that upload whole scripts can prepare them. Cleared when the session ends.
    pub catalog: Option<CatalogSender>,
}

#[derive(Debug)]
pub struct EdiSession {
    task: SourceTask<EdiError>,
    client: EdiClient,
}

#[derive(Clone, Debug)]
pub struct EdiClient {
    commands: CommandSender<EdiControl, EdiError>,
    status: watch::Receiver<EdiStatus>,
}

impl EdiClient {
    pub fn queue(&self, control: EdiControl) -> Result<Reply<EdiError>, EdiError> {
        self.commands.queue(control).ok_or(EdiError::Stopped)
    }

    pub fn subscribe(&self) -> watch::Receiver<EdiStatus> {
        self.status.clone()
    }

    pub fn status(&self) -> EdiStatus {
        self.status.borrow().clone()
    }
}

impl EdiSession {
    /// Listens on `options.port` of both loopback addresses and serves
    /// `gallery` until shut down.
    pub async fn start(
        gallery: Arc<Gallery>,
        options: EdiOptions,
    ) -> Result<(Self, MediaEvents), EdiError> {
        let listeners = server::bind(options.port).await.map_err(|source| {
            if source.kind() == io::ErrorKind::AddrInUse {
                EdiError::InUse(options.port)
            } else if source.kind() == io::ErrorKind::PermissionDenied {
                EdiError::Privileged(options.port)
            } else {
                EdiError::Bind {
                    port: options.port,
                    source,
                }
            }
        })?;
        let port = listeners
            .first()
            .and_then(|listener| listener.local_addr().ok())
            .map_or(options.port, |address| address.port());
        let cache = options.cache.clone();
        tokio::task::spawn_blocking(move || {
            let _ = std::fs::remove_dir_all(&cache);
            std::fs::create_dir_all(&cache)
        })
        .await?
        .map_err(EdiError::Scripts)?;
        let variant = options
            .variant
            .clone()
            .filter(|variant| {
                variant == MUTED_VARIANT || gallery.variants.iter().any(|known| known == variant)
            })
            .or_else(|| gallery.default_variant().map(str::to_owned))
            .unwrap_or_default();
        let (events, incoming) = mpsc::channel(64);
        let (commands, controls) = CommandSender::channel();
        let (status, status_receiver) = watch::channel(EdiStatus {
            port,
            intensity: 100,
            variant: Some(variant.clone()),
            ..EdiStatus::default()
        });
        let (requests, requested) = mpsc::channel(32);
        let (refreshes, refreshed) = mpsc::channel(8);
        let (routes, gallery_view) = watch::channel((gallery.clone(), variant.clone()));
        let shared = Arc::new(server::Shared {
            requests,
            refreshes,
            gallery: gallery_view,
        });
        let task = SourceTask::spawn(|stop| async move {
            for listener in listeners {
                tokio::spawn(server::serve(listener, shared.clone(), stop.child_token()));
            }
            drop(shared);
            let catalog = options.catalog;
            let mut worker = Worker {
                player: Player::new(gallery),
                presenter: Presenter {
                    cache: options.cache,
                    variant,
                    ..Presenter::default()
                },
                events,
                status,
                routes,
                snapshot: None,
                catalog: catalog.clone(),
                published: None,
            };
            let result = match worker.publish_catalog().await {
                Ok(()) => worker.run(stop, requested, refreshed, controls).await,
                Err(error) => Err(error),
            };
            if let Some(catalog) = catalog {
                catalog.send_replace(None);
            }
            result
        });
        Ok((
            Self {
                task,
                client: EdiClient {
                    commands,
                    status: status_receiver,
                },
            },
            MediaEvents::new(incoming),
        ))
    }

    pub fn client(&self) -> EdiClient {
        self.client.clone()
    }

    pub async fn shutdown(self) -> Result<(), EdiError> {
        self.task.shutdown().await
    }
}

type Requested = mpsc::Receiver<(EdiRequest, oneshot::Sender<()>)>;
type Refreshed = mpsc::Receiver<oneshot::Sender<()>>;

struct Worker {
    player: Player,
    presenter: Presenter,
    events: mpsc::Sender<MediaEvent>,
    status: watch::Sender<EdiStatus>,
    routes: watch::Sender<(Arc<Gallery>, String)>,
    /// The gallery's files when it was last read again, if it was.
    snapshot: Option<Snapshot>,
    catalog: Option<CatalogSender>,
    /// The gallery, variant and intensity whose catalog was published.
    published: Option<(Arc<Gallery>, String, u8)>,
}

impl Worker {
    async fn run(
        mut self,
        stop: CancellationToken,
        mut requested: Requested,
        mut refreshed: Refreshed,
        mut controls: Commands<EdiControl, EdiError>,
    ) -> Result<(), EdiError> {
        loop {
            let wake = [self.player.deadline(), self.presenter.deadline()]
                .into_iter()
                .flatten()
                .min()
                .unwrap_or_else(|| Instant::now() + Duration::from_secs(3600));
            tokio::select! {
                biased;
                () = stop.cancelled() => return Ok(()),
                () = self.events.closed() => return Ok(()),
                request = requested.recv() => {
                    let Some((request, applied)) = request else { return Ok(()) };
                    self.apply(request, true);
                    // Like EDI, answer once the scene changed, before devices follow.
                    let _ = applied.send(());
                    self.present().await?;
                }
                refresh = refreshed.recv() => {
                    let Some(done) = refresh else { return Ok(()) };
                    self.refresh().await?;
                    let _ = done.send(());
                }
                control = controls.recv() => {
                    let Some(command) = control else { return Ok(()) };
                    let result = self.control(command.control);
                    let result = match result {
                        Ok(()) => self.present().await,
                        Err(error) => Err(error),
                    };
                    answer(command.reply, result, |_| EdiError::Stopped)?;
                }
                () = sleep_until(wake) => {
                    self.player.tick(Instant::now());
                    self.present().await?;
                }
            }
        }
    }

    fn apply(&mut self, request: EdiRequest, from_game: bool) {
        let now = Instant::now();
        let description = request.to_string();
        match request {
            EdiRequest::Play { name, seek } => {
                if !self.player.play(&name, seek, now) {
                    self.status
                        .send_modify(|status| status.unknown = Some(name));
                }
            }
            EdiRequest::Stop => self.player.stop(now),
            EdiRequest::Pause { until_resume } => self.player.pause(until_resume, now),
            EdiRequest::Resume { at_current_time } => self.player.resume(at_current_time, now),
            EdiRequest::Intensity(intensity) => self.player.set_intensity(intensity),
        }
        if from_game {
            self.status.send_modify(|status| {
                status.requests += 1;
                status.last_request = Some(description);
            });
        }
    }

    fn control(&mut self, control: EdiControl) -> Result<(), EdiError> {
        match control {
            EdiControl::Request(request) => self.apply(request, false),
            EdiControl::Gallery(gallery) => {
                self.snapshot = None;
                self.set_gallery(gallery);
            }
            EdiControl::Variant(variant) => {
                self.presenter.variant = variant.clone();
                self.routes.send_modify(|(_, selected)| *selected = variant);
            }
        }
        Ok(())
    }

    fn set_gallery(&mut self, gallery: Arc<Gallery>) {
        self.player.set_gallery(gallery.clone());
        self.presenter.shown = None;
        self.presenter.reset = true;
        let variant = Some(self.presenter.variant.clone())
            .filter(|variant| {
                variant == MUTED_VARIANT || gallery.variants.iter().any(|known| known == variant)
            })
            .or_else(|| gallery.default_variant().map(str::to_owned))
            .unwrap_or_default();
        self.presenter.variant = variant.clone();
        self.routes.send_replace((gallery, variant));
    }

    /// Reads the gallery again when its files changed since it was last
    /// read. A gallery that no longer loads keeps playing as it was.
    async fn refresh(&mut self) -> Result<(), EdiError> {
        let gallery = self.player.gallery().clone();
        if gallery.source().as_os_str().is_empty() {
            return Ok(());
        }
        let known = self.snapshot.clone();
        let (snapshot, reloaded) = tokio::task::spawn_blocking(move || {
            // Taken before reading, so a change made while reading shows next time.
            let snapshot = gallery.snapshot();
            if known.as_ref() == Some(&snapshot) {
                return (snapshot, None);
            }
            let reloaded = Gallery::load(gallery.source())
                .ok()
                .filter(|reloaded| reloaded != &*gallery);
            (snapshot, reloaded)
        })
        .await?;
        self.snapshot = Some(snapshot);
        if let Some(gallery) = reloaded {
            self.set_gallery(Arc::new(gallery));
            self.present().await?;
        }
        Ok(())
    }

    /// Publishes every scene's scripts when the gallery, variant or
    /// intensity changed, so outputs can prepare scenes before games ask.
    async fn publish_catalog(&mut self) -> Result<(), EdiError> {
        let Some(sender) = &self.catalog else {
            return Ok(());
        };
        let gallery = self.player.gallery().clone();
        let variant = self.presenter.variant.clone();
        let intensity = self.player.intensity;
        if self
            .published
            .as_ref()
            .is_some_and(|(published, shown, level)| {
                Arc::ptr_eq(published, &gallery) && *shown == variant && *level == intensity
            })
        {
            return Ok(());
        }
        let sender = sender.clone();
        self.published = Some((gallery.clone(), variant.clone(), intensity));
        let catalog =
            tokio::task::spawn_blocking(move || gallery.catalog(&variant, intensity)).await?;
        let usable = catalog.scenes.iter().any(|scene| !scene.scripts.is_empty());
        sender.send_replace(usable.then(|| Arc::new(catalog)));
        Ok(())
    }

    async fn present(&mut self) -> Result<(), EdiError> {
        self.publish_catalog().await?;
        let now = Instant::now();
        let events = self
            .presenter
            .update(&self.player, now)
            .await
            .map_err(EdiError::Scripts)?;
        for event in events {
            if self.events.send(event).await.is_err() {
                return Ok(());
            }
        }
        let gallery = self.player.gallery();
        let scene = self
            .presenter
            .segment
            .as_ref()
            .map(|segment| segment.definition);
        self.status.send_modify(|status| {
            status.scene = scene.map(|index| gallery.definitions[index].name.clone());
            status.kind = scene.map(|index| gallery.definitions[index].kind);
            status.playing =
                matches!(self.player.output, Output::Playing { .. }) && self.presenter.playing;
            status.paused = self.player.paused();
            status.intensity = self.player.intensity;
            status.variant = Some(self.presenter.variant.clone());
        });
        Ok(())
    }
}

/// The scene the media clock follows.
#[derive(Clone, Copy, Debug)]
struct Segment {
    definition: usize,
    seek: i64,
    since: Instant,
    duration: i64,
    looped: bool,
}

impl Segment {
    fn position(&self, now: Instant) -> i64 {
        // Devices start a negative seek from the beginning.
        let time = self.seek.max(0) + now.saturating_duration_since(self.since).as_millis() as i64;
        if self.looped {
            time % self.duration.max(1)
        } else {
            time.min(self.duration)
        }
    }

    /// When the scene next reaches its end.
    fn end(&self, now: Instant) -> Instant {
        let remaining = self.duration - self.position(now);
        now + Duration::from_millis(remaining.max(0) as u64)
    }
}

/// Turns the player's output into ordered media events.
#[derive(Debug, Default)]
struct Presenter {
    cache: PathBuf,
    variant: String,
    last: Option<Output>,
    /// The scene, variant and intensity whose scripts are loaded.
    shown: Option<(usize, String, u8)>,
    revision: u64,
    segment: Option<Segment>,
    playing: bool,
    reset: bool,
    next_end: Option<Instant>,
    next_clock: Option<Instant>,
}

fn time(milliseconds: i64) -> Option<TimeSpan> {
    TimeSpan::from_seconds(milliseconds.max(0) as f64 / 1000.0).ok()
}

impl Presenter {
    fn deadline(&self) -> Option<Instant> {
        [self.next_end, self.next_clock].into_iter().flatten().min()
    }

    async fn update(&mut self, player: &Player, now: Instant) -> io::Result<Vec<MediaEvent>> {
        let mut events = Vec::new();
        if std::mem::take(&mut self.reset) {
            self.segment = None;
            self.playing = false;
            self.last = None;
            events.push(MediaEvent::Reset);
        }
        let output = player.output;
        let key = match output {
            Output::Playing { definition, .. } => {
                Some((definition, self.variant.clone(), player.intensity))
            }
            Output::Stopped => None,
        };
        let reload = key.is_some() && key != self.shown;
        if Some(output) == self.last && !reload {
            self.advance(now, &mut events);
            return Ok(events);
        }
        self.last = Some(output);
        let Output::Playing {
            definition,
            seek,
            since,
        } = output
        else {
            if self.playing {
                events.push(MediaEvent::Playing(false));
            }
            self.playing = false;
            self.segment = None;
            self.next_end = None;
            self.next_clock = None;
            return Ok(events);
        };
        let gallery = player.gallery().clone();
        let scene = &gallery.definitions[definition];
        if reload {
            let (variant, intensity) = (self.variant.clone(), player.intensity);
            let directory = self.cache.join(intensity.to_string());
            let source = gallery.clone();
            let written = tokio::task::spawn_blocking(move || {
                source.write_slice(definition, &variant, intensity, &directory)
            })
            .await
            .map_err(io::Error::other)??;
            let Some(path) = written else {
                // The muted variant, or a scene without scripts: nothing plays.
                self.shown = None;
                self.segment = None;
                self.next_end = None;
                self.next_clock = None;
                if self.playing {
                    events.push(MediaEvent::Playing(false));
                }
                self.playing = false;
                events.push(MediaEvent::Reset);
                return Ok(events);
            };
            self.revision += 1;
            self.shown = key;
            events.push(MediaEvent::InternalItemChanged {
                path,
                revision: self.revision,
                load_additional_scripts: true,
            });
            events.extend(time(scene.duration()).map(MediaEvent::Duration));
        }
        let segment = Segment {
            definition,
            seek,
            since,
            duration: scene.duration(),
            // An empty loop would end again every millisecond.
            looped: scene.looped && scene.duration() > 0,
        };
        self.segment = Some(segment);
        events.extend(
            time(segment.position(now)).map(|time| MediaEvent::Position {
                time,
                force_seek: true,
            }),
        );
        events.push(MediaEvent::Playing(true));
        self.playing = true;
        self.next_end = Some(segment.end(now));
        self.next_clock = Some(now + CLOCK_INTERVAL);
        Ok(events)
    }

    /// Follows the running scene: wraps loops and reports its clock.
    fn advance(&mut self, now: Instant, events: &mut Vec<MediaEvent>) {
        let Some(segment) = self.segment else {
            return;
        };
        if self.next_end.is_some_and(|end| end <= now) {
            if segment.looped {
                events.extend(
                    time(segment.position(now)).map(|time| MediaEvent::Position {
                        time,
                        force_seek: true,
                    }),
                );
                self.next_end = Some(segment.end(now + Duration::from_millis(1)));
                self.next_clock = Some(now + CLOCK_INTERVAL);
                return;
            }
            // A scene that does not loop holds its last position.
            self.next_end = None;
            self.next_clock = None;
            if self.playing {
                events.extend(time(segment.duration).map(|time| MediaEvent::Position {
                    time,
                    force_seek: false,
                }));
                events.push(MediaEvent::Playing(false));
                self.playing = false;
            }
            return;
        }
        if self.next_clock.is_some_and(|clock| clock <= now) {
            events.extend(
                time(segment.position(now)).map(|time| MediaEvent::Position {
                    time,
                    force_seek: false,
                }),
            );
            self.next_clock = Some(now + CLOCK_INTERVAL);
        }
    }
}

#[cfg(test)]
mod tests;
