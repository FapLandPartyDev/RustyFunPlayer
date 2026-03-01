use crate::keyframes::Keyframe;

use super::UNDEFINED;

pub const INVALID_INDEX: i32 = i32::MIN;
pub const BEFORE_SCRIPT_INDEX: i32 = -1;
pub const AFTER_SCRIPT_INDEX: i32 = i32::MAX;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EventKind {
    Script,
    SpeedLimitedScript,
    AutoHome,
}

#[derive(Clone, Copy, Debug)]
pub struct AxisEvent {
    pub kind: EventKind,
    pub target: f64,
    pub duration: f64,
    pub speed_limit: Option<f64>,
    pub from: Option<Keyframe>,
    pub to: Option<Keyframe>,
}

#[derive(Clone, Copy, Debug)]
pub struct AxisState {
    pub index: i32,
    pub value: f64,
    pub script_value: f64,
    pub motion_provider_value: f64,
    pub transition_value: f64,
    pub speed: f64,
    pub inside_gap: bool,
    pub sync_time: f64,
    pub auto_home_time: f64,
    pub auto_home_start_value: f64,
    pub is_dirty: bool,
    pub is_auto_homing: bool,
    pub is_speed_limited: bool,
    pub is_smart_limited: bool,
    pub event: Option<AxisEvent>,
    pub event_count: u64,
}

impl Default for AxisState {
    fn default() -> Self {
        Self {
            index: INVALID_INDEX,
            value: UNDEFINED,
            script_value: UNDEFINED,
            motion_provider_value: UNDEFINED,
            transition_value: UNDEFINED,
            speed: UNDEFINED,
            inside_gap: false,
            sync_time: 0.0,
            auto_home_time: 0.0,
            auto_home_start_value: UNDEFINED,
            is_dirty: false,
            is_auto_homing: false,
            is_speed_limited: false,
            is_smart_limited: false,
            event: None,
            event_count: 0,
        }
    }
}

impl AxisState {
    pub fn invalid(&self) -> bool {
        self.index == INVALID_INDEX
    }

    pub fn before_script(&self) -> bool {
        self.index == BEFORE_SCRIPT_INDEX
    }

    pub fn after_script(&self) -> bool {
        self.index == AFTER_SCRIPT_INDEX
    }

    pub fn inside_script(&self) -> bool {
        inside_script(self.index)
    }
}

pub(super) fn inside_script(index: i32) -> bool {
    index >= 0 && index != AFTER_SCRIPT_INDEX
}

pub(super) fn value_changed(last: f64, current: f64) -> bool {
    (last - current).abs() > 0.000001 || (current.is_finite() ^ last.is_finite())
}

/// These flags persist between updates in the original update context. BeginUpdate
/// resets the four values and index, rather than reconstructing the whole context.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct UpdateContext {
    pub index: i32,
    pub value: f64,
    pub script: f64,
    pub provider: f64,
    pub transition: f64,
    pub inside_gap: bool,
    pub auto_homing: bool,
    pub speed_limited: bool,
    pub smart_limited: bool,
}

impl UpdateContext {
    pub fn begin(&mut self, state: &AxisState) {
        self.index = state.index;
        self.value = UNDEFINED;
        self.script = UNDEFINED;
        self.provider = UNDEFINED;
        self.transition = UNDEFINED;
    }
}
