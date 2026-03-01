use std::{collections::VecDeque, io, sync::Arc, time::Duration};

use rfp_core::keyframes::Keyframes;
use serde::Serialize;
use tokio::{
    sync::watch,
    time::{Instant, MissedTickBehavior, interval},
};
use tokio_util::sync::CancellationToken;
use url::Url;

use crate::{
    catalog::{CatalogReceiver, ScriptCatalog},
    playback::{PlaybackClient, PlaybackSnapshot, PlaybackStatus},
};

use super::{Api, Feedback, HandyError, MotionSettings, cleanup, clock::Clock};

mod bundle;
mod render;

use bundle::{BundleScene, layout};
use render::{Action, Shape, milliseconds, render};

const POLL: Duration = Duration::from_millis(100);
const SYNC_FIRST: Duration = Duration::from_secs(2);
const SYNC_LATER: Duration = Duration::from_secs(10);
/// Uploaded scripts remembered by content, so a script that returns is set
/// up again without another upload.
const UPLOAD_CACHE: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Transform {
    pub(super) default: f64,
    pub(super) scale: f64,
    pub(super) invert: bool,
}

impl Transform {
    pub(super) fn from_axis(axis: &crate::playback::PlaybackAxis) -> Self {
        Self {
            default: axis.default_value,
            scale: axis.settings.script_scale,
            invert: axis.settings.invert_script,
        }
    }

    pub(super) fn apply(self, value: f64) -> f64 {
        let value =
            (self.default + (value.clamp(0.0, 1.0) - self.default) * self.scale).clamp(0.0, 1.0);
        if self.invert { 1.0 - value } else { value }
    }
}

fn export(actions: &[Action]) -> Result<Vec<u8>, HandyError> {
    #[derive(Serialize)]
    struct Script<'a> {
        actions: &'a [Action],
    }

    serde_json::to_vec(&Script { actions }).map_err(|_| HandyError::ScriptFormat)
}

#[derive(Clone, Copy)]
struct Reading {
    position: f64,
    rate: f64,
    time: Instant,
    playing: bool,
}

impl Reading {
    fn discontinuity(self, previous: Reading) -> bool {
        if self.rate != previous.rate {
            return true;
        }
        let expected =
            previous.position + (self.time - previous.time).as_secs_f64() * previous.rate;
        previous.playing && (self.position - expected).abs() > 0.45
    }
}

pub(super) async fn run(
    api: &Api,
    playback: PlaybackClient<io::Error>,
    configuration: watch::Receiver<MotionSettings>,
    catalog: CatalogReceiver,
    report: &watch::Sender<Feedback>,
    stop: &CancellationToken,
) -> Result<(), HandyError> {
    let mut device = Player::new(api, catalog);
    report.send_modify(|state| state.connected = true);
    let result = device.follow(playback, configuration, report, stop).await;
    cleanup(result, device.retire().await)
}

struct Pulse {
    next: Instant,
    first: bool,
}

/// What the device has loaded.
enum Loaded {
    Single,
    /// A catalog's scenes laid out in one script.
    Bundle {
        catalog: Arc<ScriptCatalog>,
        /// Each scene's rendered actions, to recognize it when it plays.
        scenes: Vec<Option<Arc<[Action]>>>,
        offsets: Vec<Option<u64>>,
    },
}

struct Device {
    loaded: Loaded,
    shape: Shape,
    axis: rfp_core::axis::AxisId,
}

impl Device {
    fn offset_of(&self, actions: &[Action]) -> Option<u64> {
        let Loaded::Bundle {
            scenes, offsets, ..
        } = &self.loaded
        else {
            return None;
        };
        scenes
            .iter()
            .zip(offsets)
            .find_map(|(scene, offset)| (scene.as_deref() == Some(actions)).then_some(*offset)?)
    }

    fn holds_catalog(&self, catalog: &Arc<ScriptCatalog>) -> bool {
        matches!(&self.loaded, Loaded::Bundle { catalog: loaded, .. } if Arc::ptr_eq(loaded, catalog))
    }
}

/// The script playing now and where it starts in the loaded script.
struct Current {
    keyframes: Arc<Keyframes>,
    shape: Shape,
    offset: u64,
}

#[derive(Default)]
struct Uploads {
    entries: VecDeque<(Arc<[u8]>, Url)>,
}

impl Uploads {
    fn get(&self, script: &[u8]) -> Option<Url> {
        self.entries
            .iter()
            .find(|(bytes, _)| **bytes == *script)
            .map(|(_, url)| url.clone())
    }

    fn insert(&mut self, script: Arc<[u8]>, url: Url) {
        self.forget(&script);
        if self.entries.len() == UPLOAD_CACHE {
            self.entries.pop_front();
        }
        self.entries.push_back((script, url));
    }

    fn forget(&mut self, script: &[u8]) {
        self.entries.retain(|(bytes, _)| **bytes != *script);
    }
}

struct Player<'a> {
    api: &'a Api,
    catalog: CatalogReceiver,
    uploads: Uploads,
    /// Whether the device may hold an HSSP script that must be stopped.
    prepared: bool,
    device: Option<Device>,
    /// A catalog that was prepared or found unusable, with the shape tried.
    attempted: Option<(Arc<ScriptCatalog>, Shape)>,
    current: Option<Current>,
    pulse: Option<Pulse>,
    previous: Option<Reading>,
}

impl<'a> Player<'a> {
    fn new(api: &'a Api, catalog: CatalogReceiver) -> Self {
        Self {
            api,
            catalog,
            uploads: Uploads::default(),
            prepared: false,
            device: None,
            attempted: None,
            current: None,
            pulse: None,
            previous: None,
        }
    }

    async fn retire(&mut self) -> Result<(), HandyError> {
        self.current = None;
        self.device = None;
        self.pulse = None;
        self.previous = None;
        if self.prepared {
            self.prepared = false;
            let stopped = self.api.hssp_stop().await;
            let idle = self.api.idle().await;
            cleanup(stopped, idle)?;
        }
        Ok(())
    }

    /// Stops motion while keeping the loaded script for later plays.
    async fn halt(&mut self) -> Result<bool, HandyError> {
        self.previous = None;
        if self.pulse.take().is_some() {
            self.api.hssp_stop().await?;
            return Ok(true);
        }
        Ok(false)
    }

    async fn follow(
        &mut self,
        playback: PlaybackClient<io::Error>,
        mut configuration: watch::Receiver<MotionSettings>,
        report: &watch::Sender<Feedback>,
        stop: &CancellationToken,
    ) -> Result<(), HandyError> {
        let mut cadence = interval(POLL);
        cadence.set_missed_tick_behavior(MissedTickBehavior::Skip);
        let mut clock = None;
        loop {
            tokio::select! {
                biased;
                () = stop.cancelled() => return Ok(()),
                changed = configuration.changed() => {
                    if changed.is_err() {
                        return Ok(());
                    }
                },
                _ = cadence.tick() => {},
            }
            if !matches!(playback.status(), PlaybackStatus::Running) {
                return Err(HandyError::Playback);
            }
            let settings = *configuration.borrow_and_update();
            let snapshot = playback.snapshot();
            let axis = snapshot
                .axis(settings.axis)
                .filter(|axis| settings.range.enabled && !axis.settings.bypass_script);
            if axis.is_some_and(|axis| axis.settings.smart_limit_input_axis.is_some()) {
                return Err(HandyError::UnsupportedMotionPolicy);
            }
            let Some(axis) = axis else {
                if self.device.is_some() || self.prepared {
                    self.retire().await?;
                    report.send_modify(|state| state.commands += 1);
                }
                continue;
            };
            let shape = Shape {
                range: settings.range,
                transform: Transform::from_axis(axis),
                interpolation: axis.settings.interpolation,
                speed_limit: axis
                    .settings
                    .speed_limit_enabled
                    .then_some(axis.settings.speed_limit_units_per_second),
            };
            let script = axis
                .script
                .as_deref()
                .and_then(|script| script.keyframes.as_ref())
                .filter(|keyframes| keyframes.len() >= 2)
                .cloned();
            let Some(keyframes) = script else {
                self.current = None;
                if self.halt().await? {
                    report.send_modify(|state| state.commands += 1);
                }
                // Load the catalog's scenes while nothing plays, so the
                // first scene starts without an upload.
                if self
                    .prepare_catalog(settings.axis, shape, None, stop)
                    .await?
                {
                    report.send_modify(|state| state.commands += 1);
                }
                continue;
            };
            let unchanged = self.current.as_ref().is_some_and(|current| {
                Arc::ptr_eq(&current.keyframes, &keyframes) && current.shape == shape
            }) && self
                .device
                .as_ref()
                .is_some_and(|device| device.axis == settings.axis);
            if !unchanged {
                // The next play request replaces any motion, so switching
                // between scenes of a loaded bundle needs no stop.
                self.current = None;
                self.pulse = None;
                self.previous = None;
                let selected = tokio::select! {
                    biased;
                    () = stop.cancelled() => return Ok(()),
                    _ = configuration.changed() => continue,
                    selected = self.select(settings.axis, shape, &keyframes, stop) => selected?,
                };
                let Some(offset) = selected else {
                    continue;
                };
                let fresh = playback.snapshot();
                if stop.is_cancelled()
                    || configuration.has_changed().unwrap_or(true)
                    || !same_selected_script(&fresh, settings, &keyframes, shape)
                {
                    continue;
                }
                self.current = Some(Current {
                    keyframes,
                    shape,
                    offset,
                });
                report.send_modify(|state| state.commands += 1);
                // A fresh sample avoids arming playback with an old media
                // position after an upload or backend setup request.
                continue;
            }

            let Some(offset) = self.current.as_ref().map(|current| current.offset) else {
                continue;
            };
            let current = Reading {
                position: snapshot.position - snapshot.global_offset - axis.settings.offset,
                rate: snapshot.speed,
                time: Instant::now(),
                playing: snapshot.playing,
            };
            if clock.is_none() {
                clock = Some(tokio::select! {
                    biased;
                    () = stop.cancelled() => return Ok(()),
                    _ = configuration.changed() => continue,
                    estimate = Clock::sample(self.api) => estimate?,
                });
                continue;
            }
            if let Some(clock) = &clock
                && !configuration.has_changed().unwrap_or(true)
                && !stop.is_cancelled()
                && self.apply(current, offset, clock).await?
            {
                report.send_modify(|state| state.commands += 1);
            }
        }
    }

    /// Makes the device hold `keyframes` and returns where they start in
    /// the loaded script: in the loaded catalog bundle, in a new bundle of
    /// the published catalog, or uploaded alone.
    async fn select(
        &mut self,
        axis: rfp_core::axis::AxisId,
        shape: Shape,
        keyframes: &Keyframes,
        stop: &CancellationToken,
    ) -> Result<Option<u64>, HandyError> {
        let actions = render(keyframes, &shape)?;
        if let Some(device) = &self.device
            && device.axis == axis
            && device.shape == shape
            && let Some(offset) = device.offset_of(&actions)
        {
            return Ok(Some(offset));
        }
        if self
            .prepare_catalog(axis, shape, Some((keyframes, &actions)), stop)
            .await?
            && let Some(offset) = self
                .device
                .as_ref()
                .and_then(|device| device.offset_of(&actions))
        {
            return Ok(Some(offset));
        }
        let script = export(&actions)?;
        if !self.load(script.into(), stop).await? {
            return Ok(None);
        }
        self.device = Some(Device {
            loaded: Loaded::Single,
            shape,
            axis,
        });
        Ok(Some(0))
    }

    /// Bundles the published catalog's scenes for the axis script named
    /// like `playing`, or the main script when nothing plays, and loads the
    /// bundle. Returns whether a new bundle was loaded.
    async fn prepare_catalog(
        &mut self,
        axis: rfp_core::axis::AxisId,
        shape: Shape,
        playing: Option<(&Keyframes, &[Action])>,
        stop: &CancellationToken,
    ) -> Result<bool, HandyError> {
        let Some(catalog) = self.catalog.borrow().clone() else {
            return Ok(false);
        };
        if self.device.as_ref().is_some_and(|device| {
            device.holds_catalog(&catalog) && device.shape == shape && device.axis == axis
        }) {
            return Ok(false);
        }
        let tried = self.attempted.as_ref().is_some_and(|(tried, tried_shape)| {
            Arc::ptr_eq(tried, &catalog) && *tried_shape == shape
        });
        let key = match playing {
            Some((keyframes, actions)) => catalog_key(&catalog, keyframes, actions, &shape),
            None if tried => None,
            None => Some(Arc::from("")),
        };
        let Some(key) = key else {
            return Ok(false);
        };
        self.attempted = Some((catalog.clone(), shape));
        let scenes: Vec<Option<Arc<[Action]>>> = catalog
            .scenes
            .iter()
            .map(|scene| {
                scene
                    .scripts
                    .iter()
                    .find(|(name, _)| *name == key)
                    .and_then(|(_, keyframes)| render(keyframes, &shape).ok())
                    .map(Arc::from)
            })
            .collect();
        let layout_scenes: Vec<_> = scenes
            .iter()
            .zip(&catalog.scenes)
            .map(|(actions, scene)| BundleScene {
                actions: actions.as_deref(),
                duration_ms: milliseconds(scene.duration).unwrap_or(0),
                looped: scene.looped,
            })
            .collect();
        let bundle = layout(&layout_scenes);
        if bundle.offsets.iter().all(Option::is_none) || bundle.actions.len() < 2 {
            return Ok(false);
        }
        let Ok(script) = export(&bundle.actions) else {
            return Ok(false);
        };
        match self.load(script.into(), stop).await {
            Ok(true) => {}
            Ok(false) => return Ok(false),
            // Too large for the hosting service: scenes upload one by one.
            Err(HandyError::ScriptFormat) => return Ok(false),
            Err(error) => return Err(error),
        }
        self.device = Some(Device {
            loaded: Loaded::Bundle {
                catalog,
                scenes,
                offsets: bundle.offsets,
            },
            shape,
            axis,
        });
        Ok(true)
    }

    /// Uploads `script` unless it was uploaded before, and sets the device
    /// up with it. Returns false when cancelled.
    async fn load(
        &mut self,
        script: Arc<[u8]>,
        stop: &CancellationToken,
    ) -> Result<bool, HandyError> {
        self.device = None;
        self.pulse = None;
        self.previous = None;
        if self.prepared {
            self.api.hssp_stop().await?;
        }
        if let Some(url) = self.uploads.get(&script) {
            self.prepared = true;
            match self.api.hssp_setup(&url).await {
                Ok(()) => return Ok(true),
                // The hosted copy may have expired. Upload it again.
                Err(HandyError::Device(_)) => self.uploads.forget(&script),
                Err(error) => return Err(error),
            }
        }
        let hosted = tokio::select! {
            biased;
            () = stop.cancelled() => return Ok(false),
            hosted = self.api.upload_script(&script) => hosted?,
        };
        self.prepared = true;
        self.api.hssp_setup(&hosted).await?;
        self.uploads.insert(script, hosted);
        Ok(true)
    }

    async fn apply(
        &mut self,
        reading: Reading,
        offset: u64,
        clock: &Clock,
    ) -> Result<bool, HandyError> {
        let previous = self.previous.replace(reading);
        // A bundle's scene may start slightly before its offset.
        let position = milliseconds(offset as f64 / 1000.0 + reading.position);
        if let Some(position) = position.filter(|_| reading.playing) {
            let clock_time = clock.at(reading.time);
            if self.pulse.is_none()
                || previous.is_some_and(|previous| reading.discontinuity(previous))
            {
                self.api
                    .hssp_play(position, clock_time, reading.rate)
                    .await?;
                self.pulse = Some(Pulse {
                    next: reading.time + SYNC_FIRST,
                    first: true,
                });
                return Ok(true);
            }
            if let Some(pulse) = &mut self.pulse
                && reading.time >= pulse.next
            {
                self.api
                    .hssp_sync(position, clock_time, if pulse.first { 0.9 } else { 0.5 })
                    .await?;
                pulse.next = reading.time + SYNC_LATER;
                pulse.first = false;
                return Ok(true);
            }
        } else if self.pulse.take().is_some() {
            self.api.hssp_pause().await?;
            return Ok(true);
        }
        Ok(false)
    }
}

/// The name of the catalog script that renders like the playing one.
fn catalog_key(
    catalog: &ScriptCatalog,
    keyframes: &Keyframes,
    actions: &[Action],
    shape: &Shape,
) -> Option<Arc<str>> {
    catalog.scenes.iter().find_map(|scene| {
        scene.scripts.iter().find_map(|(name, candidate)| {
            // Only scripts of the same length can render alike.
            (candidate.len() == keyframes.len()
                && (**candidate == *keyframes
                    || render(candidate, shape).is_ok_and(|rendered| rendered == actions)))
            .then(|| name.clone())
        })
    })
}

fn same_selected_script(
    playback: &PlaybackSnapshot,
    settings: MotionSettings,
    keyframes: &Arc<Keyframes>,
    shape: Shape,
) -> bool {
    playback
        .axis(settings.axis)
        .filter(|axis| {
            !axis.settings.bypass_script
                && axis.settings.smart_limit_input_axis.is_none()
                && Transform::from_axis(axis) == shape.transform
                && axis.settings.interpolation == shape.interpolation
                && axis
                    .settings
                    .speed_limit_enabled
                    .then_some(axis.settings.speed_limit_units_per_second)
                    .map(f64::to_bits)
                    == shape.speed_limit.map(f64::to_bits)
        })
        .and_then(|axis| axis.script.as_deref())
        .and_then(|script| script.keyframes.as_ref())
        .is_some_and(|current| Arc::ptr_eq(current, keyframes))
}

#[cfg(test)]
mod tests;
