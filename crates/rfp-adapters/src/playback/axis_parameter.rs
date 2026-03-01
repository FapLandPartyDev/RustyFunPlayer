use rfp_core::playback::{AxisControl, AxisSettings};

#[derive(Clone, Copy, Debug)]
pub enum AxisParameter {
    ScriptOffset,
    ScriptScale,
    SmartLimitTarget,
    SpeedLimitUnitsPerSecond,
    SpeedLimitSecondsPerUnit,
    HomeDelay,
    HomeDuration,
    HomeTarget,
    ProviderBlend,
    ProviderMinimumGap,
}

impl AxisParameter {
    pub(super) fn change(
        self,
        settings: &AxisSettings,
        value: f64,
        relative: bool,
    ) -> Option<AxisControl> {
        if !value.is_finite() {
            return None;
        }

        let (current, control): (f64, fn(f64) -> AxisControl) = match self {
            Self::ScriptOffset => (settings.offset, AxisControl::OffsetChanged),
            Self::ScriptScale => (settings.script_scale, AxisControl::ScaleChanged),
            Self::SmartLimitTarget => (settings.smart_limit_target, AxisControl::SmartLimitTarget),
            Self::SpeedLimitUnitsPerSecond | Self::SpeedLimitSecondsPerUnit => (
                settings.speed_limit_units_per_second,
                AxisControl::SpeedLimitUnitsPerSecond,
            ),
            Self::HomeDelay => (settings.auto_home_delay, AxisControl::AutoHomeDelay),
            Self::HomeDuration => (settings.auto_home_duration, AxisControl::AutoHomeDuration),
            Self::HomeTarget => (settings.auto_home_target, AxisControl::AutoHomeTarget),
            Self::ProviderBlend => (
                settings.motion_provider_blend,
                AxisControl::MotionProviderBlend,
            ),
            Self::ProviderMinimumGap => (
                settings.motion_provider_minimum_gap_duration,
                AxisControl::MotionProviderMinimumGap,
            ),
        };

        let working_value = if matches!(self, Self::SpeedLimitSecondsPerUnit) {
            invert_speed_units(current)
        } else {
            current
        };
        let input = if relative {
            working_value + value
        } else {
            value
        };
        let changed = match self {
            Self::ScriptOffset => input,
            Self::ScriptScale => input.clamp(0.01, 4.0),
            Self::SmartLimitTarget | Self::HomeTarget | Self::ProviderBlend => {
                input.clamp(0.0, 1.0)
            }
            Self::SpeedLimitUnitsPerSecond => normalize_speed_units(input),
            Self::SpeedLimitSecondsPerUnit => normalize_speed_units(invert_speed_units(input)),
            Self::HomeDelay | Self::HomeDuration | Self::ProviderMinimumGap => nonnegative(input),
        };
        // Infinity is the original representation of a zero seconds-per-unit
        // setting. A relative time edit must never write an overflowing clock.
        let valid = changed.is_finite()
            || (changed == f64::INFINITY
                && matches!(
                    self,
                    Self::SpeedLimitUnitsPerSecond | Self::SpeedLimitSecondsPerUnit
                ));
        (valid && changed != current).then(|| control(changed))
    }
}

fn invert_speed_units(value: f64) -> f64 {
    if value <= 0.0 {
        f64::INFINITY
    } else if value.is_infinite() {
        0.0
    } else {
        1.0 / value
    }
}

fn nonnegative(value: f64) -> f64 {
    if value <= 0.0 { 0.0 } else { value }
}

fn normalize_speed_units(value: f64) -> f64 {
    let value = nonnegative(value);
    if value < 1e16 {
        (value * 100.0).round_ties_even() / 100.0
    } else {
        value
    }
}

#[cfg(test)]
mod tests {
    use rfp_core::axis::AxisId;

    use super::*;

    #[test]
    fn seconds_per_unit_rounds_the_reciprocal_after_offset() {
        let settings = AxisSettings {
            speed_limit_units_per_second: 2.0,
            ..AxisSettings::new(AxisId::STROKE, 0.5, true)
        };
        let speed = AxisParameter::SpeedLimitSecondsPerUnit;
        assert!(matches!(
            speed.change(&settings, 0.3, true),
            Some(AxisControl::SpeedLimitUnitsPerSecond(1.25))
        ));
        assert!(matches!(
            speed.change(&settings, 0.0, false),
            Some(AxisControl::SpeedLimitUnitsPerSecond(f64::INFINITY))
        ));
        assert!(speed.change(&settings, -0.0, true).is_none());
    }

    #[test]
    fn offsets_use_the_current_setting_and_obey_the_original_bounds() {
        let settings = AxisSettings {
            script_scale: 0.5,
            motion_provider_blend: 0.625,
            auto_home_duration: 2.0,
            offset: f64::MAX,
            ..AxisSettings::new(AxisId::STROKE, 0.5, true)
        };
        assert!(matches!(
            AxisParameter::ScriptScale.change(&settings, -2.0, true),
            Some(AxisControl::ScaleChanged(0.01))
        ));
        assert!(matches!(
            AxisParameter::ProviderBlend.change(&settings, 0.5, true),
            Some(AxisControl::MotionProviderBlend(1.0))
        ));
        assert!(matches!(
            AxisParameter::HomeDuration.change(&settings, -3.0, true),
            Some(AxisControl::AutoHomeDuration(0.0))
        ));
        assert!(
            AxisParameter::ScriptOffset
                .change(&settings, f64::MAX, true)
                .is_none()
        );
        assert!(
            AxisParameter::HomeDelay
                .change(&settings, f64::NAN, false)
                .is_none()
        );
    }
}
