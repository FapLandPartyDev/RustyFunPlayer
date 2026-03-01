//! The update kernel follows ScriptViewModel.UpdateValues processing order.
//! Media notifications, repositories and settings commands are separate boundaries.

mod axis_control;
mod controls;
mod lifecycle;
#[cfg(test)]
mod lifecycle_tests;
#[cfg(test)]
mod media_lifecycle_tests;
mod polled;
#[cfg(test)]
mod value_tests;
pub use axis_control::{AxisControl, BypassTarget};
pub use controls::{MarkerKind, MarkerSeek, MediaSeekError};
pub use lifecycle::{PositionUpdate, ScriptChange, ScriptChangeError, ScriptLinkChange};
pub use polled::{PolledMove, PolledSegment};

use std::{
    cmp::Ordering,
    collections::HashMap,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering as AtomicOrdering},
    },
};

use crate::{
    axis::AxisId,
    keyframes::{Keyframe, Keyframes},
    math,
    media::{MediaContext, ResourceInfo},
    script::Resource,
};

use super::{
    AxisEvent, AxisSettings, AxisState, AxisValues, EventKind, LimitPoint, SmartLimitMode,
    SyncFilter, SyncReason, SyncSettings, Transition, UNDEFINED,
    providers::{CustomCurve, ProviderError},
    state::{AFTER_SCRIPT_INDEX, BEFORE_SCRIPT_INDEX, UpdateContext, inside_script, value_changed},
    sync_progress,
};

/// Providers own their state and randomness. A gated update still reads the last value.
pub trait MotionProviders {
    fn update(
        &mut self,
        axis: AxisId,
        name: &str,
        elapsed: f64,
        request_sync: &mut dyn FnMut(&mut CustomCurve) -> Result<(), ProviderError>,
    ) -> Result<(), ProviderError>;
    fn value(&self, axis: AxisId) -> Result<f64, ProviderError>;
}

#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    #[error("axis {0} is configured more than once")]
    DuplicateAxis(AxisId),
    #[error("axis {0} is not configured")]
    UnknownAxis(AxisId),
    #[error("raw axis state cannot be replaced after native value polling is attached")]
    LiveValuesAttached,
    #[error("axis {0} attempted Math.Sign(NaN)")]
    UndefinedDirection(AxisId),
    #[error("media advance has reversed clamp bounds")]
    InvalidMediaAdvance,
    #[error("invalid smart limit setting for axis {0}")]
    InvalidSmartLimit(AxisId),
    #[error("A script link from {axis} to {target} would create a cycle")]
    CircularScriptLink { axis: AxisId, target: AxisId },
    #[error("axis {0} transition needs a finite duration")]
    InvalidTransition(AxisId),
    #[error("Sync duration must be between 0.5 and 8 seconds")]
    InvalidSyncDuration,
    #[error("Media offset must be finite")]
    InvalidMediaOffset,
    #[error("axis {axis} motion provider failed: {source}")]
    Provider { axis: AxisId, source: ProviderError },
}

#[derive(Debug)]
pub struct Axis {
    id: AxisId,
    default: f64,
    pub settings: AxisSettings,
    /// Advances on every mutable access that can change `settings`.
    settings_revision: u64,
    pub(crate) state: AxisState,
    pub script: Option<Arc<Resource>>,
    script_revision: u64,
    live_script: bool,
    pub external_transition: Transition,
    context: UpdateContext,
    join: Join,
}

/// How an axis enters a scene of a scene source such as EDI.
#[derive(Debug, Default)]
enum Join {
    #[default]
    None,
    /// Starts from the axis's value on its next update.
    Pending,
    /// Moves from that value to the scene's next point, in output values.
    Active { frames: Keyframes, index: usize },
}

impl Axis {
    pub fn id(&self) -> AxisId {
        self.id
    }

    /// A revision that changes whenever `settings` may have changed: every
    /// [`Engine::axis_mut`] access and every engine-wide settings change
    /// advances it. Equal revisions mean equal settings, so observers can
    /// skip comparing them; a changed revision does not prove a change.
    pub fn settings_revision(&self) -> u64 {
        self.settings_revision
    }

    pub(crate) fn touch_settings(&mut self) {
        self.settings_revision = self.settings_revision.wrapping_add(1);
    }

    pub fn default_value(&self) -> f64 {
        self.default
    }

    pub fn state(&self) -> &AxisState {
        &self.state
    }

    pub fn script_revision(&self) -> u64 {
        self.script_revision
    }

    fn keyframes(&self) -> Option<&Keyframes> {
        self.script.as_ref()?.keyframes.as_deref()
    }
}

#[derive(Debug)]
pub struct Engine {
    axes: Vec<Axis>,
    indices: HashMap<AxisId, usize>,
    previous: Vec<AxisState>,
    values: Option<AxisValues>,
    internal_media_position: f64,
    pub media_position: f64,
    pub media_duration: f64,
    pub media_resource: Option<Arc<ResourceInfo<MediaContext>>>,
    /// Source item identity for controls that cannot cross an Internal playlist change.
    pub media_item_revision: Option<u64>,
    pub media_loop: super::MediaLoop,
    pub playing: bool,
    pub playback_speed: f64,
    pub global_offset: f64,
    pub sync: SyncSettings,
    sync_filter: SyncFilter,
    pub sync_bypass: bool,
    /// Whether the media source plays scenes, as EDI does: each scene starts
    /// from where the axes are instead of synchronizing.
    scene_joins: bool,
}

impl Engine {
    pub fn new(definitions: impl IntoIterator<Item = (AxisId, f64)>) -> Result<Self, EngineError> {
        let definitions: Vec<_> = definitions.into_iter().collect();
        let has_stroke = definitions.iter().any(|(id, _)| *id == AxisId::STROKE);
        let mut indices = HashMap::with_capacity(definitions.len());
        let mut axes = Vec::with_capacity(definitions.len());
        for (id, default) in definitions {
            if indices.insert(id, axes.len()).is_some() {
                return Err(EngineError::DuplicateAxis(id));
            }
            axes.push(Axis {
                id,
                default,
                settings: AxisSettings::new(id, default, has_stroke),
                settings_revision: 0,
                state: AxisState::default(),
                script: None,
                script_revision: 0,
                live_script: false,
                external_transition: Transition::default(),
                context: UpdateContext::default(),
                join: Join::None,
            });
        }
        Ok(Self {
            previous: vec![AxisState::default(); axes.len()],
            values: None,
            axes,
            indices,
            internal_media_position: UNDEFINED,
            media_position: UNDEFINED,
            media_duration: UNDEFINED,
            media_resource: None,
            media_item_revision: None,
            media_loop: super::MediaLoop::default(),
            playing: false,
            playback_speed: 1.0,
            global_offset: 0.0,
            sync: SyncSettings::default(),
            sync_filter: SyncFilter::default(),
            sync_bypass: false,
            scene_joins: false,
        })
    }

    /// Replace device axes, preserving scripts and motion settings for surviving IDs.
    pub fn configure_axes(&mut self, definitions: Vec<(AxisId, f64)>) -> Result<(), EngineError> {
        let mut replacement = Self::new(definitions)?;
        for axis in &mut replacement.axes {
            if let Some(index) = self.indices.remove(&axis.id) {
                let default = axis.default;
                std::mem::swap(axis, &mut self.axes[index]);
                axis.default = default;
            }
        }
        self.axes = replacement.axes;
        self.indices = replacement.indices;
        self.previous = self.axes.iter().map(|axis| *axis.state()).collect();
        self.values = None;
        let ids = &self.indices;
        for axis in &mut self.axes {
            axis.settings.link_axis = axis.settings.link_axis.filter(|id| ids.contains_key(id));
            axis.settings.smart_limit_input_axis = axis
                .settings
                .smart_limit_input_axis
                .filter(|id| ids.contains_key(id));
            axis.settings.update_motion_provider_with_axis = axis
                .settings
                .update_motion_provider_with_axis
                .filter(|id| ids.contains_key(id));
            axis.settings_revision = axis.settings_revision.wrapping_add(1);
        }
        Ok(())
    }

    pub fn axes(&self) -> &[Axis] {
        &self.axes
    }

    pub fn axis(&self, id: AxisId) -> Option<&Axis> {
        self.indices.get(&id).map(|&index| &self.axes[index])
    }

    /// Mutable access to an axis. It may change the axis settings, so it
    /// advances [`Axis::settings_revision`].
    pub fn axis_mut(&mut self, id: AxisId) -> Option<&mut Axis> {
        self.indices.get(&id).copied().map(|index| {
            let axis = &mut self.axes[index];
            axis.touch_settings();
            axis
        })
    }

    /// Attach native value polling before starting the owner. Subsequent
    /// subscribers share the same slots; raw fixture state should be assigned
    /// before attachment. Production value writes occur in the commit stage.
    pub fn live_values(&mut self) -> AxisValues {
        self.values
            .get_or_insert_with(|| {
                AxisValues::new(self.axes.iter().map(|axis| (axis.id, axis.state.value)))
            })
            .clone()
    }

    /// Native host writes publish at assignment, without waiting for a tick,
    /// a callback to return, or a mutable guard to be dropped.
    pub fn set_axis_value(&mut self, id: AxisId, value: f64) -> Result<(), EngineError> {
        let index = *self.indices.get(&id).ok_or(EngineError::UnknownAxis(id))?;
        self.axes[index].state.value = value;
        if let Some(values) = &self.values {
            values.0[index]
                .bits
                .store(value.to_bits(), AtomicOrdering::Relaxed);
        }
        Ok(())
    }

    /// Schedule motion through the normal update, limit, and output path.
    pub fn set_axis_transition(
        &mut self,
        id: AxisId,
        value: f64,
        duration: f64,
    ) -> Result<(), EngineError> {
        self.change_axis_transition(id, value, duration, false, false)
    }

    pub fn offset_axis_transition(
        &mut self,
        id: AxisId,
        offset: f64,
        duration: f64,
    ) -> Result<(), EngineError> {
        self.change_axis_transition(id, offset, duration, true, false)
    }

    /// Motion from another program, which drives the axis as it would drive
    /// a device: until it completes, it takes precedence over the axis's
    /// script and motion provider.
    pub fn set_axis_external_motion(
        &mut self,
        id: AxisId,
        value: f64,
        duration: f64,
    ) -> Result<(), EngineError> {
        self.change_axis_transition(id, value, duration, false, true)
    }

    fn change_axis_transition(
        &mut self,
        id: AxisId,
        value: f64,
        duration: f64,
        relative: bool,
        overrides: bool,
    ) -> Result<(), EngineError> {
        let axis = self.axis_mut(id).ok_or(EngineError::UnknownAxis(id))?;
        if !duration.is_finite() {
            return Err(EngineError::InvalidTransition(id));
        }
        if relative
            && axis.external_transition.is_initialized()
            && !axis.external_transition.is_finished()
        {
            axis.external_transition.append(value, duration);
            return Ok(());
        }
        let start = if axis.state.value.is_finite() {
            axis.state.value
        } else {
            axis.default_value()
        };
        let target = if relative { start + value } else { value };
        axis.external_transition.set_with_priority(
            start,
            target.clamp(0.0, 1.0),
            duration,
            overrides,
        );
        Ok(())
    }

    /// Raw replay setup deliberately skips lifecycle notifications. Prevent
    /// it from replacing state once native value consumers can observe it.
    pub fn initialize_axis_state(
        &mut self,
        id: AxisId,
        state: AxisState,
    ) -> Result<(), EngineError> {
        if self.values.is_some() {
            return Err(EngineError::LiveValuesAttached);
        }
        self.axis_mut(id).ok_or(EngineError::UnknownAxis(id))?.state = state;
        Ok(())
    }

    /// Replace both clock values. Incoming media notifications also need their
    /// original correction/seek and sync handling before reaching this boundary.
    pub fn reset_media_clock(&mut self, position: f64) {
        self.internal_media_position = position;
        self.media_position = position;
    }

    /// Kernel storage is reused. Providers must also avoid I/O and per-tick allocation.
    /// Cross-axis reads use the previous tick, regardless of axis order; all contexts
    /// commit after all calculations.
    pub fn tick(
        &mut self,
        elapsed: f64,
        providers: &mut impl MotionProviders,
    ) -> Result<bool, EngineError> {
        if self.playing {
            self.internal_media_position = math::add_right_nan(
                self.internal_media_position,
                math::multiply_right_nan(elapsed, self.playback_speed),
            );
            let lower = elapsed * self.playback_speed * 0.9;
            let upper = elapsed * self.playback_speed * 1.1;
            if lower > upper {
                return Err(EngineError::InvalidMediaAdvance);
            }
            let error = self.internal_media_position - self.media_position;
            let correction = if error < lower {
                lower
            } else if error > upper {
                upper
            } else {
                error
            };
            self.media_position = math::add_right_nan(self.media_position, correction);
        }
        for (axis, previous) in self.axes.iter_mut().zip(&mut self.previous) {
            *previous = axis.state;
            axis.context.begin(&axis.state);
        }
        let clock = Tick {
            elapsed,
            position: self.media_position,
            offset: self.global_offset,
            playing: self.playing,
            sync: self.sync,
            sync_filter: self.sync_filter,
            sync_bypass: self.sync_bypass,
            scene_joins: self.scene_joins,
            previous: &self.previous,
            indices: &self.indices,
        };
        let mut dirty = false;
        for (axis, previous) in self.axes.iter_mut().zip(&self.previous) {
            dirty |= axis.update_sources(previous, &clock, providers)?;
            dirty |= axis.calculate_value(previous, &clock)?;
        }
        for (index, (axis, previous)) in self.axes.iter_mut().zip(&self.previous).enumerate() {
            axis.commit(
                previous,
                elapsed,
                self.values.as_ref().map(|values| &values.0[index].bits),
            )?;
        }
        Ok(dirty)
    }

    /// True when a further tick, for any elapsed time, can only advance
    /// timers that no longer affect values or effects: media is paused and no
    /// transition, sync blend, paused provider update, enabled auto-home timer
    /// or due A-B loop seek remains. A false result is always safe.
    pub fn is_quiescent(&self) -> bool {
        !self.playing
            && self.media_loop.repeat_target(self.media_position).is_none()
            && self.axes.iter().all(Axis::is_quiescent)
    }
}

impl Axis {
    fn is_quiescent(&self) -> bool {
        let settings = &self.settings;
        let state = &self.state;
        if !settings.bypass_transition && self.external_transition.is_initialized() {
            return false;
        }
        // A NaN sync time keeps the regular cadence, as a pending sync does.
        if !matches!(
            state.sync_time.partial_cmp(&0.0),
            Some(Ordering::Less | Ordering::Equal)
        ) {
            return false;
        }
        if settings.update_motion_provider_when_paused
            && !settings.bypass_motion_provider
            && settings.selected_motion_provider.is_some()
        {
            return false;
        }
        // A settled auto-home timer still accumulates every tick. A later
        // delay or duration change measures progress against that total, so
        // a shortened total would restart homing from the stale start value.
        !(settings.auto_home_enabled && state.value.is_finite())
    }
}

struct Tick<'a> {
    elapsed: f64,
    position: f64,
    offset: f64,
    playing: bool,
    sync: SyncSettings,
    sync_filter: SyncFilter,
    sync_bypass: bool,
    scene_joins: bool,
    previous: &'a [AxisState],
    indices: &'a HashMap<AxisId, usize>,
}

impl Tick<'_> {
    fn state(&self, axis: AxisId) -> Result<&AxisState, EngineError> {
        self.indices
            .get(&axis)
            .map(|&index| &self.previous[index])
            .ok_or(EngineError::UnknownAxis(axis))
    }

    fn reset_sync(&self, state: &mut AxisState, reason: SyncReason) {
        if !self.sync_bypass
            && self.sync_filter.allows(reason)
            && !(self.scene_joins && reason.skipped_by_scenes())
        {
            state.sync_time = self.sync.duration;
        }
    }
}

impl Axis {
    fn update_sources(
        &mut self,
        last: &AxisState,
        tick: &Tick<'_>,
        providers: &mut impl MotionProviders,
    ) -> Result<bool, EngineError> {
        let script_dirty = self.update_script(last, tick);
        let script_dirty = self.update_join(last, tick).unwrap_or(script_dirty);
        let provider_dirty = self.update_provider(last, tick, providers)?;
        let transition_dirty = if self.settings.bypass_transition {
            false
        } else {
            self.context.transition = self.external_transition.update(tick.elapsed);
            value_changed(last.transition_value, self.context.transition)
        };
        Ok(script_dirty | provider_dirty | transition_dirty)
    }

    fn update_script(&mut self, last: &AxisState, tick: &Tick<'_>) -> bool {
        self.context.inside_gap = false;
        if self.settings.bypass_script {
            return false;
        }
        let Some(frames) = self
            .script
            .as_ref()
            .and_then(|script| script.keyframes.as_ref())
            .filter(|frames| !frames.is_empty())
        else {
            return false;
        };
        let position = tick.position - tick.offset - self.settings.offset;
        let context = &mut self.context;
        let at_index = frame(frames, context.index);
        if context.index == super::INVALID_INDEX
            || at_index.is_some_and(|frame| frame.position > position)
            || (context.index == AFTER_SCRIPT_INDEX
                && frames.last().is_some_and(|frame| frame.position > position))
        {
            context.index = frames.index_before(position) as i32;
        }
        if context.index == AFTER_SCRIPT_INDEX {
            return false;
        }
        let before = context.index;
        context.index = frames.advance_index(context.index as isize, position) as i32;
        if tick.sync.on_script_start && before == BEFORE_SCRIPT_INDEX && context.index >= 0 {
            tick.reset_sync(&mut self.state, SyncReason::ScriptStart);
        }
        let next = context.index.wrapping_add(1);
        if frame(frames, context.index).is_none() || frame(frames, next).is_none() {
            if tick.sync.on_script_end && i64::from(next) >= frames.len() as i64 {
                context.index = AFTER_SCRIPT_INDEX;
                // A live batch can run out before the next one arrives.
                // Its last frame is not an end-of-script transition.
                if !self.live_script {
                    tick.reset_sync(&mut self.state, SyncReason::ScriptEnd);
                }
            }
            return false;
        }
        let index = context.index as usize;
        context.inside_gap = frames.is_gap(index);
        if let Some(value) = frames.interpolate(index, position, self.settings.interpolation) {
            context.script = script_target(self.default, &self.settings, value);
        }
        value_changed(last.script_value, context.script)
    }

    /// Follows a scene join. Returns whether it changed the script value, or
    /// None when no join applies.
    fn update_join(&mut self, last: &AxisState, tick: &Tick<'_>) -> Option<bool> {
        if matches!(self.join, Join::None) {
            return None;
        }
        if self.settings.bypass_script {
            self.join = Join::None;
            return None;
        }
        let position = tick.position - tick.offset - self.settings.offset;
        if !position.is_finite() {
            return None;
        }
        if matches!(self.join, Join::Pending) {
            let from = if last.value.is_finite() {
                self.before_value_limit(last.value, tick)
            } else {
                self.default
            };
            self.join = self.start_join(position, from);
        }
        let Join::Active { frames, index } = &self.join else {
            return None;
        };
        let end = frames[*index + 1];
        if !(frames[*index].position..end.position).contains(&position) {
            // Past the script's last point, plain sampling has nothing to move
            // to, so the join ends at its target instead of where it was.
            let finished = position >= end.position
                && self.keyframes().is_some_and(|script| {
                    script.last().is_none_or(|last| last.position <= position)
                });
            self.join = Join::None;
            if !finished {
                return None;
            }
            self.context.script = end.value.clamp(0.0, 1.0);
            return Some(value_changed(last.script_value, self.context.script));
        }
        let value = frames.interpolate(*index, position, self.settings.interpolation)?;
        self.context.script = value.clamp(0.0, 1.0);
        Some(value_changed(last.script_value, self.context.script))
    }

    /// The script value that a Value Smart Limit maps to the output `value`,
    /// so a join that starts there does not jump when the limit applies
    /// again. Without such a limit, the value itself.
    fn before_value_limit(&self, value: f64, tick: &Tick<'_>) -> f64 {
        let settings = &self.settings;
        if settings.smart_limit_mode != SmartLimitMode::Value {
            return value;
        }
        let factor = settings
            .smart_limit_input_axis
            .and_then(|input| tick.state(input).ok())
            .map(|input| input.value * 100.0)
            .filter(|input| input.is_finite())
            .and_then(|input| LimitPoint::sample_curve(&settings.smart_limit_points, input))
            .map(|output| output / 100.0);
        match factor {
            // A zero factor holds the target whatever the script does.
            Some(factor) if factor > 0.0 && factor < 1.0 => {
                let target = settings.smart_limit_target;
                (target + (value - target) / factor).clamp(0.0, 1.0)
            }
            _ => value,
        }
    }

    /// Joins the script at `position` from the value `from`, as EDI does: the
    /// current value becomes a point at `position` that replaces the next
    /// point when that is nearer than the previous one, unless it is the last
    /// point and nothing would remain to move to. The move keeps the script's
    /// neighbouring points for its slopes.
    fn start_join(&self, position: f64, from: f64) -> Join {
        let Some(script) = self.keyframes() else {
            return Join::None;
        };
        let output = |frame: &Keyframe| {
            Keyframe::new(
                frame.position,
                script_target(self.default, &self.settings, frame.value),
            )
        };
        let after = script.index_after(position);
        let before = after.checked_sub(1).and_then(|index| script.get(index));
        let mut next = after;
        if let (Some(before), Some(following)) = (before, script.get(after))
            && following.position - position < position - before.position
            && script.get(after + 1).is_some()
        {
            next += 1;
        }
        while script
            .get(next)
            .is_some_and(|frame| frame.position <= position)
        {
            next += 1;
        }
        let Some(to) = script.get(next) else {
            return Join::None;
        };
        let frames = before
            .map(output)
            .into_iter()
            .chain([Keyframe::new(position, from), output(to)])
            .chain(script.get(next + 1).map(output));
        Join::Active {
            frames: Keyframes::from_frames(frames),
            index: usize::from(before.is_some()),
        }
    }

    fn update_provider(
        &mut self,
        last: &AxisState,
        tick: &Tick<'_>,
        providers: &mut impl MotionProviders,
    ) -> Result<bool, EngineError> {
        let settings = &self.settings;
        let Some(name) = settings
            .selected_motion_provider
            .as_deref()
            .filter(|_| !settings.bypass_motion_provider)
        else {
            return Ok(false);
        };
        let context = &mut self.context;
        let mut gap_fill = false;
        if settings.motion_provider_fill_gaps
            && let Some(frames) = self
                .script
                .as_ref()
                .and_then(|script| script.keyframes.as_ref())
                .filter(|frames| !frames.is_empty())
        {
            if context.inside_gap
                && gap_duration(frames, context.index)
                    >= settings.motion_provider_minimum_gap_duration
            {
                if !last.inside_gap {
                    tick.reset_sync(&mut self.state, SyncReason::ProviderGapStart);
                }
                gap_fill = true;
            } else if last.inside_gap
                && gap_duration(frames, last.index) >= settings.motion_provider_minimum_gap_duration
            {
                tick.reset_sync(&mut self.state, SyncReason::ProviderGapEnd);
            }
        }
        let mut update = (settings.update_motion_provider_when_paused || tick.playing)
            && (gap_fill
                || settings.update_motion_provider_without_script
                || inside_script(context.index));
        if update && let Some(target) = settings.update_motion_provider_with_axis {
            let target = tick.state(target)?;
            update = target.is_dirty && !target.is_auto_homing;
        }
        if update {
            providers
                .update(self.id, name, tick.elapsed, &mut |_| {
                    tick.reset_sync(&mut self.state, SyncReason::ProviderCycle);
                    Ok(())
                })
                .map_err(|source| EngineError::Provider {
                    axis: self.id,
                    source,
                })?;
        }
        let blend = if inside_script(context.index) && !gap_fill {
            settings.motion_provider_blend.clamp(0.0, 1.0)
        } else {
            1.0
        };
        let from = if context.script.is_finite() {
            context.script
        } else {
            self.default
        };
        let provider = providers
            .value(self.id)
            .map_err(|source| EngineError::Provider {
                axis: self.id,
                source,
            })?;
        let value = math::lerp(from, provider, blend).clamp(0.0, 1.0);
        if !value.is_finite() {
            return Ok(false);
        }
        context.provider = value;
        Ok(value_changed(last.motion_provider_value, value))
    }

    fn calculate_value(&mut self, last: &AxisState, tick: &Tick<'_>) -> Result<bool, EngineError> {
        let overrides = self.external_transition.overrides();
        let context = &mut self.context;
        let settings = &self.settings;
        context.value = last.value;
        let home_allowed = context.value.is_finite()
            && settings.auto_home_enabled
            && (settings.auto_home_inside_script || !inside_script(context.index) || !tick.playing)
            && !value_changed(last.script_value, context.script)
            && !value_changed(last.motion_provider_value, context.provider)
            && !(value_changed(last.transition_value, context.transition)
                && (overrides
                    || (context.index == super::INVALID_INDEX
                        && settings.selected_motion_provider.is_none())));
        if !home_allowed {
            self.state.auto_home_time = 0.0;
            self.state.auto_home_start_value = UNDEFINED;
            context.auto_homing = false;
        }
        if context.script.is_finite() {
            context.value = context.script;
        }
        if context.provider.is_finite() {
            context.value = context.provider;
            if settings.motion_provider_speed_limit_with_axis
                && let Some(target) = settings.update_motion_provider_with_axis
            {
                let maximum = tick.state(target)?.speed.abs();
                let step = context.provider - last.value;
                if maximum.is_finite()
                    && step.is_finite()
                    && !matches!(
                        (step / tick.elapsed).abs().partial_cmp(&maximum),
                        Some(Ordering::Less | Ordering::Equal)
                    )
                {
                    context.value = (last.value
                        + maximum * tick.elapsed * direction(step, self.id)?)
                    .clamp(0.0, 1.0);
                }
            }
        }
        if context.transition.is_finite()
            && (overrides
                || ((settings.bypass_script || context.index == super::INVALID_INDEX)
                    && (settings.bypass_motion_provider
                        || settings.selected_motion_provider.is_none())))
        {
            context.value = context.transition;
        }
        if home_allowed {
            update_home(
                context,
                &mut self.state,
                settings,
                last,
                self.default,
                tick.elapsed,
            );
        }
        if tick.sync.on_auto_home_start_end && last.is_auto_homing && !context.auto_homing {
            tick.reset_sync(&mut self.state, SyncReason::AutoHomeEnd);
        }
        if !matches!(
            self.state.sync_time.partial_cmp(&0.0),
            Some(Ordering::Less | Ordering::Equal)
        ) {
            let progress = sync_progress(self.state.sync_time, tick.sync.duration);
            self.state.sync_time -= tick.elapsed;
            if !context.auto_homing && context.value.is_finite() {
                let from = if last.value.is_finite() {
                    last.value
                } else {
                    self.default
                };
                context.value = math::lerp(from, context.value, progress).clamp(0.0, 1.0);
            }
        }
        context.smart_limited = false;
        if let Some(target) = settings
            .smart_limit_input_axis
            .filter(|_| context.value.is_finite() && !settings.smart_limit_points.is_empty())
        {
            let input = tick.state(target)?.value * 100.0;
            if input.is_finite()
                && let Some(output) = LimitPoint::sample_curve(&settings.smart_limit_points, input)
            {
                let factor = output / 100.0;
                context.value = match settings.smart_limit_mode {
                    SmartLimitMode::Value => {
                        math::lerp(settings.smart_limit_target, context.value, factor)
                            .clamp(0.0, 1.0)
                    }
                    SmartLimitMode::Speed if last.value.is_finite() => {
                        math::lerp(last.value, context.value, factor.powf(4.0)).clamp(0.0, 1.0)
                    }
                    _ => context.value,
                };
                context.smart_limited = factor < 1.0;
            }
        }
        context.speed_limited = false;
        let step = context.value - last.value;
        if settings.speed_limit_enabled && step.is_finite() {
            let speed = step / tick.elapsed;
            if speed
                .abs()
                .partial_cmp(&settings.speed_limit_units_per_second)
                != Some(Ordering::Less)
            {
                context.value = (last.value
                    + settings.speed_limit_units_per_second
                        * tick.elapsed
                        * direction(speed, self.id)?)
                .clamp(0.0, 1.0);
                context.speed_limited = true;
            }
        }
        Ok(value_changed(last.value, context.value))
    }

    fn commit(
        &mut self,
        last: &AxisState,
        elapsed: f64,
        publication: Option<&AtomicU64>,
    ) -> Result<(), EngineError> {
        let context = self.context;
        self.state.is_dirty = value_changed(last.value, context.value);
        if context.value.is_finite() && last.value.is_finite() {
            self.state.speed = (last.value - context.value) / elapsed;
        }
        let event = if !last.is_auto_homing && context.auto_homing {
            Some(AxisEvent {
                kind: EventKind::AutoHome,
                target: self.settings.auto_home_target,
                duration: self.settings.auto_home_duration,
                speed_limit: None,
                from: None,
                to: None,
            })
        } else if last.index != context.index {
            let frames = self.keyframes();
            let from = frames
                .and_then(|frames| frame(frames, context.index))
                .copied();
            let to = frames
                .and_then(|frames| frame(frames, context.index.wrapping_add(1)))
                .copied();
            let duration = from
                .zip(to)
                .map_or(UNDEFINED, |(from, to)| to.position - from.position);
            let mut target = to.map_or(UNDEFINED, |frame| frame.value);
            let kind = if self.settings.speed_limit_enabled {
                let start = from.map_or(UNDEFINED, |frame| frame.value);
                let step = target - start;
                if step.is_finite() {
                    let speed = step / duration;
                    if speed
                        .abs()
                        .partial_cmp(&self.settings.speed_limit_units_per_second)
                        != Some(Ordering::Less)
                    {
                        target = (start
                            + self.settings.speed_limit_units_per_second
                                * duration
                                * direction(speed, self.id)?)
                        .clamp(0.0, 1.0);
                    }
                }
                EventKind::SpeedLimitedScript
            } else {
                EventKind::Script
            };
            Some(AxisEvent {
                kind,
                target,
                duration,
                speed_limit: self
                    .settings
                    .speed_limit_enabled
                    .then_some(self.settings.speed_limit_units_per_second),
                from,
                to,
            })
        } else {
            None
        };
        if let Some(event) = event {
            self.state.event = Some(event);
            self.state.event_count = self.state.event_count.wrapping_add(1);
        }
        self.state.index = context.index;
        self.state.value = context.value;
        if let Some(publication) = publication {
            // Publish at the original State.Value assignment, after events
            // and Index, before the remaining state fields and next axis.
            // Independent relaxed slots preserve ordinary atomic double reads
            // without imposing a cross-axis transaction or a consumer lock.
            publication.store(context.value.to_bits(), AtomicOrdering::Relaxed);
        }
        self.state.script_value = context.script;
        self.state.motion_provider_value = context.provider;
        self.state.transition_value = context.transition;
        self.state.inside_gap = context.inside_gap;
        self.state.is_auto_homing = context.auto_homing;
        self.state.is_speed_limited = context.speed_limited;
        self.state.is_smart_limited = context.smart_limited;
        Ok(())
    }
}

fn script_target(default: f64, settings: &AxisSettings, value: f64) -> f64 {
    let value = value.clamp(0.0, 1.0);
    let scaled = math::add_right_nan(
        default,
        math::multiply_right_nan(value - default, settings.script_scale),
    )
    .clamp(0.0, 1.0);
    if settings.invert_script {
        1.0 - scaled
    } else {
        scaled
    }
}

fn update_home(
    context: &mut UpdateContext,
    state: &mut AxisState,
    settings: &AxisSettings,
    last: &AxisState,
    default: f64,
    elapsed: f64,
) {
    state.auto_home_time = math::add_left_nan(state.auto_home_time, elapsed);
    let progress = home_progress(state.auto_home_time, settings);
    context.auto_homing = progress >= 0.0 || progress.is_nan();
    if progress <= 0.0 {
        return;
    }
    if progress >= 1.0 && (context.value - settings.auto_home_target).abs() < 0.00001 {
        context.value = settings.auto_home_target;
        return;
    }
    if !state.auto_home_start_value.is_finite() {
        state.auto_home_start_value = if last.value.is_finite() {
            last.value
        } else {
            default
        };
    }
    let t = progress.clamp(0.0, 1.0);
    context.value = math::lerp(
        state.auto_home_start_value,
        settings.auto_home_target,
        t * t * (3.0 - 2.0 * t),
    )
    .clamp(0.0, 1.0);
}

fn home_progress(time: f64, settings: &AxisSettings) -> f64 {
    match (
        settings.auto_home_delay < 0.001,
        settings.auto_home_duration < 0.001,
    ) {
        (true, true) => 1.0,
        (true, false) => time / settings.auto_home_duration,
        (false, true) => {
            if time <= settings.auto_home_delay {
                0.0
            } else {
                1.0
            }
        }
        (false, false) => (time - settings.auto_home_delay) / settings.auto_home_duration,
    }
}

fn frame(frames: &Keyframes, index: i32) -> Option<&crate::keyframes::Keyframe> {
    frames.get(usize::try_from(index).ok()?)
}

fn gap_duration(frames: &Keyframes, index: i32) -> f64 {
    usize::try_from(index)
        .ok()
        .and_then(|index| frames.gap_duration(index))
        .unwrap_or(-1.0)
}

fn direction(value: f64, axis: AxisId) -> Result<f64, EngineError> {
    if value.is_nan() {
        Err(EngineError::UndefinedDirection(axis))
    } else if value > 0.0 {
        Ok(1.0)
    } else if value < 0.0 {
        Ok(-1.0)
    } else {
        Ok(0.0)
    }
}

#[cfg(test)]
mod live_device_tests {
    use super::*;

    #[test]
    fn live_axes_preserve_survivors_and_clear_removed_links()
    -> Result<(), Box<dyn std::error::Error>> {
        let stroke = AxisId::STROKE;
        let other: AxisId = "R0".parse().map_err(|_| "R0 is an axis")?;
        let mut engine =
            Engine::new([(stroke, 0.5), (other, 0.5)]).map_err(|error| format!("{error:?}"))?;
        let axis = engine.axis_mut(stroke).ok_or("stroke axis")?;
        axis.settings.link_axis = Some(other);
        axis.settings.invert_script = true;
        engine.media_position = 12.0;
        engine.playing = true;
        engine
            .configure_axes(vec![(stroke, 0.25)])
            .map_err(|error| format!("{error:?}"))?;
        assert!(engine.axis(other).is_none());
        let axis = engine.axis(stroke).ok_or("stroke axis")?;
        assert!(axis.settings.invert_script);
        assert_eq!(axis.settings.link_axis, None);
        assert_eq!(axis.default_value(), 0.25);
        assert_eq!(engine.media_position, 12.0);
        assert!(engine.playing);
        assert!(
            engine
                .configure_axes(vec![(stroke, 0.0), (stroke, 1.0)])
                .is_err()
        );
        assert_eq!(engine.axes().len(), 1);
        engine
            .configure_axes(vec![])
            .map_err(|error| format!("{error:?}"))?;
        assert!(engine.axes().is_empty());
        engine
            .configure_axes(vec![(other, 0.0)])
            .map_err(|error| format!("{error:?}"))?;
        assert!(engine.axis(other).is_some());
        Ok(())
    }
}
