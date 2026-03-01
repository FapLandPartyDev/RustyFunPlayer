//! Axis editor events from ScriptViewModel. The UI supplies the bound value;
//! synchronization follows the original event handler's assignment order.

use crate::{
    axis::AxisId,
    math::Interpolation,
    playback::{SyncReason, providers::ProviderBank},
};

use super::{AxisSettings, Engine, EngineError, LimitPoint, SmartLimitMode};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BypassTarget {
    All,
    Script,
    MotionProvider,
    Transition,
}

impl BypassTarget {
    pub fn enabled(self, settings: &AxisSettings) -> bool {
        match self {
            Self::All => {
                settings.bypass_script
                    || settings.bypass_motion_provider
                    || settings.bypass_transition
            }
            Self::Script => settings.bypass_script,
            Self::MotionProvider => settings.bypass_motion_provider,
            Self::Transition => settings.bypass_transition,
        }
    }

    fn would_change(self, settings: &AxisSettings, enabled: bool) -> bool {
        if self == Self::All && enabled {
            !(settings.bypass_script
                && settings.bypass_motion_provider
                && settings.bypass_transition)
        } else {
            self.enabled(settings) != enabled
        }
    }

    fn set(self, settings: &mut AxisSettings, enabled: bool) {
        for (target, value) in [
            (Self::Script, &mut settings.bypass_script),
            (Self::MotionProvider, &mut settings.bypass_motion_provider),
            (Self::Transition, &mut settings.bypass_transition),
        ] {
            if self == Self::All || self == target {
                *value = enabled;
            }
        }
    }
}

#[derive(Clone, Debug)]
pub enum AxisControl {
    OffsetChanged(f64),
    ScaleChanged(f64),
    InvertChecked(bool),
    ToggleLock,
    LockScript(bool),
    SetBypass(BypassTarget, bool),
    ToggleBypass(BypassTarget),
    SelectMotionProvider(Option<String>),
    MotionProviderBlend(f64),
    MotionProviderFillGaps(bool),
    MotionProviderMinimumGap(f64),
    MotionProviderMatchSpeed(bool),
    MotionProviderWhenPaused(bool),
    MotionProviderWithoutScript(bool),
    MotionProviderInput(Option<AxisId>),
    Interpolation(Interpolation),
    SpeedLimitEnabled(bool),
    SpeedLimitUnitsPerSecond(f64),
    SmartLimitInput(Option<AxisId>),
    SmartLimitMode(SmartLimitMode),
    SmartLimitPoints(Vec<LimitPoint>),
    SmartLimitTarget(f64),
    AutoHomeEnabled(bool),
    AutoHomeDelay(f64),
    AutoHomeDuration(f64),
    AutoHomeTarget(f64),
    AutoHomeInsideScript(bool),
}

impl AxisControl {
    /// These controls change the selected axis's projected motion. A repeat
    /// assignment must keep its last hardware ramp as well as its settings.
    pub fn changes_axis_projection(&self, axis: AxisId, settings: &AxisSettings) -> Option<bool> {
        let changed = match self {
            Self::SetBypass(target, enabled) => target.would_change(settings, *enabled),
            Self::ToggleBypass(_) => true,
            Self::SelectMotionProvider(name) => {
                ProviderBank::recognized_name(name.as_deref())
                    != settings.selected_motion_provider.as_deref()
            }
            Self::MotionProviderBlend(value) => {
                (0.0..=1.0).contains(value) && *value != settings.motion_provider_blend
            }
            Self::MotionProviderFillGaps(enabled) => *enabled != settings.motion_provider_fill_gaps,
            Self::MotionProviderMinimumGap(value) => {
                value.is_finite()
                    && *value >= 0.0
                    && *value != settings.motion_provider_minimum_gap_duration
            }
            Self::MotionProviderMatchSpeed(enabled) => {
                *enabled != settings.motion_provider_speed_limit_with_axis
            }
            Self::MotionProviderWhenPaused(enabled) => {
                *enabled != settings.update_motion_provider_when_paused
            }
            Self::MotionProviderWithoutScript(enabled) => {
                *enabled != settings.update_motion_provider_without_script
            }
            Self::MotionProviderInput(input) => {
                *input != Some(axis) && *input != settings.update_motion_provider_with_axis
            }
            Self::Interpolation(interpolation) => *interpolation != settings.interpolation,
            Self::SmartLimitInput(input) => {
                *input != Some(axis) && *input != settings.smart_limit_input_axis
            }
            Self::SmartLimitMode(mode) => *mode != settings.smart_limit_mode,
            Self::SmartLimitPoints(points) => *points != settings.smart_limit_points,
            _ => return None,
        };
        Some(changed)
    }
}

impl Engine {
    pub fn set_all_script_locks(&mut self, enabled: Option<bool>) {
        for axis in &mut self.axes {
            axis.touch_settings();
            axis.settings.lock_script = enabled.unwrap_or(!axis.settings.lock_script);
        }
    }

    pub fn control_axis(&mut self, axis: AxisId, control: AxisControl) -> Result<(), EngineError> {
        // Validate before touching either settings or synchronization state.
        if self.axis(axis).is_none() {
            return Err(EngineError::UnknownAxis(axis));
        }
        if let AxisControl::SmartLimitInput(Some(input)) = control {
            if input == axis {
                return Err(EngineError::InvalidSmartLimit(axis));
            }
            if self.axis(input).is_none() {
                return Err(EngineError::UnknownAxis(input));
            }
        }
        if let AxisControl::MotionProviderInput(Some(input)) = control
            && self.axis(input).is_none()
        {
            return Err(EngineError::UnknownAxis(input));
        }
        if let AxisControl::SmartLimitPoints(points) = &control
            && !LimitPoint::valid_curve(points)
        {
            return Err(EngineError::InvalidSmartLimit(axis));
        }
        if matches!(control, AxisControl::InvertChecked(_)) {
            self.reset_sync_for(SyncReason::InvertScript, Some(&[axis]))?;
        }
        let settings = &mut self
            .axis_mut(axis)
            .ok_or(EngineError::UnknownAxis(axis))?
            .settings;
        if control.changes_axis_projection(axis, settings) == Some(false) {
            return Ok(());
        }
        let mut reset_after = None;
        match control {
            AxisControl::OffsetChanged(value) => {
                // The released Fody setter uses numeric equality. In
                // particular, assigning -0 to +0 retains the existing bits.
                if settings.offset != value {
                    settings.offset = value;
                }
                reset_after = Some(SyncReason::ScriptOffset);
            }
            AxisControl::ScaleChanged(value) => {
                if settings.script_scale != value {
                    settings.script_scale = value;
                }
                reset_after = Some(SyncReason::ScriptScale);
            }
            AxisControl::InvertChecked(value) => settings.invert_script = value,
            AxisControl::ToggleLock => settings.lock_script = !settings.lock_script,
            AxisControl::LockScript(value) => settings.lock_script = value,
            AxisControl::SetBypass(target, enabled) => {
                target.set(settings, enabled);
                self.reset_sync(true, Some(&[axis]))?;
            }
            AxisControl::ToggleBypass(target) => {
                let enabled = !target.enabled(settings);
                target.set(settings, enabled);
                self.reset_sync(true, Some(&[axis]))?;
            }
            AxisControl::SelectMotionProvider(provider) => {
                settings.selected_motion_provider =
                    provider.filter(|name| ProviderBank::NAMES.contains(&name.as_str()));
                self.reset_sync(true, Some(&[axis]))?;
            }
            AxisControl::MotionProviderBlend(value) => settings.motion_provider_blend = value,
            AxisControl::MotionProviderFillGaps(enabled) => {
                settings.motion_provider_fill_gaps = enabled;
                self.reset_sync(true, Some(&[axis]))?;
            }
            AxisControl::MotionProviderMinimumGap(value) => {
                settings.motion_provider_minimum_gap_duration = value;
            }
            AxisControl::MotionProviderMatchSpeed(enabled) => {
                settings.motion_provider_speed_limit_with_axis = enabled;
            }
            AxisControl::MotionProviderWhenPaused(enabled) => {
                settings.update_motion_provider_when_paused = enabled;
                self.reset_sync(true, Some(&[axis]))?;
            }
            AxisControl::MotionProviderWithoutScript(enabled) => {
                settings.update_motion_provider_without_script = enabled;
                self.reset_sync(true, Some(&[axis]))?;
            }
            AxisControl::MotionProviderInput(input) => {
                settings.update_motion_provider_with_axis = input;
                self.reset_sync(true, Some(&[axis]))?;
            }
            AxisControl::Interpolation(value) => settings.interpolation = value,
            AxisControl::SpeedLimitEnabled(value) => settings.speed_limit_enabled = value,
            AxisControl::SpeedLimitUnitsPerSecond(value) => {
                settings.speed_limit_units_per_second = value
            }
            AxisControl::SmartLimitInput(value) => {
                reset_after = (settings.smart_limit_input_axis != value)
                    .then_some(SyncReason::SmartLimitInput);
                settings.smart_limit_input_axis = value;
            }
            AxisControl::SmartLimitMode(value) => settings.smart_limit_mode = value,
            AxisControl::SmartLimitPoints(points) => settings.smart_limit_points = points,
            AxisControl::SmartLimitTarget(value) => {
                if !(0.0..=1.0).contains(&value) {
                    return Err(EngineError::InvalidSmartLimit(axis));
                }
                settings.smart_limit_target = value;
            }
            AxisControl::AutoHomeEnabled(value) => {
                reset_after =
                    (settings.auto_home_enabled != value).then_some(SyncReason::AutoHomeEnabled);
                settings.auto_home_enabled = value;
            }
            AxisControl::AutoHomeDelay(value) => settings.auto_home_delay = value,
            AxisControl::AutoHomeDuration(value) => settings.auto_home_duration = value,
            AxisControl::AutoHomeTarget(value) => {
                if settings.auto_home_target != value {
                    settings.auto_home_target = value;
                    reset_after = Some(SyncReason::AutoHomeTarget);
                }
            }
            AxisControl::AutoHomeInsideScript(value) => settings.auto_home_inside_script = value,
        }
        if let Some(reason) = reset_after {
            self.reset_sync_for(reason, Some(&[axis]))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bypass_all_toggles_mixed_flags_without_resetting_other_axes() -> Result<(), EngineError> {
        let [axis, other, ..] = AxisId::SR6;
        let mut engine = Engine::new([(axis, 0.5), (other, 0.5)])?;
        engine.control_axis(axis, AxisControl::SetBypass(BypassTarget::Script, true))?;
        assert_eq!(
            engine
                .axis(axis)
                .ok_or(EngineError::UnknownAxis(axis))?
                .state
                .sync_time,
            engine.sync.duration
        );
        assert_eq!(
            engine
                .axis(other)
                .ok_or(EngineError::UnknownAxis(other))?
                .state
                .sync_time,
            0.0
        );
        engine.reset_sync(false, Some(&[axis]))?;
        engine.control_axis(axis, AxisControl::SetBypass(BypassTarget::Script, true))?;
        assert_eq!(
            engine
                .axis(axis)
                .ok_or(EngineError::UnknownAxis(axis))?
                .state
                .sync_time,
            0.0
        );

        engine.control_axis(axis, AxisControl::ToggleBypass(BypassTarget::All))?;
        assert!(
            !BypassTarget::All.enabled(
                &engine
                    .axis(axis)
                    .ok_or(EngineError::UnknownAxis(axis))?
                    .settings
            )
        );
        engine.control_axis(axis, AxisControl::ToggleBypass(BypassTarget::All))?;
        let settings = &engine
            .axis(axis)
            .ok_or(EngineError::UnknownAxis(axis))?
            .settings;
        assert!(
            settings.bypass_script && settings.bypass_motion_provider && settings.bypass_transition
        );
        Ok(())
    }

    #[test]
    fn provider_controls_reject_invalid_projection_without_resetting_motion()
    -> Result<(), EngineError> {
        let [stroke, surge, _, twist, ..] = AxisId::SR6;
        let mut engine = Engine::new([(stroke, 0.5), (surge, 0.5), (twist, 0.5)])?;
        engine.control_axis(twist, AxisControl::MotionProviderInput(Some(surge)))?;
        engine.control_axis(twist, AxisControl::MotionProviderWhenPaused(true))?;
        engine.control_axis(twist, AxisControl::MotionProviderBlend(0.31))?;
        engine.control_axis(twist, AxisControl::MotionProviderMinimumGap(3.0))?;
        assert!(
            engine
                .axis(twist)
                .is_some_and(|axis| axis.state.sync_time > 0.0)
        );
        engine.reset_sync(false, Some(&[twist]))?;
        for control in [
            AxisControl::MotionProviderInput(Some(twist)),
            AxisControl::MotionProviderWhenPaused(true),
            AxisControl::MotionProviderBlend(f64::NAN),
            AxisControl::MotionProviderMinimumGap(-1.0),
        ] {
            engine.control_axis(twist, control)?;
        }
        let axis = engine.axis(twist).ok_or(EngineError::UnknownAxis(twist))?;
        assert_eq!(axis.settings.update_motion_provider_with_axis, Some(surge));
        assert_eq!(axis.settings.motion_provider_blend, 0.31);
        assert_eq!(axis.settings.motion_provider_minimum_gap_duration, 3.0);
        assert!(axis.settings.update_motion_provider_when_paused);
        assert_eq!(axis.state.sync_time, 0.0);
        assert!(
            engine
                .axis(surge)
                .is_some_and(|axis| axis.state.sync_time == 0.0)
        );
        Ok(())
    }
}
