//! Desktop ownership of the motion worker. The desktop consumes snapshots;
//! neither GPUI rendering nor MPV I/O executes inside the motion thread.

use std::{
    io,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

use rfp_adapters::{
    playback::{PlaybackClient, PlaybackDispatch, PlaybackOwner},
    plugin_host::PlaybackControl,
};
use rfp_core::{
    axis::AxisId,
    device::AxisDefinition,
    media::{MediaContext, ResourceInfo},
    playback::{CadenceEvent, Engine, ScriptChange, providers::ProviderBank},
    script::Resource,
    text::ClrString,
    time::TimeSpan,
};
use tokio::sync::{broadcast, mpsc};

#[derive(Debug)]
pub struct DesktopPlayback {
    pub(super) axes: Vec<(AxisId, AxisDefinition)>,
    pub(super) output_precision: u8,
    pub(super) device_recovery: bool,
    owner: Option<PlaybackOwner<io::Error>>,
    client: PlaybackClient<io::Error>,
    controls: Option<mpsc::UnboundedReceiver<SourceMessage>>,
    source: Arc<AtomicU64>,
    plugin_notifications: broadcast::Sender<PluginNotification>,
}

#[derive(Clone, Debug)]
pub(super) enum PluginNotification {
    Control {
        generation: u64,
        control: PlaybackControl,
    },
    Change {
        generation: Option<u64>,
        change: ScriptChange,
    },
    Search(Arc<ScriptSearch>),
}

#[derive(Debug)]
pub(super) struct ScriptSearch {
    pub generation: Option<u64>,
    pub media: Arc<ResourceInfo<MediaContext>>,
    pub scripts: Vec<(AxisId, Option<Arc<Resource>>)>,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum SourceControl {
    Path(ClrString),
    Seek(TimeSpan),
    PlayPause(bool),
    Speed(f64),
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct SourceMessage {
    pub generation: u64,
    pub item_revision: Option<u64>,
    pub control: SourceControl,
}

pub(super) fn path_text_or_empty(path: Option<ClrString>) -> String {
    path.map_or_else(String::new, |path| path.to_utf8_lossy().into_owned())
}

impl DesktopPlayback {
    pub fn start(settings: &super::DesktopSettings) -> Result<Self, Box<dyn std::error::Error>> {
        let (device, device_recovery) = settings.devices.active();
        let axes: Vec<_> = device
            .active_axes()?
            .into_iter()
            .map(|(id, axis)| (id, axis.clone()))
            .collect();
        let mut engine = Engine::new(axes.iter().map(|(id, axis)| (*id, axis.default_value)))?;
        engine.configure_sync(settings.sync.duration, settings.sync.filter())?;
        engine.global_offset = settings.global_offset;
        let has_axis = |id| axes.iter().any(|(axis, _)| *axis == id);
        for (id, settings) in &settings.motion {
            if let Some(axis) = engine.axis_mut(*id) {
                settings.apply(&mut axis.settings);
                axis.settings.link_axis = axis.settings.link_axis.filter(|id| has_axis(*id));
                axis.settings.smart_limit_input_axis = axis
                    .settings
                    .smart_limit_input_axis
                    .filter(|id| has_axis(*id));
                axis.settings.update_motion_provider_with_axis = axis
                    .settings
                    .update_motion_provider_with_axis
                    .filter(|id| has_axis(*id));
            }
        }
        for id in &settings.inverted_axes {
            if let Some(axis) = engine.axis_mut(*id) {
                axis.settings.invert_script = true;
            }
        }
        for (id, _) in &axes {
            if let Some(axis) = engine.axis(*id) {
                engine.validate_script_link(*id, axis.settings.link_axis)?;
            }
        }
        // Random.Shared.NextInt64 supplies independent nonnegative seeds in
        // the original. Replays supply recorded seeds directly to ProviderBank.
        let mut seeds = Vec::with_capacity(axes.len());
        for &(axis, _) in &axes {
            let seed = provider_seed(|| {
                let mut bytes = [0; 8];
                getrandom::fill(&mut bytes).map_err(|error| io::Error::other(error.to_string()))?;
                Ok(u64::from_ne_bytes(bytes))
            })?;
            seeds.push((axis, seed));
        }
        let mut providers = ProviderBank::new(seeds)?;
        for (&axis, motion) in &settings.motion {
            if let Some(provider) = providers.axis_mut(axis) {
                if let Some(configuration) = motion.provider_configuration {
                    provider.configure(configuration);
                }
                if let Some(path) = &motion.looping_motion_file {
                    provider.script.remember_source_file(Arc::new(path.clone()));
                }
                if let Some(points) = &motion.curve_points {
                    provider
                        .curve
                        .set_shared_points(Some(Arc::from(points.as_slice())));
                }
            }
        }
        let (sender, controls) = mpsc::unbounded_channel();
        let (plugin_notifications, _) = broadcast::channel(128);
        let source = Arc::new(AtomicU64::new(0));
        let owner = PlaybackOwner::start(
            engine,
            providers,
            DesktopDispatch {
                controls: sender,
                source: source.clone(),
                plugin_notifications: plugin_notifications.clone(),
            },
        )?;
        let client = owner.client();
        Ok(Self {
            axes,
            output_precision: u8::try_from(device.output_precision)?,
            device_recovery,
            owner: Some(owner),
            client,
            controls: Some(controls),
            source,
            plugin_notifications,
        })
    }

    pub(super) fn device_recovery(&self) -> bool {
        self.device_recovery
    }

    pub fn client(&self) -> PlaybackClient<io::Error> {
        self.client.clone()
    }

    pub(super) fn take_owner(&mut self) -> Option<PlaybackOwner<io::Error>> {
        self.owner.take()
    }

    pub(super) fn axes(&self) -> &[(AxisId, AxisDefinition)] {
        &self.axes
    }

    pub(super) fn axis_ids(&self) -> Vec<AxisId> {
        self.axes.iter().map(|(axis, _)| *axis).collect()
    }

    pub(super) fn output_precision(&self) -> u8 {
        self.output_precision
    }

    pub(super) fn take_controls(&mut self) -> Option<mpsc::UnboundedReceiver<SourceMessage>> {
        self.controls.take()
    }

    pub(super) fn plugin_notifications(&self) -> broadcast::Sender<PluginNotification> {
        self.plugin_notifications.clone()
    }

    /// Zero means disconnected. Bind a new nonzero generation only after the
    /// owner's reset barrier, so queued controls retain their original peer.
    pub(super) fn set_source(&self, generation: Option<u64>) {
        self.source
            .store(generation.unwrap_or(0), Ordering::Release);
    }
}

// Random.Shared.NextInt64 rejects its exclusive upper bound rather than
// folding it into another value and biasing that value's probability.
fn provider_seed(mut draw: impl FnMut() -> io::Result<u64>) -> io::Result<i64> {
    loop {
        let seed = (draw()? >> 1) as i64;
        if seed != i64::MAX {
            return Ok(seed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        ClrString, DesktopDispatch, PluginNotification, SourceControl, SourceMessage, provider_seed,
    };
    use rfp_adapters::playback::{PlaybackAction, PlaybackOwner};
    use rfp_core::{
        playback::{Engine, providers::ProviderBank},
        time::TimeSpan,
    };
    use std::sync::{Arc, atomic::AtomicU64};
    use tokio::sync::{broadcast, mpsc};

    #[tokio::test]
    async fn live_device_updates_publish_axis_membership_and_defaults()
    -> Result<(), Box<dyn std::error::Error>> {
        use super::DesktopPlayback;
        use crate::app::DesktopSettings;
        use rfp_core::axis::AxisId;
        let mut playback = DesktopPlayback::start(&DesktopSettings::default())?;
        let client = playback.client();
        let rotation: AxisId = "R0".parse()?;
        for axes in [
            vec![(rotation, 0.25)],
            vec![],
            vec![(AxisId::STROKE, 0.75), (rotation, 0.5)],
        ] {
            client
                .queue(PlaybackAction::ConfigureAxes(axes.clone()))?
                .wait()
                .await?;
            let snapshot = client.snapshot();
            assert_eq!(snapshot.axes.len(), axes.len());
            for (snapshot, (id, default)) in snapshot.axes.iter().zip(axes) {
                assert_eq!(snapshot.id, id);
                assert_eq!(snapshot.default_value, default);
            }
        }
        playback
            .take_owner()
            .ok_or("missing playback owner")?
            .shutdown()?;
        Ok(())
    }

    #[test]
    fn plugin_controls_follow_the_source_generation_at_dispatch() -> std::io::Result<()> {
        let (controls, mut incoming) = mpsc::unbounded_channel();
        let (plugin_notifications, mut notices) = broadcast::channel(2);
        let source = Arc::new(AtomicU64::new(5));
        let dispatch = DesktopDispatch {
            controls,
            source,
            plugin_notifications,
        };
        dispatch.send(SourceControl::PlayPause(true), Some(4), None)?;
        assert!(incoming.try_recv().is_err());
        assert!(notices.try_recv().is_err());

        dispatch.send(SourceControl::PlayPause(true), None, None)?;
        assert!(matches!(
            notices.try_recv(),
            Ok(PluginNotification::Control { generation: 5, .. })
        ));
        assert_eq!(
            incoming
                .try_recv()
                .map_err(std::io::Error::other)?
                .generation,
            5
        );
        Ok(())
    }

    #[test]
    fn seed_rejects_dotnet_exclusive_bound_and_preserves_native_entropy_errors()
    -> std::io::Result<()> {
        let mut draws = [u64::MAX - 1, u64::MAX, 6].into_iter();
        let mut calls = 0;
        let seed = provider_seed(|| {
            calls += 1;
            draws
                .next()
                .ok_or_else(|| std::io::Error::other("missing draw"))
        })?;
        assert_eq!(seed, 3);
        assert_eq!(calls, 3);
        let failure = provider_seed(|| Err(std::io::Error::from_raw_os_error(5)));
        assert_eq!(
            failure.err().and_then(|error| error.raw_os_error()),
            Some(5)
        );
        Ok(())
    }

    #[tokio::test]
    async fn media_controls_share_admission_order_without_changing_observed_playback()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut engine = Engine::new([])?;
        engine.media_duration = 30.0;
        let (sender, mut controls) = mpsc::unbounded_channel();
        let owner = PlaybackOwner::start(
            engine,
            ProviderBank::new([])?,
            DesktopDispatch {
                controls: sender,
                source: Arc::new(AtomicU64::new(17)),
                plugin_notifications: tokio::sync::broadcast::channel(1).0,
            },
        )?;
        let client = owner.client();
        let mut completions = Vec::new();
        let mut expected = Vec::new();
        for index in 0..64 {
            let playing = index % 2 == 0;
            if index % 8 == 0 {
                let path = ClrString::from(format!("/tmp/été {index}.mp4"));
                completions.push(client.queue(PlaybackAction::MediaPath(path.clone()))?);
                expected.push(SourceControl::Path(path));
            }
            completions.push(client.queue(PlaybackAction::SeekTime(15.0))?);
            expected.push(SourceControl::Seek(TimeSpan::from_ticks(150_000_000)));
            completions.push(client.queue(PlaybackAction::PlayPause(playing))?);
            expected.push(SourceControl::PlayPause(playing));
        }
        tokio::time::timeout(std::time::Duration::from_secs(2), async {
            for completion in completions {
                completion.wait().await?;
            }
            for expected in expected {
                assert_eq!(
                    controls.recv().await,
                    Some(SourceMessage {
                        generation: 17,
                        item_revision: None,
                        control: expected
                    })
                );
            }
            Ok::<_, Box<dyn std::error::Error>>(())
        })
        .await??;
        assert!(!client.snapshot().playing);
        owner.shutdown()?;
        Ok(())
    }

    #[tokio::test]
    async fn explicit_play_pause_publishes_only_changes_to_observed_state()
    -> Result<(), Box<dyn std::error::Error>> {
        use super::DesktopPlayback;
        use crate::app::DesktopSettings;
        use rfp_adapters::playback::MediaUpdate;

        let mut playback = DesktopPlayback::start(&DesktopSettings::default())?;
        playback.set_source(Some(3));
        let client = playback.client();
        let mut controls = playback.take_controls().ok_or("missing source controls")?;
        for action in [
            PlaybackAction::SetPlaying(false),
            PlaybackAction::SetPlaying(true),
            PlaybackAction::Media(MediaUpdate::Playing(true)),
            PlaybackAction::SetPlaying(true),
            PlaybackAction::SetPlaying(false),
        ] {
            client.queue(action)?.wait().await?;
        }
        for playing in [true, false] {
            assert_eq!(
                controls.try_recv()?,
                SourceMessage {
                    generation: 3,
                    item_revision: None,
                    control: SourceControl::PlayPause(playing),
                }
            );
        }
        assert!(matches!(
            controls.try_recv(),
            Err(mpsc::error::TryRecvError::Empty)
        ));
        assert!(client.snapshot().playing);
        playback
            .take_owner()
            .ok_or("missing playback owner")?
            .shutdown()?;
        Ok(())
    }

    #[tokio::test]
    async fn stale_source_transition_cannot_move_a_replacement_sources_axis()
    -> Result<(), Box<dyn std::error::Error>> {
        use super::DesktopPlayback;
        use crate::app::DesktopSettings;
        use rfp_adapters::playback::PlaybackError;
        use rfp_core::{axis::AxisId, playback::EngineError};

        let mut playback = DesktopPlayback::start(&DesktopSettings::default())?;
        playback.set_source(Some(2));
        let client = playback.client();
        let axis = AxisId::STROKE;
        let invalid = || PlaybackAction::AxisTransition {
            axis,
            target: 0.9,
            duration: f64::NAN,
            relative: false,
        };
        // The motion owner ignores the stale generation before validating it.
        // If the check is missing, the stale request deterministically errors.
        client.queue_for_source(invalid(), 1)?.wait().await?;
        assert!(matches!(
            client.queue_for_source(invalid(), 2)?.wait().await,
            Err(PlaybackError::Engine(EngineError::InvalidTransition(rejected))) if rejected == axis
        ));
        playback.take_owner().ok_or("missing owner")?.shutdown()?;
        Ok(())
    }

    #[tokio::test]
    async fn source_control_uses_the_reported_item_only_after_both_revision_checks()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut engine = Engine::new([])?;
        engine.media_duration = 30.0;
        engine.media_item_revision = Some(2);
        let (sender, mut controls) = mpsc::unbounded_channel();
        let owner = PlaybackOwner::start(
            engine,
            ProviderBank::new([])?,
            DesktopDispatch {
                controls: sender,
                source: Arc::new(AtomicU64::new(17)),
                plugin_notifications: tokio::sync::broadcast::channel(1).0,
            },
        )?;
        let client = owner.client();
        for (generation, revision) in [(17, 1), (16, 2)] {
            client
                .queue_for_item(PlaybackAction::SeekTime(15.0), generation, revision)?
                .wait()
                .await?;
            assert!(controls.try_recv().is_err());
        }
        client
            .queue_for_item(PlaybackAction::SeekTime(15.0), 17, 2)?
            .wait()
            .await?;
        assert_eq!(
            controls.try_recv()?,
            SourceMessage {
                generation: 17,
                item_revision: Some(2),
                control: SourceControl::Seek(TimeSpan::from_ticks(150_000_000)),
            }
        );
        owner.shutdown()?;
        Ok(())
    }

    #[tokio::test]
    async fn source_admission_context_cannot_be_retagged_by_a_later_connection()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut engine = Engine::new([])?;
        engine.media_duration = 30.0;
        let source = Arc::new(AtomicU64::new(18));
        let (sender, mut controls) = mpsc::unbounded_channel();
        let owner = PlaybackOwner::start(
            engine,
            ProviderBank::new([])?,
            DesktopDispatch {
                controls: sender,
                source: source.clone(),
                plugin_notifications: tokio::sync::broadcast::channel(1).0,
            },
        )?;
        let client = owner.client();
        for generation in [0, 17, 18] {
            client
                .queue_for_source(PlaybackAction::SeekTime(15.0), generation)?
                .wait()
                .await?;
            client
                .queue_for_source(PlaybackAction::PlayPause(true), generation)?
                .wait()
                .await?;
        }
        for control in [
            SourceControl::Seek(TimeSpan::from_ticks(150_000_000)),
            SourceControl::PlayPause(true),
        ] {
            assert_eq!(
                controls.try_recv()?,
                SourceMessage {
                    generation: 18,
                    item_revision: None,
                    control
                }
            );
        }
        assert!(matches!(
            controls.try_recv(),
            Err(mpsc::error::TryRecvError::Empty)
        ));
        source.store(0, std::sync::atomic::Ordering::Release);
        client.queue(PlaybackAction::SeekTime(15.0))?.wait().await?;
        assert!(matches!(
            controls.try_recv(),
            Err(mpsc::error::TryRecvError::Empty)
        ));
        owner.shutdown()?;
        Ok(())
    }
}

#[derive(Debug)]
struct DesktopDispatch {
    controls: mpsc::UnboundedSender<SourceMessage>,
    source: Arc<AtomicU64>,
    plugin_notifications: broadcast::Sender<PluginNotification>,
}

impl DesktopDispatch {
    fn send(
        &self,
        control: SourceControl,
        source_generation: Option<u64>,
        item_revision: Option<u64>,
    ) -> io::Result<()> {
        let active = self.source.load(Ordering::Acquire);
        let generation = source_generation.unwrap_or(active);
        if generation != active {
            return Ok(());
        }
        let plugin_control = match &control {
            SourceControl::PlayPause(playing) => Some(PlaybackControl::Play(*playing)),
            SourceControl::Seek(position) => Some(PlaybackControl::Seek(*position)),
            SourceControl::Speed(speed) => Some(PlaybackControl::Speed(*speed)),
            SourceControl::Path(_) => None,
        };
        if let Some(control) = plugin_control {
            let _ = self.plugin_notifications.send(PluginNotification::Control {
                generation,
                control,
            });
        }
        if generation != 0 {
            self.controls
                .send(SourceMessage {
                    generation,
                    item_revision,
                    control,
                })
                .map_err(io::Error::other)?;
        }
        Ok(())
    }
}

impl PlaybackDispatch for DesktopDispatch {
    type Error = io::Error;

    fn script_changed(&self, engine: &mut Engine, change: ScriptChange) -> io::Result<()> {
        self.script_changed_for_source(engine, change, None)
    }

    fn script_changed_for_source(
        &self,
        _: &mut Engine,
        change: ScriptChange,
        source_generation: Option<u64>,
    ) -> io::Result<()> {
        let generation =
            Some(source_generation.unwrap_or_else(|| self.source.load(Ordering::Acquire)));
        let _ = self
            .plugin_notifications
            .send(PluginNotification::Change { generation, change });
        Ok(())
    }

    fn reload_scripts(&self, _: &mut Engine) -> io::Result<()> {
        // Desktop media updates leave repository dispatch disabled until the
        // configured native reader/culture adapters are connected.
        Ok(())
    }

    fn duration_changed(&self, _: &mut Engine) -> io::Result<()> {
        Ok(())
    }

    fn source_is_current(&self, generation: u64) -> bool {
        generation != 0 && self.source.load(Ordering::Acquire) == generation
    }

    fn play_pause(
        &self,
        engine: &mut Engine,
        should_be_playing: bool,
        source_generation: Option<u64>,
    ) -> io::Result<()> {
        self.send(
            SourceControl::PlayPause(should_be_playing),
            source_generation,
            engine.media_item_revision,
        )
    }

    fn change_path(&self, path: ClrString, source_generation: Option<u64>) -> io::Result<()> {
        self.send(SourceControl::Path(path), source_generation, None)
    }

    fn change_speed(
        &self,
        engine: &mut Engine,
        speed: f64,
        source_generation: Option<u64>,
    ) -> io::Result<()> {
        self.send(
            SourceControl::Speed(speed),
            source_generation,
            engine.media_item_revision,
        )
    }

    fn effect(
        &self,
        engine: &mut Engine,
        effect: CadenceEvent,
        source_generation: Option<u64>,
    ) -> io::Result<()> {
        if let CadenceEvent::Seek(time) = effect {
            self.send(
                SourceControl::Seek(time),
                source_generation,
                engine.media_item_revision,
            )?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod shutdown_tests {
    use super::DesktopPlayback;
    use crate::app::{DesktopSettings, SavedDesktop};
    use rfp_adapters::playback::{PlaybackAction, PlaybackStatus};
    use rfp_core::{axis::AxisId, playback::AxisControl};

    #[test]
    fn close_drains_accepted_settings_and_saves_the_final_owner_state()
    -> Result<(), Box<dyn std::error::Error>> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let mut playback = DesktopPlayback::start(&DesktopSettings::default())?;
        let client = playback.client();
        for _ in 0..53 {
            drop(client.queue(PlaybackAction::ToggleAxisInvert(AxisId::STROKE))?);
        }
        for control in [
            AxisControl::SpeedLimitEnabled(true),
            AxisControl::SpeedLimitUnitsPerSecond(0.025),
            AxisControl::AutoHomeDelay(0.5),
            AxisControl::AutoHomeDuration(1.25),
            AxisControl::AutoHomeTarget(0.6123456789),
        ] {
            drop(client.queue(PlaybackAction::AxisControl {
                axis: AxisId::STROKE,
                control,
            })?);
        }
        let saved = SavedDesktop {
            serial_discovery: None,
            settings: DesktopSettings::default(),
            outputs: Default::default(),
            playback: playback.take_owner(),
            media: None,
            pending_media_shutdown: None,
            closing_internal_modes: Vec::new(),
            #[cfg(unix)]
            pending_web: None,
            vlc_passwords: Vec::new(),
            handy_keys: Vec::new(),
            shortcut_keys: Default::default(),
            server_keys: Default::default(),
            stash_key: None,
            plugins: Default::default(),
        };
        let settings = saved.finish(&runtime)?.settings;
        assert_eq!(settings.inverted_axes, [AxisId::STROKE]);
        let motion = &settings.motion[&AxisId::STROKE];
        assert!(motion.speed_limit_enabled);
        assert_eq!(motion.speed_limit, 0.025);
        assert_eq!(motion.home_delay, 0.5);
        assert_eq!(motion.home_duration, 1.25);
        assert_eq!(motion.home_target, 0.6123456789);
        settings.validate()?;
        let restored = DesktopPlayback::start(&settings)?;
        let snapshot = restored.client().snapshot();
        let axis = snapshot.axis(AxisId::STROKE).ok_or("missing restored L0")?;
        assert!(axis.settings.speed_limit_enabled);
        assert_eq!(axis.settings.speed_limit_units_per_second, 0.025);
        assert_eq!(axis.settings.auto_home_target, 0.6123456789);
        assert!(matches!(client.status(), PlaybackStatus::Stopped));
        Ok(())
    }
}
