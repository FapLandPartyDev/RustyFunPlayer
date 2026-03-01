use crate::{axis::AxisId, math::Interpolation};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct LimitPoint {
    /// Input and output use the original percentage scale, 0..100.
    pub input: f64,
    pub output: f64,
}

impl LimitPoint {
    pub fn valid_curve(points: &[Self]) -> bool {
        !points.is_empty()
            && points.iter().all(|point| {
                (0.0..=100.0).contains(&point.input) && (0.0..=100.0).contains(&point.output)
            })
            && points.windows(2).all(|pair| pair[0].input <= pair[1].input)
    }

    pub fn sample_curve(points: &[Self], input: f64) -> Option<f64> {
        let first = points.first()?;
        if input < first.input {
            return Some(first.output);
        }
        for pair in points.windows(2) {
            let [from, to] = pair else { continue };
            if input >= from.input && input < to.input {
                return Some(crate::math::lerp(
                    from.output,
                    to.output,
                    (input - from.input) / (to.input - from.input),
                ));
            }
        }
        points.last().map(|point| point.output)
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SmartLimitMode {
    #[default]
    Value,
    Speed,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AxisSettings {
    pub link_axis_has_priority: bool,
    pub link_axis: Option<AxisId>,
    pub smart_limit_input_axis: Option<AxisId>,
    pub smart_limit_points: Vec<LimitPoint>,
    pub smart_limit_mode: SmartLimitMode,
    pub smart_limit_target: f64,
    pub interpolation: Interpolation,
    pub auto_home_enabled: bool,
    pub auto_home_delay: f64,
    pub auto_home_duration: f64,
    pub auto_home_target: f64,
    pub auto_home_inside_script: bool,
    pub invert_script: bool,
    pub offset: f64,
    pub script_scale: f64,
    pub lock_script: bool,
    pub bypass_script: bool,
    pub bypass_motion_provider: bool,
    pub bypass_transition: bool,
    pub motion_provider_blend: f64,
    pub motion_provider_fill_gaps: bool,
    pub motion_provider_minimum_gap_duration: f64,
    pub motion_provider_speed_limit_with_axis: bool,
    pub update_motion_provider_when_paused: bool,
    pub update_motion_provider_without_script: bool,
    pub update_motion_provider_with_axis: Option<AxisId>,
    pub selected_motion_provider: Option<String>,
    pub speed_limit_enabled: bool,
    pub speed_limit_units_per_second: f64,
}

impl AxisSettings {
    pub fn has_script_link_priority(&self) -> bool {
        self.link_axis_has_priority && self.link_axis.is_some()
    }

    pub fn new(axis: AxisId, default: f64, has_stroke_axis: bool) -> Self {
        let rotational = matches!(axis.as_bytes(), [b'R', b'0'..=b'2']);
        let vibration = axis.as_bytes()[0] == b'V';
        Self {
            link_axis_has_priority: false,
            link_axis: None,
            smart_limit_input_axis: None,
            smart_limit_points: vec![
                LimitPoint {
                    input: 25.0,
                    output: 100.0,
                },
                LimitPoint {
                    input: 90.0,
                    output: 0.0,
                },
            ],
            smart_limit_mode: SmartLimitMode::Value,
            smart_limit_target: default,
            interpolation: Interpolation::Pchip,
            auto_home_enabled: true,
            auto_home_delay: if vibration { 0.0 } else { 5.0 },
            auto_home_duration: if vibration { 1.0 } else { 3.0 },
            auto_home_target: default,
            auto_home_inside_script: false,
            invert_script: false,
            offset: 0.0,
            script_scale: 1.0,
            lock_script: false,
            bypass_script: false,
            bypass_motion_provider: false,
            bypass_transition: false,
            motion_provider_blend: 0.0,
            motion_provider_fill_gaps: false,
            motion_provider_minimum_gap_duration: 5.0,
            motion_provider_speed_limit_with_axis: true,
            update_motion_provider_when_paused: false,
            update_motion_provider_without_script: rotational,
            update_motion_provider_with_axis: (rotational && has_stroke_axis)
                .then_some(AxisId::STROKE),
            selected_motion_provider: rotational.then(|| "Random".into()),
            speed_limit_enabled: false,
            speed_limit_units_per_second: 10.0,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct SyncSettings {
    pub duration: f64,
    pub on_media_resource_changed: bool,
    pub on_script_resource_changed: bool,
    pub on_script_start: bool,
    pub on_script_end: bool,
    pub on_media_play_pause: bool,
    pub on_seek: bool,
    pub on_auto_home_start_end: bool,
}

impl Default for SyncSettings {
    fn default() -> Self {
        Self {
            duration: 4.0,
            on_media_resource_changed: true,
            on_script_resource_changed: true,
            on_script_start: true,
            on_script_end: true,
            on_media_play_pause: true,
            on_seek: true,
            on_auto_home_start_end: true,
        }
    }
}
