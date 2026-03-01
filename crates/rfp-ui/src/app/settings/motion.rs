//! Per-axis motion settings and their conversion to engine axis settings.

use std::{io, path::PathBuf};

use rfp_core::{
    axis::AxisId,
    keyframes::Keyframe,
    math::Interpolation,
    playback::{
        AxisSettings, LimitPoint, SmartLimitMode,
        providers::{CustomCurve, ProviderConfiguration},
    },
};
use serde::{Deserialize, Serialize};

use super::speed_limit;

/// Native persistence boundary for the motion controls currently exposed.
/// Keep editor data separate from the engine's mutable runtime state.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct MotionSettings {
    pub offset: f64,
    pub scale: f64,
    pub lock_script: bool,
    pub link_axis: Option<AxisId>,
    pub link_axis_has_priority: bool,
    pub interpolation: Interpolation,
    pub speed_limit_enabled: bool,
    #[serde(with = "speed_limit")]
    pub speed_limit: f64,
    pub auto_home_enabled: bool,
    pub home_delay: f64,
    pub home_duration: f64,
    pub home_target: f64,
    pub home_inside_script: bool,
    pub bypass_script: bool,
    pub bypass_motion_provider: bool,
    pub bypass_transition: bool,
    pub provider: Option<MotionProviderSettings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provider_configuration: Option<ProviderConfiguration>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub looping_motion_file: Option<PathBuf>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub curve_points: Option<Vec<Keyframe>>,
    pub smart_limit: Option<SmartLimitSettings>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MotionProviderSettings {
    pub name: Option<String>,
    pub blend: f64,
    pub fill_gaps: bool,
    pub minimum_gap: f64,
    pub match_speed: bool,
    pub when_paused: bool,
    pub without_script: bool,
    pub input: Option<AxisId>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SmartLimitSettings {
    pub input: Option<AxisId>,
    pub mode: SmartLimitMode,
    pub points: Vec<LimitPoint>,
    pub target: f64,
}

impl Default for MotionSettings {
    fn default() -> Self {
        Self {
            offset: 0.0,
            scale: 1.0,
            lock_script: false,
            link_axis: None,
            link_axis_has_priority: false,
            interpolation: Interpolation::default(),
            speed_limit_enabled: false,
            speed_limit: 10.0,
            auto_home_enabled: true,
            home_delay: 5.0,
            home_duration: 3.0,
            home_target: 0.5,
            home_inside_script: false,
            bypass_script: false,
            bypass_motion_provider: false,
            bypass_transition: false,
            provider: None,
            provider_configuration: None,
            looping_motion_file: None,
            curve_points: None,
            smart_limit: None,
        }
    }
}

impl From<&AxisSettings> for MotionSettings {
    fn from(settings: &AxisSettings) -> Self {
        Self {
            offset: settings.offset,
            scale: settings.script_scale,
            lock_script: settings.lock_script,
            link_axis: settings.link_axis,
            link_axis_has_priority: settings.link_axis_has_priority,
            interpolation: settings.interpolation,
            speed_limit_enabled: settings.speed_limit_enabled,
            speed_limit: settings.speed_limit_units_per_second,
            auto_home_enabled: settings.auto_home_enabled,
            home_delay: settings.auto_home_delay,
            home_duration: settings.auto_home_duration,
            home_target: settings.auto_home_target,
            home_inside_script: settings.auto_home_inside_script,
            bypass_script: settings.bypass_script,
            bypass_motion_provider: settings.bypass_motion_provider,
            bypass_transition: settings.bypass_transition,
            provider: Some(MotionProviderSettings {
                name: settings.selected_motion_provider.clone(),
                blend: settings.motion_provider_blend,
                fill_gaps: settings.motion_provider_fill_gaps,
                minimum_gap: settings.motion_provider_minimum_gap_duration,
                match_speed: settings.motion_provider_speed_limit_with_axis,
                when_paused: settings.update_motion_provider_when_paused,
                without_script: settings.update_motion_provider_without_script,
                input: settings.update_motion_provider_with_axis,
            }),
            provider_configuration: None,
            looping_motion_file: None,
            curve_points: None,
            smart_limit: Some(SmartLimitSettings {
                input: settings.smart_limit_input_axis,
                mode: settings.smart_limit_mode,
                points: settings.smart_limit_points.clone(),
                target: settings.smart_limit_target,
            }),
        }
    }
}

impl MotionSettings {
    pub(in crate::app) fn apply(&self, settings: &mut AxisSettings) {
        settings.offset = self.offset;
        settings.script_scale = self.scale;
        settings.lock_script = self.lock_script;
        settings.link_axis = self.link_axis;
        settings.link_axis_has_priority = self.link_axis_has_priority;
        settings.interpolation = self.interpolation;
        settings.speed_limit_enabled = self.speed_limit_enabled;
        settings.speed_limit_units_per_second = self.speed_limit;
        settings.auto_home_enabled = self.auto_home_enabled;
        settings.auto_home_delay = self.home_delay;
        settings.auto_home_duration = self.home_duration;
        settings.auto_home_target = self.home_target;
        settings.auto_home_inside_script = self.home_inside_script;
        settings.bypass_script = self.bypass_script;
        settings.bypass_motion_provider = self.bypass_motion_provider;
        settings.bypass_transition = self.bypass_transition;
        if let Some(provider) = &self.provider {
            settings.selected_motion_provider =
                rfp_core::playback::providers::ProviderBank::recognized_name(
                    provider.name.as_deref(),
                )
                .map(str::to_owned);
            settings.motion_provider_blend = provider.blend;
            settings.motion_provider_fill_gaps = provider.fill_gaps;
            settings.motion_provider_minimum_gap_duration = provider.minimum_gap;
            settings.motion_provider_speed_limit_with_axis = provider.match_speed;
            settings.update_motion_provider_when_paused = provider.when_paused;
            settings.update_motion_provider_without_script = provider.without_script;
            settings.update_motion_provider_with_axis = provider.input;
        }
        if let Some(smart_limit) = &self.smart_limit {
            settings.smart_limit_input_axis = smart_limit.input;
            settings.smart_limit_mode = smart_limit.mode;
            settings.smart_limit_points.clone_from(&smart_limit.points);
            settings.smart_limit_target = smart_limit.target;
        }
    }

    pub(super) fn validate(&self, axis: AxisId) -> io::Result<()> {
        if [
            self.offset,
            self.scale,
            self.home_delay,
            self.home_duration,
            self.home_target,
        ]
        .iter()
        .any(|value| !value.is_finite())
            || self.scale < 0.0
            || self.speed_limit.is_nan()
            || self.speed_limit < 0.0
            || self.home_delay < 0.0
            || self.home_duration < 0.0
            || !(0.0..=1.0).contains(&self.home_target)
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "invalid motion settings",
            ));
        }
        if let Some(smart_limit) = &self.smart_limit
            && (smart_limit.input == Some(axis)
                || !LimitPoint::valid_curve(&smart_limit.points)
                || !(0.0..=1.0).contains(&smart_limit.target))
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("invalid smart limit settings for {axis}"),
            ));
        }
        if let Some(provider) = &self.provider
            && (!(0.0..=1.0).contains(&provider.blend)
                || !provider.minimum_gap.is_finite()
                || provider.minimum_gap < 0.0
                || provider.input == Some(axis))
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("invalid motion provider settings for {axis}"),
            ));
        }
        if self
            .provider_configuration
            .is_some_and(|configuration| !configuration.valid())
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("invalid motion generator settings for {axis}"),
            ));
        }
        if let Some(points) = &self.curve_points {
            let duration = self
                .provider_configuration
                .unwrap_or_default()
                .curve_shape
                .duration;
            if !CustomCurve::valid_points(points, duration) {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("invalid custom motion curve for {axis}"),
                ));
            }
        }
        Ok(())
    }
}
