//! Serialized notifications and script changes. The engine owner supplies synchronization.

use std::sync::Arc;

use crate::{
    axis::AxisId,
    keyframes::Keyframes,
    media::{MediaContext, ResourceInfo},
    script::{Resource, Script},
};

use super::{Engine, EngineError, Join};
use crate::playback::{BEFORE_SCRIPT_INDEX, INVALID_INDEX, SyncFilter, SyncReason, UNDEFINED};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PositionUpdate {
    Initial,
    Seek,
    Correction,
}

#[derive(Clone, Debug)]
pub struct ScriptChange {
    pub revision: u64,
    pub axis: AxisId,
    pub script: Option<Arc<Resource>>,
    pub linked: bool,
}

#[derive(Clone, Copy, Debug)]
pub enum ScriptLinkChange {
    Target(Option<AxisId>),
    Priority(bool),
    TogglePriority,
}

#[derive(Debug, thiserror::Error)]
pub enum ScriptChangeError<E> {
    #[error(transparent)]
    Engine(#[from] EngineError),
    #[error("script change observer failed: {0}")]
    Observer(E),
}

impl Engine {
    /// Consume already-resolved metadata. Equal source/name pairs retain the old
    /// resource and context. Reload scheduling stays with the application owner.
    ///
    /// Observers and the reload callback may reenter the engine. As upstream,
    /// errors preserve partial state, including an active sync bypass.
    pub fn media_resource_changed<E, O>(
        &mut self,
        resource: Option<Arc<ResourceInfo<MediaContext>>>,
        reload_scripts: bool,
        observer: &mut O,
        reload: &mut impl FnMut(&mut Self, &mut O) -> Result<(), ScriptChangeError<E>>,
    ) -> Result<bool, ScriptChangeError<E>>
    where
        O: FnMut(&mut Self, ScriptChange) -> Result<(), E>,
    {
        if self.media_resource == resource {
            return Ok(false);
        }
        self.media_resource = resource;
        if self.sync.on_media_resource_changed {
            self.reset_sync_for(SyncReason::MediaResourceChanged, None)?;
        }
        self.sync_bypass = true;
        self.reset_axes(observer)?;
        if reload_scripts && !self.axes.is_empty() {
            // ReloadAxes resets sync before dispatching the repository search.
            // A recursive observer may already have cleared the outer bypass.
            self.reset_sync_for(SyncReason::ScriptReload, None)?;
            reload(self, observer)?;
        }
        if self.media_resource.is_none() {
            self.invalidate_media_state();
        }
        self.invalidate_axis_indices();
        self.sync_bypass = false;
        Ok(true)
    }

    pub fn clear_media_duration(&mut self) {
        self.media_duration = UNDEFINED;
        self.media_loop.clear();
    }

    pub fn media_reset<E>(
        &mut self,
        observer: &mut impl FnMut(&mut Self, ScriptChange) -> Result<(), E>,
    ) -> Result<bool, ScriptChangeError<E>> {
        if self.media_resource.is_none() {
            return Ok(false);
        }
        if self.sync.on_media_resource_changed {
            self.reset_sync_for(SyncReason::MediaResourceChanged, None)?;
        }
        self.sync_bypass = true;
        self.reset_axes(observer)?;
        self.invalidate_media_state();
        self.invalidate_axis_indices();
        self.sync_bypass = false;
        Ok(true)
    }

    fn reset_axes<E>(
        &mut self,
        observer: &mut impl FnMut(&mut Self, ScriptChange) -> Result<(), E>,
    ) -> Result<(), ScriptChangeError<E>> {
        for index in 0..self.axes.len() {
            self.set_script(self.axes[index].id, None, observer)?;
        }
        Ok(())
    }

    fn invalidate_axis_indices(&mut self) {
        for axis in &mut self.axes {
            axis.state.index = INVALID_INDEX;
        }
    }

    /// Plays the media source as scenes, as EDI does: a new scene, seek or
    /// resume moves each axis from where it is to the scene's next point,
    /// and media events no longer synchronize.
    pub fn set_scene_joins(&mut self, enabled: bool) {
        self.scene_joins = enabled;
        if !enabled {
            for axis in &mut self.axes {
                axis.join = Join::None;
            }
        }
    }

    fn join_scene(&mut self, axes: Option<&[AxisId]>) -> Result<(), EngineError> {
        if let Some(axes) = axes {
            for id in axes {
                let index = *self.indices.get(id).ok_or(EngineError::UnknownAxis(*id))?;
                self.axes[index].join = Join::Pending;
            }
        } else {
            for axis in &mut self.axes {
                axis.join = Join::Pending;
            }
        }
        Ok(())
    }

    pub fn reset_sync(
        &mut self,
        syncing: bool,
        axes: Option<&[AxisId]>,
    ) -> Result<(), EngineError> {
        if self.sync_bypass {
            return Ok(());
        }
        let time = if syncing { self.sync.duration } else { 0.0 };
        if let Some(axes) = axes {
            for id in axes {
                self.axis_mut(*id)
                    .ok_or(EngineError::UnknownAxis(*id))?
                    .state
                    .sync_time = time;
            }
        } else {
            for axis in &mut self.axes {
                axis.state.sync_time = time;
            }
        }
        Ok(())
    }

    pub fn configure_sync(&mut self, duration: f64, filter: SyncFilter) -> Result<(), EngineError> {
        if !(0.5..=8.0).contains(&duration) {
            return Err(EngineError::InvalidSyncDuration);
        }
        self.sync.duration = duration;
        self.sync_filter = filter;
        Ok(())
    }

    pub fn set_global_offset(&mut self, offset: f64) -> Result<(), EngineError> {
        if !offset.is_finite() {
            return Err(EngineError::InvalidMediaOffset);
        }
        if self.global_offset != offset {
            self.global_offset = offset;
            self.reset_sync_for(SyncReason::GlobalOffset, None)?;
        }
        Ok(())
    }

    pub fn reset_sync_for(
        &mut self,
        reason: SyncReason,
        axes: Option<&[AxisId]>,
    ) -> Result<(), EngineError> {
        if self.scene_joins && reason.skipped_by_scenes() {
            if reason.joins_scene() {
                self.join_scene(axes)?;
            }
            return Ok(());
        }
        if self.sync_filter.allows(reason) {
            self.reset_sync(true, axes)?;
        }
        Ok(())
    }

    pub fn media_playing_changed(&mut self, playing: bool) -> Result<(), EngineError> {
        if self.playing == playing {
            return Ok(());
        }
        if self.sync.on_media_play_pause || self.scene_joins {
            let reason = if playing {
                SyncReason::MediaPlay
            } else {
                SyncReason::MediaPause
            };
            self.reset_sync_for(reason, None)?;
        }
        self.playing = playing;
        Ok(())
    }

    pub fn media_position_changed(
        &mut self,
        position: f64,
        force_seek: bool,
    ) -> Result<PositionUpdate, EngineError> {
        let loop_restarted = self.media_loop.observe_position(position, force_seek);
        if !self.media_position.is_finite() {
            self.reset_sync_for(SyncReason::InitialMediaPosition, None)?;
            self.reset_media_clock(position);
            return Ok(PositionUpdate::Initial);
        }
        let error = if self.internal_media_position.is_finite() {
            position - self.internal_media_position
        } else {
            0.0
        };
        if error.abs() > 1.0 || force_seek || loop_restarted {
            if self.sync.on_seek || self.scene_joins {
                self.reset_sync_for(SyncReason::MediaSeek, None)?;
            }
            if self
                .media_loop
                .start()
                .is_some_and(|start| position <= start - 1.0)
                || self
                    .media_loop
                    .end()
                    .is_some_and(|end| position >= end + 1.0)
            {
                self.media_loop.clear();
            }
            self.reset_media_clock(position);
            Ok(PositionUpdate::Seek)
        } else {
            self.internal_media_position += 0.33 * (position - self.internal_media_position);
            Ok(PositionUpdate::Correction)
        }
    }

    pub fn invalidate_media_state(&mut self) {
        self.playing = false;
        self.media_resource = None;
        self.media_duration = UNDEFINED;
        self.playback_speed = 1.0;
        self.reset_media_clock(UNDEFINED);
        self.media_loop.clear();
    }

    pub fn script_is_linked(&self, axis: AxisId) -> Result<bool, EngineError> {
        Ok(self
            .axis(axis)
            .ok_or(EngineError::UnknownAxis(axis))?
            .script
            .as_ref()
            .is_some_and(|script| script.is_linked()))
    }

    /// Observers run after assignment and before dependent links are updated. They
    /// may reenter the engine; a failure leaves the assigned script and sync intact.
    pub fn set_script<E>(
        &mut self,
        id: AxisId,
        script: Option<Arc<Resource>>,
        observer: &mut impl FnMut(&mut Self, ScriptChange) -> Result<(), E>,
    ) -> Result<(), ScriptChangeError<E>> {
        self.assign_script(id, script, false, observer)
    }

    /// Continues the axis's script with `script`, a later version of it that
    /// keeps its frames, minus some of the first ones, and appends later
    /// ones, as a live script grows. Unlike [`Self::set_script`] it neither
    /// resynchronizes nor starts a scene join, and the axis keeps its place in
    /// the script. Axes that follow it through a link continue the same way.
    /// When the axis holds no script of the same origin, this is
    /// [`Self::set_script`].
    pub fn extend_script<E>(
        &mut self,
        id: AxisId,
        script: Arc<Resource>,
        observer: &mut impl FnMut(&mut Self, ScriptChange) -> Result<(), E>,
    ) -> Result<(), ScriptChangeError<E>> {
        self.assign_script(id, Some(script), true, observer)
    }

    fn assign_script<E>(
        &mut self,
        id: AxisId,
        script: Option<Arc<Resource>>,
        continuation: bool,
        observer: &mut impl FnMut(&mut Self, ScriptChange) -> Result<(), E>,
    ) -> Result<(), ScriptChangeError<E>> {
        let axis = self.axis(id).ok_or(EngineError::UnknownAxis(id))?;
        if axis.settings.lock_script && axis.script.is_some() {
            return Ok(());
        }
        let same = match (&axis.script, &script) {
            (None, None) => true,
            (Some(previous), Some(next)) => Arc::ptr_eq(previous, next),
            _ => false,
        };
        if same {
            return Ok(());
        }
        let continued_index = match (&axis.script, &script) {
            (Some(previous), Some(next))
                if continuation
                    && previous.origin == next.origin
                    && previous.is_linked() == next.is_linked() =>
            {
                Some(continued_index(
                    axis.state.index,
                    previous.keyframes.as_deref(),
                    next.keyframes.as_deref(),
                ))
            }
            _ => None,
        };
        let sync = self.sync.on_script_resource_changed
            && self.sync_filter.allows(SyncReason::ScriptResourceChanged)
            && !self.sync_bypass;
        let duration = self.sync.duration;
        let scene_joins = self.scene_joins;
        let axis = self.axis_mut(id).ok_or(EngineError::UnknownAxis(id))?;
        if let Some(index) = continued_index {
            axis.state.index = index;
        } else {
            if scene_joins {
                axis.join = Join::Pending;
            } else if sync {
                axis.state.sync_time = duration;
            }
            axis.state.index = INVALID_INDEX;
        }
        axis.live_script = continuation;
        axis.script = script.clone();
        axis.script_revision += 1;
        let revision = axis.script_revision;
        let linked = script.as_ref().is_some_and(|script| script.is_linked());
        observer(
            self,
            ScriptChange {
                revision,
                axis: id,
                script,
                linked,
            },
        )
        .map_err(ScriptChangeError::Observer)?;
        // Match the lazy upstream enumeration: observers can alter a later link
        // before its turn. No temporary list freezes those settings prematurely.
        for index in 0..self.axes.len() {
            let axis = &self.axes[index];
            if axis.id != id && axis.settings.link_axis == Some(id) {
                let target = axis.id;
                self.refresh_link_as(target, continuation, observer)?;
            }
        }
        Ok(())
    }

    pub fn validate_script_link(
        &self,
        axis: AxisId,
        target: Option<AxisId>,
    ) -> Result<(), EngineError> {
        let Some(target) = target else { return Ok(()) };
        let mut next = Some(target);
        for _ in 0..self.axes.len() {
            let Some(id) = next else { return Ok(()) };
            if id == axis {
                break;
            }
            next = self
                .axis(id)
                .ok_or(EngineError::UnknownAxis(id))?
                .settings
                .link_axis;
        }
        if next.is_none() {
            return Ok(());
        }
        Err(EngineError::CircularScriptLink { axis, target })
    }

    pub fn configure_script_link<E>(
        &mut self,
        id: AxisId,
        change: ScriptLinkChange,
        preferred: Option<Arc<Resource>>,
        observer: &mut impl FnMut(&mut Self, ScriptChange) -> Result<(), E>,
    ) -> Result<(), ScriptChangeError<E>> {
        let axis = self.axis(id).ok_or(EngineError::UnknownAxis(id))?;
        let previous = (
            axis.settings.link_axis,
            axis.settings.link_axis_has_priority,
        );
        let (target, priority) = match change {
            ScriptLinkChange::Target(target) => (target, previous.1),
            ScriptLinkChange::Priority(priority) => (previous.0, priority),
            ScriptLinkChange::TogglePriority => (previous.0, !previous.1),
        };
        if (target, priority) == previous {
            return Ok(());
        }
        self.validate_script_link(id, target)?;
        let axis = self.axis_mut(id).ok_or(EngineError::UnknownAxis(id))?;
        axis.settings.link_axis = target;
        axis.settings.link_axis_has_priority = priority;
        let using_direct_script = axis
            .script
            .as_ref()
            .is_some_and(|script| !script.is_linked());
        if !axis.settings.has_script_link_priority()
            && !using_direct_script
            && let Some(script) = preferred
        {
            return self.set_script(id, Some(script), observer);
        }
        self.refresh_link(id, observer)
    }

    pub fn refresh_link<E>(
        &mut self,
        id: AxisId,
        observer: &mut impl FnMut(&mut Self, ScriptChange) -> Result<(), E>,
    ) -> Result<(), ScriptChangeError<E>> {
        self.refresh_link_as(id, false, observer)
    }

    fn refresh_link_as<E>(
        &mut self,
        id: AxisId,
        continuation: bool,
        observer: &mut impl FnMut(&mut Self, ScriptChange) -> Result<(), E>,
    ) -> Result<(), ScriptChangeError<E>> {
        let axis = self.axis(id).ok_or(EngineError::UnknownAxis(id))?;
        if axis.settings.has_script_link_priority()
            || axis.script.is_none()
            || axis
                .script
                .as_ref()
                .is_some_and(|script| script.is_linked())
        {
            let script = if let Some(target) = axis.settings.link_axis {
                self.axis(target)
                    .ok_or(EngineError::UnknownAxis(target))?
                    .script
                    .as_ref()
                    .map(|script| Arc::new(Resource::link_to(script)))
            } else {
                None
            };
            self.assign_script(id, script, continuation, observer)?;
        }
        Ok(())
    }

    pub fn apply_reader<E>(
        &mut self,
        result: Script,
        desired: AxisId,
        observer: &mut impl FnMut(&mut Self, ScriptChange) -> Result<(), E>,
    ) -> Result<(), ScriptChangeError<E>> {
        match result {
            Script::Single(resource) => {
                self.set_script(desired, Some(Arc::new(resource)), observer)
            }
            Script::Multi { resources, .. } if resources.is_empty() => {
                self.set_script(desired, None, observer)
            }
            Script::Multi { resources, .. } => {
                for (axis, resource) in resources {
                    self.set_script(axis, Some(Arc::new(resource)), observer)?;
                }
                Ok(())
            }
        }
    }
}

/// The axis's place in `next` when `next` continues `previous`: frames that
/// stay keep their index, shifted by the frames dropped from the front, so
/// the axis neither searches again nor repeats its current segment's event.
/// A place at or past the last frame, or in a script that does not continue,
/// is searched again.
fn continued_index(index: i32, previous: Option<&Keyframes>, next: Option<&Keyframes>) -> i32 {
    let (Some(previous), Some(next)) = (previous, next) else {
        return INVALID_INDEX;
    };
    let Some(first) = next.first() else {
        return INVALID_INDEX;
    };
    let dropped = previous.partition_point(|frame| frame.position < first.position);
    let kept = previous.len() - dropped;
    if kept > next.len() || previous[dropped..] != next[..kept] {
        return INVALID_INDEX;
    }
    match usize::try_from(index) {
        Ok(index) if index >= dropped && index + 1 < previous.len() => {
            i32::try_from(index - dropped).unwrap_or(INVALID_INDEX)
        }
        Err(_) if index == BEFORE_SCRIPT_INDEX && dropped == 0 => index,
        _ => INVALID_INDEX,
    }
}

#[cfg(test)]
mod link_config_tests {
    use std::{convert::Infallible, error::Error};

    use crate::script::{Origin, ResourceKind};

    use super::*;

    #[test]
    fn priority_skips_the_link_without_a_target_and_preserves_preference()
    -> Result<(), Box<dyn Error>> {
        let from = "L0".parse()?;
        let to = "L1".parse()?;
        let mut engine = Engine::new([(from, 0.5), (to, 0.5)])?;
        let resource = |name| {
            Arc::new(Resource {
                kind: ResourceKind::Script,
                origin: Origin::new(Some(name), None),
                keyframes: None,
                chapters: None,
                bookmarks: None,
            })
        };
        let master = resource("master.funscript");
        let direct = resource("chosen.surge.funscript");
        let mut observed = Vec::new();
        let mut notify = |_: &mut Engine, change: ScriptChange| {
            observed.push((change.axis, change.linked));
            Ok::<_, Infallible>(())
        };
        engine.set_script(from, Some(master), &mut notify)?;
        engine.set_script(to, Some(direct.clone()), &mut notify)?;
        engine.configure_script_link(to, ScriptLinkChange::Priority(true), None, &mut notify)?;
        assert!(
            !engine
                .axis(to)
                .ok_or("missing L1")?
                .settings
                .has_script_link_priority()
        );
        engine.configure_script_link(
            to,
            ScriptLinkChange::Target(Some(from)),
            None,
            &mut notify,
        )?;
        assert!(
            engine
                .axis(to)
                .ok_or("missing L1")?
                .script
                .as_ref()
                .is_some_and(|script| script.is_linked())
        );
        assert!(matches!(
            engine.configure_script_link(
                from,
                ScriptLinkChange::Target(Some(to)),
                None,
                &mut notify
            ),
            Err(ScriptChangeError::Engine(
                EngineError::CircularScriptLink { .. }
            ))
        ));
        engine.configure_script_link(
            to,
            ScriptLinkChange::Target(None),
            Some(direct.clone()),
            &mut notify,
        )?;
        let axis = engine.axis(to).ok_or("missing L1")?;
        assert!(axis.settings.link_axis_has_priority);
        assert!(!axis.settings.has_script_link_priority());
        assert!(
            axis.script
                .as_ref()
                .is_some_and(|script| Arc::ptr_eq(script, &direct))
        );
        assert_eq!(
            observed,
            [(from, false), (to, false), (to, true), (to, false)]
        );
        Ok(())
    }
}

#[cfg(test)]
mod sync_tests {
    use super::{Engine, EngineError, PositionUpdate, SyncFilter, SyncReason};
    use crate::{axis::AxisId, playback::AxisControl};

    #[test]
    fn ignored_reasons_only_skip_their_own_sync() -> Result<(), EngineError> {
        let stroke = AxisId::STROKE;
        let mut engine = Engine::new([(stroke, 0.5)])?;
        engine.configure_sync(
            2.5,
            SyncFilter::from_ignored([
                SyncReason::MediaSeek.name(),
                SyncReason::ScriptOffset.name(),
                "Custom::Event",
            ]),
        )?;
        let sync_time = |engine: &Engine| engine.axes()[0].state().sync_time.to_bits();

        assert_eq!(
            engine.media_position_changed(2.0, false)?,
            PositionUpdate::Initial
        );
        assert_eq!(sync_time(&engine), 2.5_f64.to_bits());
        engine.reset_sync(false, None)?;
        assert_eq!(
            engine.media_position_changed(5.0, true)?,
            PositionUpdate::Seek
        );
        assert_eq!(sync_time(&engine), 0.0_f64.to_bits());
        assert_eq!(engine.media_position.to_bits(), 5.0_f64.to_bits());
        engine.control_axis(stroke, AxisControl::OffsetChanged(-0.75))?;
        assert_eq!(sync_time(&engine), 0.0_f64.to_bits());
        assert_eq!(
            engine.axes()[0].settings.offset.to_bits(),
            (-0.75_f64).to_bits()
        );
        engine.control_axis(stroke, AxisControl::ScaleChanged(0.7))?;
        assert_eq!(sync_time(&engine), 2.5_f64.to_bits());

        engine.reset_sync(false, None)?;
        engine.reset_sync(true, None)?;
        assert_eq!(sync_time(&engine), 2.5_f64.to_bits());
        assert!(matches!(
            engine.configure_sync(f64::NAN, SyncFilter::default()),
            Err(EngineError::InvalidSyncDuration)
        ));
        assert!(matches!(
            engine.set_global_offset(f64::INFINITY),
            Err(EngineError::InvalidMediaOffset)
        ));
        assert_eq!(engine.sync.duration.to_bits(), 2.5_f64.to_bits());
        assert_eq!(engine.global_offset.to_bits(), 0.0_f64.to_bits());
        Ok(())
    }
}

#[cfg(test)]
mod continuation_tests {
    use std::{convert::Infallible, error::Error};

    use super::*;
    use crate::{
        keyframes::Keyframe,
        playback::{AFTER_SCRIPT_INDEX, SyncFilter},
        script::Origin,
    };

    fn live(frames: &[(f64, f64)]) -> Arc<Resource> {
        Arc::new(Resource {
            origin: Origin::new(Some("live.funscript"), Some("ws://127.0.0.1:8080/ofs")),
            keyframes: Some(Arc::new(Keyframes::from_frames(
                frames
                    .iter()
                    .map(|&(position, value)| Keyframe::new(position, value)),
            ))),
            ..Resource::default()
        })
    }

    #[test]
    fn live_batches_resume_without_end_sync() -> Result<(), Box<dyn Error>> {
        let id = AxisId::STROKE;
        let mut engine = Engine::new([(id, 0.5)])?;
        let mut providers = crate::playback::providers::ProviderBank::new([(id, 0)])?;
        let mut notify = |_: &mut Engine, _: ScriptChange| Ok::<_, Infallible>(());
        engine.playing = true;
        engine.reset_media_clock(0.0);
        let mut frames = vec![(0.0, 0.0), (0.05, 1.0)];
        engine.extend_script(id, live(&frames), &mut notify)?;
        engine.reset_sync(false, None)?;
        for batch in 1..=4 {
            engine.tick(0.05, &mut providers)?;
            assert_eq!(engine.axis(id).ok_or("missing axis")?.state.sync_time, 0.0);
            let at = f64::from(batch) * 0.1;
            frames.extend([(at, 0.0), (at + 0.05, 1.0)]);
            engine.extend_script(id, live(&frames), &mut notify)?;
            engine.tick(0.05, &mut providers)?;
            let state = engine.axis(id).ok_or("missing axis")?.state();
            assert!(state.value < 0.01);
            assert_eq!(state.sync_time, 0.0);
        }

        // Replacing the stream with a file restores normal end synchronization.
        engine.set_script(id, Some(live(&frames)), &mut notify)?;
        engine.reset_sync(false, None)?;
        engine.tick(0.06, &mut providers)?;
        assert!(engine.axis(id).ok_or("missing axis")?.state.sync_time > 0.0);
        Ok(())
    }

    #[test]
    fn extending_a_script_keeps_its_place_without_syncing() -> Result<(), Box<dyn Error>> {
        let stroke = AxisId::STROKE;
        let follower: AxisId = "L1".parse()?;
        let mut engine = Engine::new([(stroke, 0.5), (follower, 0.5)])?;
        engine.configure_sync(2.5, SyncFilter::default())?;
        engine
            .axis_mut(follower)
            .ok_or("missing L1")?
            .settings
            .link_axis = Some(stroke);
        let mut changes = Vec::new();
        let mut notify = |_: &mut Engine, change: ScriptChange| {
            changes.push((change.axis, change.linked));
            Ok::<_, Infallible>(())
        };
        let sync_time =
            |engine: &Engine, axis| engine.axis(axis).map(|axis| axis.state.sync_time.to_bits());

        // A new script still blends in, on the follower too.
        engine.set_script(stroke, Some(live(&[(0.0, 0.0), (1.0, 1.0)])), &mut notify)?;
        assert_eq!(sync_time(&engine, stroke), Some(2.5_f64.to_bits()));
        assert_eq!(sync_time(&engine, follower), Some(2.5_f64.to_bits()));
        engine.reset_sync(false, None)?;
        for axis in [stroke, follower] {
            engine.axis_mut(axis).ok_or("missing axis")?.state.index = 0;
        }

        let extended = live(&[(0.0, 0.0), (1.0, 1.0), (2.0, 0.0)]);
        engine.extend_script(stroke, extended.clone(), &mut notify)?;
        for axis in [stroke, follower] {
            let state = engine.axis(axis).ok_or("missing axis")?;
            assert_eq!(state.state.sync_time.to_bits(), 0.0_f64.to_bits());
            assert_eq!(state.state.index, 0);
            assert_eq!(state.keyframes().map(|frames| frames.len()), Some(3));
        }
        assert!(
            engine
                .axis(stroke)
                .and_then(|axis| axis.script.as_ref())
                .is_some_and(|script| Arc::ptr_eq(script, &extended))
        );
        assert!(matches!(
            engine.axis(stroke).map(|axis| &axis.join),
            Some(Join::None)
        ));

        // Frames dropped from the front shift the place; a place on the
        // last frame, whose segment just started, is searched again.
        engine.axis_mut(stroke).ok_or("missing L0")?.state.index = 1;
        engine.axis_mut(follower).ok_or("missing L1")?.state.index = AFTER_SCRIPT_INDEX;
        engine.extend_script(
            stroke,
            live(&[(1.0, 1.0), (2.0, 0.0), (3.0, 1.0)]),
            &mut notify,
        )?;
        assert_eq!(engine.axis(stroke).map(|axis| axis.state.index), Some(0));
        assert_eq!(
            engine.axis(follower).map(|axis| axis.state.index),
            Some(INVALID_INDEX)
        );
        assert_eq!(sync_time(&engine, stroke), Some(0.0_f64.to_bits()));

        // A script of another origin is a replacement.
        let other = Arc::new(Resource {
            origin: Origin::new(Some("other.funscript"), None),
            ..(*live(&[(0.0, 0.5)])).clone()
        });
        engine.extend_script(stroke, other, &mut notify)?;
        assert_eq!(sync_time(&engine, stroke), Some(2.5_f64.to_bits()));
        assert_eq!(
            engine.axis(stroke).map(|axis| axis.state.index),
            Some(INVALID_INDEX)
        );
        assert_eq!(changes.len(), 8);
        Ok(())
    }

    #[test]
    fn a_script_that_does_not_continue_is_searched_again() {
        let previous = Keyframes::from_frames([Keyframe::new(0.0, 0.0), Keyframe::new(1.0, 1.0)]);
        let rewritten = Keyframes::from_frames([Keyframe::new(0.0, 0.5), Keyframe::new(2.0, 1.0)]);
        assert_eq!(
            continued_index(0, Some(&previous), Some(&rewritten)),
            INVALID_INDEX
        );
        assert_eq!(
            continued_index(BEFORE_SCRIPT_INDEX, Some(&previous), Some(&previous)),
            BEFORE_SCRIPT_INDEX
        );
        assert_eq!(continued_index(0, Some(&previous), None), INVALID_INDEX);
    }
}
