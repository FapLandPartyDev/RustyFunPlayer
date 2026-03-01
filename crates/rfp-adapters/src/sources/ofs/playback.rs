//! Route OFS project events through the shared script reader and playback owner.

use std::{
    collections::HashMap,
    io,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
};

use rfp_core::{
    axis::AxisId,
    device::{self, AxisDefinition},
    keyframes::{Keyframe, Keyframes},
    media::path::PathFlavor,
    script::{
        Origin, Resource, Script, extensions::ExtensionCache, matching::NameMatcher, read_funscript,
    },
    text::ClrString,
};
use serde_json::{Map, Value};

use super::OfsEvent;
use crate::{
    playback::{MediaUpdate, PlaybackAction},
    sources::media::resolve_resource,
};

#[derive(Debug)]
pub struct OfsPlayback {
    origin: ClrString,
    enabled: Vec<AxisId>,
    axes: Vec<(AxisId, Vec<Option<ClrString>>)>,
    extensions: Arc<[ClrString]>,
    /// The last script under each name, which `funscript_append` extends.
    live: Mutex<HashMap<String, Arc<Resource>>>,
    /// The last reported media position in seconds, as `f64` bits, behind
    /// which long live scripts drop their actions.
    position: AtomicU64,
    playhound_live: AtomicBool,
}

impl OfsPlayback {
    pub fn new<'a>(
        endpoint: &str,
        axes: impl IntoIterator<Item = (AxisId, &'a AxisDefinition)>,
    ) -> Self {
        let (enabled, axes) = axes
            .into_iter()
            .map(|(axis, definition)| {
                let aliases = definition
                    .funscript_names
                    .iter()
                    .flatten()
                    .map(|alias| alias.as_deref().map(ClrString::from))
                    .collect::<Vec<_>>();
                (axis, (axis, aliases))
            })
            .unzip::<_, _, Vec<_>, Vec<_>>();
        let all_aliases = device::presets()
            .into_iter()
            .flat_map(|device| device.axes.into_iter().flatten().flatten())
            .flat_map(|axis| axis.funscript_names.into_iter().flatten())
            .map(|alias| alias.map(ClrString::from))
            .chain(axes.iter().flat_map(|(_, aliases)| aliases.iter().cloned()))
            .collect::<Vec<_>>();
        let extensions = ExtensionCache::default()
            .get_or_init(all_aliases.iter().map(Option::as_ref), |left, right| {
                left.utf16_units().cmp(right.utf16_units())
            });
        Self {
            origin: endpoint.into(),
            enabled,
            axes,
            extensions,
            live: Mutex::default(),
            position: AtomicU64::new(0.0_f64.to_bits()),
            playhound_live: AtomicBool::new(false),
        }
    }

    /// Path events query the native filesystem. Call from the source's I/O
    /// executor, in delivery order, before enqueuing the corresponding action.
    pub fn action(&self, event: OfsEvent, force_seek: bool) -> io::Result<Option<PlaybackAction>> {
        let update = match event {
            OfsEvent::Reset => {
                self.live().clear();
                self.playhound_live.store(false, Ordering::Relaxed);
                MediaUpdate::Reset
            }
            OfsEvent::Path(path) => {
                // PlayHound uses this synthetic path only for generated motion.
                // Plain OFS sends the growing script as complete snapshots.
                self.playhound_live
                    .store(path == "playhound", Ordering::Relaxed);
                MediaUpdate::Resource {
                    resource: resolve_resource(path.into(), &[], |_| PathFlavor::native())?,
                    reload_scripts: false,
                    item_revision: None,
                }
            }
            OfsEvent::Playing(playing) => MediaUpdate::Playing(playing),
            OfsEvent::Duration(time) => MediaUpdate::Duration(time),
            OfsEvent::Position(time) => {
                self.position
                    .store(time.seconds().to_bits(), Ordering::Relaxed);
                MediaUpdate::Position { time, force_seek }
            }
            OfsEvent::Speed(speed) => MediaUpdate::Speed(speed),
            OfsEvent::Script { name, contents } => return self.scripts(name, Some(contents)),
            OfsEvent::RemoveScript { name } => return self.scripts(name, None),
            OfsEvent::AppendScript { name, actions } => return self.append(name, actions),
            // The desktop owner handles the native extension itself.
            OfsEvent::Peer(_) | OfsEvent::SetRange(_) | OfsEvent::ScriptSource(_) => {
                return Ok(None);
            }
        };
        Ok(Some(PlaybackAction::Media(update)))
    }

    fn live(&self) -> std::sync::MutexGuard<'_, HashMap<String, Arc<Resource>>> {
        self.live.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn targets(&self, name: &ClrString) -> io::Result<Vec<AxisId>> {
        NameMatcher::new(&self.extensions, PathFlavor::native())
            .axes_for_script_name(
                self.axes
                    .iter()
                    .map(|(axis, aliases)| (*axis, aliases.as_slice())),
                Some(name),
            )
            .map_err(io::Error::other)
    }

    fn scripts(
        &self,
        name: String,
        contents: Option<Map<String, Value>>,
    ) -> io::Result<Option<PlaybackAction>> {
        let key = name.clone();
        let name = ClrString::from(name);
        let targets = self.targets(&name)?;
        if targets.is_empty() {
            return Ok(None);
        }
        let resource = match contents {
            Some(contents) => {
                let text = serde_json::to_string(&contents)?;
                let Ok(script) = read_funscript(&text, &self.enabled) else {
                    return Ok(None);
                };
                // OFS streaming supplies one resource under a script title.
                // A multi-axis object has no single Resource in the original.
                match script.with_origin(Origin {
                    name: Some(name),
                    source: Some(self.origin.clone()),
                }) {
                    Script::Single(resource) => Some(Arc::new(resource)),
                    Script::Multi { .. } => None,
                }
            }
            None => None,
        };
        match &resource {
            Some(resource) => self.live().insert(key, resource.clone()),
            None => self.live().remove(&key),
        };
        if self.playhound_live.load(Ordering::Relaxed)
            && let Some(script) = resource
        {
            return Ok(Some(PlaybackAction::ExtendScripts(
                targets
                    .into_iter()
                    .map(|axis| (axis, script.clone()))
                    .collect(),
            )));
        }
        let assignments = targets
            .into_iter()
            .map(|axis| (axis, resource.clone()))
            .collect();
        Ok(Some(PlaybackAction::ChangeScripts(assignments)))
    }

    /// Extends the live script `name` with `actions`, or starts it with them.
    /// Actions not later than the script's last one are ignored. Once the
    /// script is long, actions well behind the media position are dropped in
    /// batches, so a script that streams for hours keeps a bounded size.
    fn append(&self, name: String, actions: Vec<Keyframe>) -> io::Result<Option<PlaybackAction>> {
        let script_name = ClrString::from(name.as_str());
        let targets = self.targets(&script_name)?;
        if targets.is_empty() {
            return Ok(None);
        }
        let mut live = self.live();
        let previous = live.get(&name);
        let frames = previous
            .and_then(|script| script.keyframes.as_deref())
            .map_or(&[][..], |frames| &frames[..]);
        let after = frames
            .last()
            .map_or(f64::NEG_INFINITY, |last| last.position);
        let fresh = actions.partition_point(|frame| frame.position <= after);
        if fresh == actions.len() {
            return Ok(None);
        }
        let position = f64::from_bits(self.position.load(Ordering::Relaxed));
        let dropped = if frames.len() + actions.len() - fresh > LIVE_TRIM_LENGTH {
            // Keep the frame before the cut so the segment across it stays.
            frames
                .partition_point(|frame| frame.position < position - LIVE_TRIM_BEHIND)
                .saturating_sub(1)
        } else {
            0
        };
        let dropped = if dropped >= LIVE_TRIM_BATCH {
            dropped
        } else {
            0
        };
        let mut extended = Vec::with_capacity(frames.len() - dropped + actions.len() - fresh);
        extended.extend_from_slice(&frames[dropped..]);
        extended.extend_from_slice(&actions[fresh..]);
        let keyframes = Some(Arc::new(Keyframes::from_frames(extended)));
        let resource = Arc::new(match previous {
            Some(previous) => Resource {
                keyframes,
                ..Resource::clone(previous)
            },
            None => Resource {
                origin: Origin {
                    name: Some(script_name),
                    source: Some(self.origin.clone()),
                },
                keyframes,
                ..Resource::default()
            },
        });
        live.insert(name, resource.clone());
        let assignments = targets
            .into_iter()
            .map(|axis| (axis, resource.clone()))
            .collect();
        Ok(Some(PlaybackAction::ExtendScripts(assignments)))
    }
}

/// A live script longer than this drops the actions well behind the media.
const LIVE_TRIM_LENGTH: usize = 20_000;
/// How far behind the media position, in seconds, a live script keeps actions.
const LIVE_TRIM_BEHIND: f64 = 60.0;
/// The fewest actions a trim drops, so trims stay rare.
const LIVE_TRIM_BATCH: usize = 1000;
