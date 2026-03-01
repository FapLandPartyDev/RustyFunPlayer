//! Owned playback thread. Commands retain enqueue order; motion work and state
//! publication stay independent of the desktop event loop and transport I/O.

use std::{
    error::Error,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use rfp_core::{
    axis::AxisId,
    keyframes::Keyframe,
    math::Interpolation,
    media::{MediaContext, ResourceInfo},
    playback::{
        AxisControl, AxisSettings, AxisState, AxisValues, CadenceError, CadenceEvent, Engine,
        EngineError, IDLE_SLEEP_MS, MarkerKind, MarkerSeek, MediaLoop, MediaSeekError,
        ScriptChange, ScriptChangeError, ScriptLinkChange, SyncFilter, SyncReason, UpdateCadence,
        providers::{
            ProviderBank, ProviderConfiguration, ProviderEdit, ProviderKind, ScriptLoadError,
        },
    },
    script::{Resource, Script},
    text::ClrString,
    time::TimeSpan,
};
use tokio::sync::{oneshot, watch};

mod apply;
mod axis_parameter;
mod polled;
mod provider_parameter;
use apply::service_request;
pub use axis_parameter::AxisParameter;
use polled::{EventFeed, EventPublisher};
pub use polled::{PolledEvent, PolledEvents};
pub use provider_parameter::ProviderParameter;

#[derive(Clone, Copy, Debug)]
pub enum AxisFlag {
    LockScript,
    InvertScript,
    SpeedLimit,
    AutoHome,
    AutoHomeInsideScript,
    FillGaps,
    UpdateWhenPaused,
    UpdateWithoutScript,
}

#[derive(Clone, Copy, Debug)]
pub enum AxisInput {
    SmartLimit,
    MotionProvider,
}

impl AxisFlag {
    fn change(self, settings: &AxisSettings, enabled: Option<bool>) -> Option<AxisControl> {
        let (current, control): (bool, fn(bool) -> AxisControl) = match self {
            Self::LockScript => (settings.lock_script, AxisControl::LockScript),
            Self::InvertScript => (settings.invert_script, AxisControl::InvertChecked),
            Self::SpeedLimit => (settings.speed_limit_enabled, AxisControl::SpeedLimitEnabled),
            Self::AutoHome => (settings.auto_home_enabled, AxisControl::AutoHomeEnabled),
            Self::AutoHomeInsideScript => (
                settings.auto_home_inside_script,
                AxisControl::AutoHomeInsideScript,
            ),
            Self::FillGaps => (
                settings.motion_provider_fill_gaps,
                AxisControl::MotionProviderFillGaps,
            ),
            Self::UpdateWhenPaused => (
                settings.update_motion_provider_when_paused,
                AxisControl::MotionProviderWhenPaused,
            ),
            Self::UpdateWithoutScript => (
                settings.update_motion_provider_without_script,
                AxisControl::MotionProviderWithoutScript,
            ),
        };
        let enabled = enabled.unwrap_or(!current);
        (current != enabled).then(|| control(enabled))
    }
}

/// Synchronous application effects. Implementations must keep transport I/O off
/// the motion thread. Callback state reads and mutations use the supplied engine.
/// Repository dispatch and plugin notification are required, explicit contracts.
/// Outgoing effects retain a request's optional source generation: None uses
/// the live peer (including cadence effects), Some(0) means no peer at admission,
/// and Some(nonzero) binds that admitted peer through eventual transport delivery.
pub trait PlaybackDispatch: Send + 'static {
    type Error: Error + Send + 'static;

    fn script_changed(&self, engine: &mut Engine, change: ScriptChange) -> Result<(), Self::Error>;
    fn script_changed_for_source(
        &self,
        engine: &mut Engine,
        change: ScriptChange,
        _source_generation: Option<u64>,
    ) -> Result<(), Self::Error> {
        self.script_changed(engine, change)
    }
    fn reload_scripts(&self, engine: &mut Engine) -> Result<(), Self::Error>;
    fn duration_changed(&self, engine: &mut Engine) -> Result<(), Self::Error>;
    /// Recheck source-bound commands that mutate the shared motion owner.
    fn source_is_current(&self, _generation: u64) -> bool {
        false
    }
    /// Publish the requested source control without changing observed media
    /// playback state. The source's notification performs that later change.
    fn play_pause(
        &self,
        engine: &mut Engine,
        should_be_playing: bool,
        source_generation: Option<u64>,
    ) -> Result<(), Self::Error>;
    fn change_path(
        &self,
        _path: ClrString,
        _source_generation: Option<u64>,
    ) -> Result<(), Self::Error> {
        Ok(())
    }
    fn change_speed(
        &self,
        engine: &mut Engine,
        speed: f64,
        source_generation: Option<u64>,
    ) -> Result<(), Self::Error>;
    fn effect(
        &self,
        engine: &mut Engine,
        effect: CadenceEvent,
        source_generation: Option<u64>,
    ) -> Result<(), Self::Error>;
}

#[derive(Debug)]
pub enum MediaUpdate {
    Resource {
        resource: Option<Arc<ResourceInfo<MediaContext>>>,
        reload_scripts: bool,
        item_revision: Option<u64>,
    },
    Reset,
    Playing(bool),
    Duration(TimeSpan),
    DurationCleared,
    Position {
        time: TimeSpan,
        force_seek: bool,
    },
    Speed(f64),
}

#[derive(Clone, Copy, Debug)]
pub enum LoopEndpoint {
    Start,
    End,
}

/// Origin of a managed callback. A newer assignment, including a clear,
/// supersedes work submitted for the previous assignment on that axis.
#[derive(Clone, Copy, Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScriptAssignmentToken {
    pub axis: AxisId,
    pub revision: u64,
}

#[derive(Debug)]
pub enum PlaybackAction {
    /// Complete previously admitted actions and publish their final settings.
    Barrier,
    ConfigureAxes(Vec<(AxisId, f64)>),
    Media(MediaUpdate),
    PlayPause(bool),
    SetPlaying(bool),
    MediaPath(ClrString),
    MediaSpeed {
        value: f64,
        relative: bool,
    },
    /// The script handler of SyncRequestMessage. Completion is an owner
    /// barrier: output must await it before creating its fresh sampling state.
    Sync {
        axes: Option<Vec<AxisId>>,
    },
    CancelSync {
        axes: Option<Vec<AxisId>>,
    },
    SyncFor {
        reason: SyncReason,
        axes: Option<Vec<AxisId>>,
    },
    ConfigureSync {
        duration: f64,
        filter: SyncFilter,
    },
    /// Whether the media source plays scenes that start where the axes are,
    /// as EDI does, instead of synchronizing on media events.
    SceneJoins(bool),
    GlobalOffset(f64),
    AxisTransition {
        axis: AxisId,
        target: f64,
        duration: f64,
        relative: bool,
    },
    /// Motion another program sends through an input. The axis follows it
    /// over its script and motion provider until it completes.
    ExternalMotion {
        axis: AxisId,
        target: f64,
        duration: f64,
    },
    AxisControl {
        axis: AxisId,
        control: AxisControl,
    },
    SetAxisFlag {
        axis: AxisId,
        flag: AxisFlag,
        enabled: Option<bool>,
    },
    SetAllScriptLocks(Option<bool>),
    SetAxisParameter {
        axis: AxisId,
        parameter: AxisParameter,
        value: f64,
        relative: bool,
    },
    SetAxisInput {
        axis: AxisId,
        input: Option<AxisId>,
        kind: AxisInput,
    },
    ConfigureMotionProvider {
        axis: AxisId,
        edit: ProviderEdit,
    },
    SetProviderParameter {
        axis: AxisId,
        provider: ProviderKind,
        parameter: ProviderParameter,
        value: f64,
        relative: bool,
    },
    LoadLoopingMotionScript {
        axis: AxisId,
        path: Arc<PathBuf>,
        script: Option<Resource>,
    },
    SetMotionCurvePoints {
        axis: AxisId,
        points: Arc<[Keyframe]>,
        shape: Option<(f64, Interpolation)>,
    },
    ResetMotionCurve {
        axis: AxisId,
        sync: bool,
    },
    PluginScriptParameter {
        axis: AxisId,
        control: AxisControl,
        assignment: Option<ScriptAssignmentToken>,
    },
    /// Resolve the checked value on the owner, after previously admitted
    /// controls, so rapid desktop clicks cannot toggle a stale UI snapshot.
    ToggleAxisInvert(AxisId),
    ToggleAxisScriptLock(AxisId),
    ToggleAxisSpeedLimit(AxisId),
    ToggleAxisAutoHome(AxisId),
    ToggleAxisHomeInsideScript(AxisId),
    ReadScript {
        axis: AxisId,
        script: Script,
    },
    ChangeScripts(Vec<(AxisId, Option<Arc<Resource>>)>),
    /// Continue each axis's script with a grown version of it, as a live
    /// script receives appended actions: no resynchronization, no restart.
    ExtendScripts(Vec<(AxisId, Arc<Resource>)>),
    LoadShortcutScripts(Vec<(AxisId, Arc<Resource>)>),
    ConfigureScriptLink {
        axis: AxisId,
        change: ScriptLinkChange,
        preferred: Option<Arc<Resource>>,
    },
    RepositoryScripts {
        axes: Vec<AxisId>,
        scripts: crate::script_directory::RepositoryScripts,
    },
    SelectRepositoryScript {
        id: AxisId,
        script: Arc<Resource>,
        defaults: Option<crate::script_directory::RepositoryScripts>,
    },
    ClearScript(AxisId),
    ResolvePlaylistEnd {
        revision: u64,
        repeat: oneshot::Sender<Option<TimeSpan>>,
    },
    SeekTime(f64),
    SeekPercent(f64),
    SeekMarker(MarkerKind, MarkerSeek),
    SeekScriptStart {
        offset: f64,
        only_before: bool,
    },
    SkipGap {
        axes: Option<Vec<AxisId>>,
        minimum: f64,
    },
    LoopStart(f64),
    LoopEnd(f64),
    LoopAtCurrentPosition(LoopEndpoint),
    CycleLoopAtCurrentPosition,
    Loop {
        start: f64,
        end: f64,
        relative: bool,
    },
    LoopChapter,
    ClearLoop,
}

impl PlaybackAction {
    pub fn controls_media_item(&self) -> bool {
        matches!(
            self,
            Self::PlayPause(_)
                | Self::SetPlaying(_)
                | Self::MediaSpeed { .. }
                | Self::SeekTime(_)
                | Self::SeekPercent(_)
                | Self::SeekMarker(..)
                | Self::SeekScriptStart { .. }
                | Self::SkipGap { .. }
                | Self::LoopStart(_)
                | Self::LoopEnd(_)
                | Self::LoopAtCurrentPosition(_)
                | Self::CycleLoopAtCurrentPosition
                | Self::Loop { .. }
                | Self::LoopChapter
                | Self::ClearLoop
        )
    }
}
#[derive(Debug, thiserror::Error)]
pub enum PlaybackError<E> {
    #[error("playback owner has stopped")]
    Stopped,
    #[error("playback callbacks must use the supplied engine for synchronous reentry")]
    ReentrantRequest,
    #[error("playback worker failed: {0}")]
    Terminated(Arc<str>),
    #[error("cannot start playback thread: {0}")]
    Start(std::io::Error),
    #[error("playback thread panicked")]
    Panicked,
    #[error(transparent)]
    Engine(#[from] EngineError),
    #[error(transparent)]
    Script(#[from] ScriptChangeError<E>),
    #[error(transparent)]
    Seek(#[from] MediaSeekError),
    #[error(transparent)]
    Cadence(#[from] CadenceError<E>),
    #[error("playback observer failed: {0}")]
    Observer(E),
    #[error("cannot load a shortcut script while axis {0} has a locked script")]
    LockedShortcutAxis(AxisId),
    #[error("the media source changed during shortcut script loading")]
    StaleShortcutSource,
    #[error("invalid motion provider parameters for axis {0}")]
    InvalidMotionProvider(AxisId),
    #[error("cannot load motion script for axis {axis}: {source}")]
    LoopingMotionScript {
        axis: AxisId,
        source: ScriptLoadError,
    },
}

#[derive(Clone, Debug)]
pub struct PlaybackAxis {
    pub id: AxisId,
    pub default_value: f64,
    pub state: AxisState,
    pub script: Option<Arc<Resource>>,
    pub settings: Arc<AxisSettings>,
    /// The engine's [`Axis::settings_revision`](rfp_core::playback::Axis::settings_revision)
    /// when `settings` was last compared.
    settings_revision: u64,
    pub provider_configuration: ProviderConfiguration,
    pub looping_file: Option<Arc<PathBuf>>,
    pub looping_script: Option<Arc<Resource>>,
    pub curve_points: Option<Arc<[Keyframe]>>,
    pub curve_time: f64,
}

#[derive(Clone, Debug)]
pub struct PlaybackSnapshot {
    pub axes: Vec<PlaybackAxis>,
    pub position: f64,
    pub duration: f64,
    pub playing: bool,
    pub speed: f64,
    pub media_loop: MediaLoop,
    pub global_offset: f64,
    pub resource: Option<Arc<ResourceInfo<MediaContext>>>,
    pub item_revision: Option<u64>,
    pub playlist_duration: Option<TimeSpan>,
}

/// Playback values that can be copied without retaining the axis and script snapshot.
#[derive(Clone, Copy, Debug)]
pub struct PlaybackClock {
    pub position: f64,
    pub duration: f64,
    pub playing: bool,
    pub speed: f64,
    pub global_offset: f64,
}

impl PlaybackSnapshot {
    fn new(engine: &Engine, providers: &ProviderBank) -> Self {
        Self {
            axes: engine
                .axes()
                .iter()
                .map(|axis| {
                    let provider = providers.axis(axis.id());
                    PlaybackAxis {
                        id: axis.id(),
                        default_value: axis.default_value(),
                        state: *axis.state(),
                        script: axis.script.clone(),
                        settings: Arc::new(axis.settings.clone()),
                        settings_revision: axis.settings_revision(),
                        provider_configuration: provider
                            .map(|provider| provider.configuration())
                            .unwrap_or_default(),
                        looping_file: provider
                            .and_then(|provider| provider.script.source_file().cloned()),
                        looping_script: provider
                            .and_then(|provider| provider.script.script().cloned()),
                        curve_points: provider
                            .and_then(|provider| provider.curve.shared_points().cloned()),
                        curve_time: provider.map_or(0.0, |provider| provider.curve.time()),
                    }
                })
                .collect(),
            position: engine.media_position,
            duration: engine.media_duration,
            playing: engine.playing,
            speed: engine.playback_speed,
            media_loop: engine.media_loop,
            global_offset: engine.global_offset,
            resource: engine.media_resource.clone(),
            item_revision: engine.media_item_revision,
            playlist_duration: playlist_duration(engine),
        }
    }

    /// Refresh the snapshot in place. The result reports whether any presented
    /// value changed, so an unchanged idle owner does not wake subscribers.
    /// The auto-home timer is excluded: it advances on every tick while an axis
    /// rests, but no subscriber presents it and it never changes values alone.
    fn update(&mut self, engine: &Engine, providers: Option<&ProviderBank>) -> bool {
        if let Some(providers) = providers
            && (self.axes.len() != engine.axes().len()
                || self.axes.iter().zip(engine.axes()).any(|(snapshot, axis)| {
                    snapshot.id != axis.id() || snapshot.default_value != axis.default_value()
                }))
        {
            *self = Self::new(engine, providers);
            return true;
        }
        let mut updated_playlist = self.item_revision != engine.media_item_revision;
        let mut changed = updated_playlist;
        for (snapshot, axis) in self.axes.iter_mut().zip(engine.axes()) {
            changed |= !same_presented_state(&snapshot.state, axis.state());
            snapshot.state = *axis.state();
            if let Some(providers) = providers {
                // Settings are presentation data. Never clone their strings or
                // limit curves in the motion thread's per-tick polling path,
                // and keep the shared copy while its contents are unchanged.
                // An unchanged revision proves unchanged settings without
                // comparing them.
                if snapshot.settings_revision != axis.settings_revision() {
                    snapshot.settings_revision = axis.settings_revision();
                    if *snapshot.settings != axis.settings {
                        snapshot.settings = Arc::new(axis.settings.clone());
                        changed = true;
                    }
                }
                if let Some(provider) = providers.axis(axis.id()) {
                    let configuration = provider.configuration();
                    let looping_file = provider.script.source_file();
                    let looping_script = provider.script.script();
                    let curve_points = provider.curve.shared_points();
                    let curve_time = provider.curve.time();
                    changed |= snapshot.provider_configuration != configuration
                        || !same_arc_ref(&snapshot.looping_file, looping_file)
                        || !same_arc_ref(&snapshot.looping_script, looping_script)
                        || !same_arc_ref(&snapshot.curve_points, curve_points)
                        || snapshot.curve_time.to_bits() != curve_time.to_bits();
                    snapshot.provider_configuration = configuration;
                    snapshot.looping_file = looping_file.cloned();
                    snapshot.looping_script = looping_script.cloned();
                    snapshot.curve_points = curve_points.cloned();
                    snapshot.curve_time = curve_time;
                }
            }
            if !same_arc(&snapshot.script, &axis.script) {
                snapshot.script.clone_from(&axis.script);
                updated_playlist = true;
                changed = true;
            }
        }
        changed |= self.position.to_bits() != engine.media_position.to_bits()
            || self.duration.to_bits() != engine.media_duration.to_bits()
            || self.playing != engine.playing
            || self.speed.to_bits() != engine.playback_speed.to_bits()
            || self.media_loop != engine.media_loop
            || self.global_offset.to_bits() != engine.global_offset.to_bits();
        self.position = engine.media_position;
        self.duration = engine.media_duration;
        self.playing = engine.playing;
        self.speed = engine.playback_speed;
        self.media_loop = engine.media_loop;
        self.global_offset = engine.global_offset;
        if !same_arc(&self.resource, &engine.media_resource) {
            self.resource.clone_from(&engine.media_resource);
            changed = true;
        }
        if updated_playlist {
            self.item_revision = engine.media_item_revision;
            self.playlist_duration = playlist_duration(engine);
        }
        changed
    }

    pub fn axis(&self, id: AxisId) -> Option<&PlaybackAxis> {
        self.axes.iter().find(|axis| axis.id == id)
    }
}

fn playlist_duration(engine: &Engine) -> Option<TimeSpan> {
    engine.media_item_revision?;
    engine
        .axes()
        .iter()
        .filter_map(|axis| axis.script.as_ref()?.keyframes.as_ref()?.last())
        .filter_map(|frame| TimeSpan::from_seconds(frame.position).ok())
        .filter(|duration| duration.ticks() > 0)
        .max()
}

fn same_arc<T: ?Sized>(left: &Option<Arc<T>>, right: &Option<Arc<T>>) -> bool {
    same_arc_ref(left, right.as_ref())
}

fn same_arc_ref<T: ?Sized>(left: &Option<Arc<T>>, right: Option<&Arc<T>>) -> bool {
    match (left, right) {
        (Some(left), Some(right)) => Arc::ptr_eq(left, right),
        (None, None) => true,
        _ => false,
    }
}

/// Bitwise state equality, so NaN values compare unchanged. See
/// `PlaybackSnapshot::update` for the excluded auto-home timer.
fn same_presented_state(left: &AxisState, right: &AxisState) -> bool {
    fn same(left: f64, right: f64) -> bool {
        left.to_bits() == right.to_bits()
    }
    fn same_option(left: Option<f64>, right: Option<f64>) -> bool {
        match (left, right) {
            (Some(left), Some(right)) => same(left, right),
            (None, None) => true,
            _ => false,
        }
    }
    fn same_frame(left: Option<Keyframe>, right: Option<Keyframe>) -> bool {
        match (left, right) {
            (Some(left), Some(right)) => {
                same(left.position, right.position) && same(left.value, right.value)
            }
            (None, None) => true,
            _ => false,
        }
    }
    // Destructure so a new state field must be classified here.
    let AxisState {
        index,
        value,
        script_value,
        motion_provider_value,
        transition_value,
        speed,
        inside_gap,
        sync_time,
        auto_home_time: _,
        auto_home_start_value,
        is_dirty,
        is_auto_homing,
        is_speed_limited,
        is_smart_limited,
        event,
        event_count,
    } = *left;
    let same_event = match (event, right.event) {
        (Some(left), Some(right)) => {
            left.kind == right.kind
                && same(left.target, right.target)
                && same(left.duration, right.duration)
                && same_option(left.speed_limit, right.speed_limit)
                && same_frame(left.from, right.from)
                && same_frame(left.to, right.to)
        }
        (None, None) => true,
        _ => false,
    };
    same_event
        && index == right.index
        && same(value, right.value)
        && same(script_value, right.script_value)
        && same(motion_provider_value, right.motion_provider_value)
        && same(transition_value, right.transition_value)
        && same(speed, right.speed)
        && inside_gap == right.inside_gap
        && same(sync_time, right.sync_time)
        && same(auto_home_start_value, right.auto_home_start_value)
        && is_dirty == right.is_dirty
        && is_auto_homing == right.is_auto_homing
        && is_speed_limited == right.is_speed_limited
        && is_smart_limited == right.is_smart_limited
        && event_count == right.event_count
}

struct Request<E> {
    action: PlaybackAction,
    source_generation: Option<u64>,
    item_revision: Option<u64>,
    reply: oneshot::Sender<Result<(), PlaybackError<E>>>,
}

#[derive(Debug)]
pub struct PlaybackClient<E> {
    values: AxisValues,
    sender: mpsc::Sender<Request<E>>,
    state: watch::Receiver<PlaybackSnapshot>,
    events: EventFeed,
    wake: thread::Thread,
    terminal: watch::Receiver<PlaybackStatus>,
}

impl<E> Clone for PlaybackClient<E> {
    fn clone(&self) -> Self {
        Self {
            values: self.values.clone(),
            sender: self.sender.clone(),
            state: self.state.clone(),
            events: self.events.clone(),
            wake: self.wake.clone(),
            terminal: self.terminal.clone(),
        }
    }
}

#[must_use = "await completion to observe command errors"]
#[derive(Debug)]
pub struct PlaybackCompletion<E> {
    response: oneshot::Receiver<Result<(), PlaybackError<E>>>,
    terminal: watch::Receiver<PlaybackStatus>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PlaybackStatus {
    Running,
    Stopped,
    /// Supervision diagnostic; shutdown retains the original typed error.
    Failed(Arc<str>),
}

/// Deliver owned views so subscribers cannot hold the motion publication lock
/// while rendering, opening dialogs, dispatching commands or shutting down.
#[derive(Debug)]
pub struct PlaybackSubscription<T> {
    state: watch::Receiver<T>,
}

impl<T: Clone> PlaybackSubscription<T> {
    pub async fn next(&mut self) -> Result<T, watch::error::RecvError> {
        self.state.changed().await?;
        Ok(self.state.borrow_and_update().clone())
    }
}

impl<E> PlaybackCompletion<E> {
    pub async fn wait(mut self) -> Result<(), PlaybackError<E>> {
        if let Ok(result) = self.response.await {
            return result;
        }
        // The request queue drops before the supervisor publishes its terminal
        // status. Wait for that publication instead of losing the failure cause.
        loop {
            match self.terminal.borrow().clone() {
                PlaybackStatus::Failed(message) => return Err(PlaybackError::Terminated(message)),
                PlaybackStatus::Stopped => return Err(PlaybackError::Stopped),
                PlaybackStatus::Running => {}
            }
            if self.terminal.changed().await.is_err() {
                return Err(PlaybackError::Stopped);
            }
        }
    }
}

impl<E> PlaybackClient<E> {
    /// Admission occurs immediately. Dropping a completion does not retract an
    /// accepted action. Shutdown, rather than an arbitrary timeout, ends requests.
    pub fn queue(&self, action: PlaybackAction) -> Result<PlaybackCompletion<E>, PlaybackError<E>> {
        self.enqueue(action, None, None)
    }

    /// Bind outgoing effects to the peer at admission. Zero means there was
    /// no connected peer; it must not become a later connection's control.
    pub fn queue_for_source(
        &self,
        action: PlaybackAction,
        generation: u64,
    ) -> Result<PlaybackCompletion<E>, PlaybackError<E>> {
        self.enqueue(action, Some(generation), None)
    }

    /// Bind a control calculated from the displayed item to the same owner
    /// revision, even if a newer path was admitted before this request.
    pub fn queue_for_item(
        &self,
        action: PlaybackAction,
        generation: u64,
        item_revision: u64,
    ) -> Result<PlaybackCompletion<E>, PlaybackError<E>> {
        self.enqueue(action, Some(generation), Some(item_revision))
    }

    fn enqueue(
        &self,
        action: PlaybackAction,
        source_generation: Option<u64>,
        item_revision: Option<u64>,
    ) -> Result<PlaybackCompletion<E>, PlaybackError<E>> {
        if thread::current().id() == self.wake.id() {
            return Err(PlaybackError::ReentrantRequest);
        }
        let (reply, response) = oneshot::channel();
        self.sender
            .send(Request {
                action,
                source_generation,
                item_revision,
                reply,
            })
            .map_err(|_| PlaybackError::Stopped)?;
        self.wake.unpark();
        Ok(PlaybackCompletion {
            response,
            terminal: self.terminal.clone(),
        })
    }

    pub fn subscribe(&self) -> PlaybackSubscription<PlaybackSnapshot> {
        PlaybackSubscription {
            state: self.state.clone(),
        }
    }
    pub fn status(&self) -> PlaybackStatus {
        self.terminal.borrow().clone()
    }
    pub fn subscribe_status(&self) -> PlaybackSubscription<PlaybackStatus> {
        PlaybackSubscription {
            state: self.terminal.clone(),
        }
    }
    pub fn snapshot(&self) -> PlaybackSnapshot {
        self.state.borrow().clone()
    }

    pub fn clock(&self) -> PlaybackClock {
        let state = self.state.borrow();
        PlaybackClock {
            position: state.position,
            duration: state.duration,
            playing: state.playing,
            speed: state.speed,
            global_offset: state.global_offset,
        }
    }

    /// Copies each axis's state into `states`. The owner updates these states
    /// on every tick but notifies subscribers at most at the UI refresh rate,
    /// so a view that animates every display frame reads them here.
    pub fn axis_states(&self, states: &mut Vec<(AxisId, AxisState)>) {
        let current = self.state.borrow();
        states.clear();
        states.extend(current.axes.iter().map(|axis| (axis.id, axis.state)));
    }

    pub fn axis_value(&self, id: AxisId) -> Option<f64> {
        self.values.get(id)
    }

    /// The axis's value while it moves to its home position, from the same
    /// state that reports the homing.
    pub fn axis_homing(&self, id: AxisId) -> Option<f64> {
        self.state
            .borrow()
            .axis(id)
            .filter(|axis| axis.state.is_auto_homing)
            .map(|axis| axis.state.value)
    }

    pub(crate) fn axis_speed_limit(&self, id: AxisId) -> Option<f64> {
        let current = self.state.borrow();
        let axis = current.axis(id)?;
        axis.settings
            .speed_limit_enabled
            .then_some(axis.settings.speed_limit_units_per_second)
    }

    pub fn subscribe_polled(&self) -> PolledEvents {
        self.events.subscribe()
    }
}

#[derive(Debug)]
pub struct PlaybackOwner<E> {
    client: PlaybackClient<E>,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<Result<(), PlaybackError<E>>>>,
}

impl<E: Error + Send + 'static> PlaybackOwner<E> {
    pub fn start(
        mut engine: Engine,
        providers: ProviderBank,
        dispatch: impl PlaybackDispatch<Error = E>,
    ) -> Result<Self, PlaybackError<E>> {
        let values = engine.live_values();
        let (sender, requests) = mpsc::channel();
        let (updates, state) = watch::channel(PlaybackSnapshot::new(&engine, &providers));
        let (events, event_feed) = EventPublisher::new(&engine);
        let (terminal, terminal_state) = watch::channel(PlaybackStatus::Running);
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        let worker = thread::Builder::new()
            .name("rfp-playback".into())
            .spawn(move || {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    run(
                        engine, providers, dispatch, requests, updates, events, stopped,
                    )
                }))
                .unwrap_or(Err(PlaybackError::Panicked));
                terminal.send_replace(match &result {
                    Ok(()) => PlaybackStatus::Stopped,
                    Err(error) => {
                        let message =
                            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                                error.to_string()
                            }))
                            .unwrap_or_else(|_| {
                                "playback failed; error formatting panicked".to_owned()
                            });
                        PlaybackStatus::Failed(message.into())
                    }
                });
                result
            })
            .map_err(PlaybackError::Start)?;
        let wake = worker.thread().clone();
        Ok(Self {
            client: PlaybackClient {
                values,
                sender,
                state,
                events: event_feed,
                wake,
                terminal: terminal_state,
            },
            stop,
            worker: Some(worker),
        })
    }

    pub fn client(&self) -> PlaybackClient<E> {
        self.client.clone()
    }

    pub fn shutdown(mut self) -> Result<(), PlaybackError<E>> {
        self.stop.store(true, Ordering::Release);
        self.client.wake.unpark();
        self.worker
            .take()
            .ok_or(PlaybackError::Stopped)?
            .join()
            .map_err(|_| PlaybackError::Panicked)?
    }
}

impl<E> Drop for PlaybackOwner<E> {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        self.client.wake.unpark();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

/// Wakeup bound while the engine is quiescent. Requests still wake the owner
/// at once; this only bounds idle cadence callbacks and stop polling.
const QUIESCENT_SLEEP_MS: u64 = 250;

fn run<D: PlaybackDispatch>(
    mut engine: Engine,
    mut providers: ProviderBank,
    dispatch: D,
    requests: mpsc::Receiver<Request<D::Error>>,
    updates: watch::Sender<PlaybackSnapshot>,
    mut events: EventPublisher,
    stop: Arc<AtomicBool>,
) -> Result<(), PlaybackError<D::Error>> {
    let mut publisher = SnapshotPublisher::new(updates);
    let mut cadence = UpdateCadence::default();
    let mut began = Instant::now();
    let mut elapsed = 0.0;
    // Presented changes captured by silent per-tick updates since the last
    // UI refresh notification.
    let mut unpublished = false;
    while !stop.load(Ordering::Acquire) {
        // Always service a request even when an earlier tick or observer ran
        // beyond its deadline. Budgeted draining alone can starve corrections.
        match requests.try_recv() {
            Ok(request) => service_request(
                &mut engine,
                &mut providers,
                &dispatch,
                &mut publisher,
                &mut events,
                request,
            ),
            Err(mpsc::TryRecvError::Disconnected) => return Ok(()),
            Err(mpsc::TryRecvError::Empty) => {}
        }
        let dirty = engine.tick(elapsed, &mut providers)?;
        events.capture(&engine);
        let sleep = cadence.after_tick(elapsed, &mut engine, dirty, |engine, effect| {
            if effect == CadenceEvent::RefreshUi {
                // The refresh reads current values when it runs. Skip the
                // subscriber wakeup when no presented value has changed.
                publisher.refresh(engine, &providers, std::mem::take(&mut unpublished));
            }
            dispatch.effect(engine, effect, None)
        })?;
        // Keep complete UI state current without sending a presentation
        // notification on every tick. Native output values use the separate
        // per-axis commit slots, rather than this complete-frame snapshot.
        unpublished |= publisher.tick(&engine);
        // A quiescent owner's further ticks only advance timers that no longer
        // affect values or effects. Sleep longer, but wake for the first request
        // and present that tick with no more elapsed time than the original
        // idle cadence could have accumulated.
        let idle = sleep == IDLE_SLEEP_MS && !unpublished && engine.is_quiescent();
        let deadline = began + Duration::from_millis(if idle { QUIESCENT_SLEEP_MS } else { sleep });
        while !stop.load(Ordering::Acquire) && Instant::now() < deadline {
            match requests.try_recv() {
                Ok(request) => {
                    service_request(
                        &mut engine,
                        &mut providers,
                        &dispatch,
                        &mut publisher,
                        &mut events,
                        request,
                    );
                    if idle {
                        break;
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => return Ok(()),
                Err(mpsc::TryRecvError::Empty) => {
                    thread::park_timeout(deadline.saturating_duration_since(Instant::now()))
                }
            }
        }
        let now = Instant::now();
        elapsed = now.duration_since(began).as_nanos() as f64 / 1_000_000_000.0;
        if idle {
            elapsed = elapsed.min(IDLE_SLEEP_MS as f64 / 1000.0);
        }
        // Stopwatch.Restart samples again after ElapsedTicks is converted.
        // Reusing the elapsed sample would include that gap in the next delta.
        began = Instant::now();
    }
    Ok(())
}

/// Publishes owner state to snapshot subscribers.
///
/// Every write refreshes an owner-side mirror of the per-tick fields with the
/// same comparison, so the mirror always equals the published per-tick state.
/// A tick that changes no presented value then skips the channel's write lock.
/// Only the unpresented auto-home timer can lag, until the next UI refresh or
/// request rewrites the complete state.
struct SnapshotPublisher {
    updates: watch::Sender<PlaybackSnapshot>,
    mirror: PlaybackSnapshot,
}

impl SnapshotPublisher {
    fn new(updates: watch::Sender<PlaybackSnapshot>) -> Self {
        let mirror = updates.borrow().clone();
        Self { updates, mirror }
    }

    /// The silent per-tick update. Reports whether a presented value changed.
    fn tick(&mut self, engine: &Engine) -> bool {
        if !self.mirror.update(engine, None) {
            return false;
        }
        let mut changed = false;
        self.updates.send_if_modified(|state| {
            changed = state.update(engine, None);
            false
        });
        changed
    }

    /// The UI refresh. Notifies subscribers when a presented value changed
    /// now or in an earlier silent tick (`pending`).
    fn refresh(&mut self, engine: &Engine, providers: &ProviderBank, pending: bool) {
        self.mirror.update(engine, None);
        self.updates.send_if_modified(|state| {
            let changed = state.update(engine, Some(providers));
            pending || changed
        });
    }

    /// A complete update with notification, after a request.
    fn modify(&mut self, engine: &Engine, providers: &ProviderBank) {
        self.mirror.update(engine, None);
        self.updates.send_modify(|state| {
            state.update(engine, Some(providers));
        });
    }
}
