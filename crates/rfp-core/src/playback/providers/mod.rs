//! Stateful motion generators. Configuration refreshes retain the original timing.

mod bank;
mod configuration;
mod curve;
mod looping;
mod pattern;
mod random;

pub use bank::{AxisProviders, ProviderBank, ProviderError};
pub use configuration::{
    CurveParameters, ProviderConfiguration, ProviderEdit, ProviderKind, RandomParameters,
};
pub use curve::{CurveUpdateError, CustomCurve, InvalidCurveDuration, build_curve_frames};
pub use looping::{LoopingScript, ScriptLoadError};
pub use pattern::{Pattern, PatternKind};
pub use random::Random;

use crate::math;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct ProviderSettings {
    pub speed: f64,
    pub minimum: f64,
    pub maximum: f64,
}

impl Default for ProviderSettings {
    fn default() -> Self {
        Self {
            speed: 1.0,
            minimum: 0.0,
            maximum: 1.0,
        }
    }
}

impl ProviderSettings {
    fn map(&self, value: f64) -> f64 {
        math::lerp(self.minimum, self.maximum, math::unlerp(0.0, 1.0, value))
    }
}

#[cfg(test)]
mod bank_tests;
#[cfg(test)]
mod tests;
