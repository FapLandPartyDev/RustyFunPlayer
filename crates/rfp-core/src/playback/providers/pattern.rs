use std::f64::consts::PI;

use serde::{Deserialize, Serialize};

use super::ProviderSettings;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PatternKind {
    #[default]
    Triangle,
    Sine,
    DoubleBounce,
    SharpBounce,
    Saw,
    Square,
    /// JSON.NET permits enum integers outside the declared range; upstream returns zero.
    Unknown(i32),
}

#[derive(Debug, Default)]
pub struct Pattern {
    pub settings: ProviderSettings,
    pub kind: PatternKind,
    pub(super) time: f64,
    value: f64,
}

impl Pattern {
    pub fn value(&self) -> f64 {
        self.value
    }

    pub fn update(&mut self, elapsed: f64) {
        let t = (self.time % 4.0 / 4.0).clamp(0.0, 1.0);
        let value = match self.kind {
            PatternKind::Triangle => ((t * 2.0 - 1.5).abs() - 1.0).abs(),
            PatternKind::Sine => -(t * PI * 2.0).sin() / 2.0 + 0.5,
            PatternKind::DoubleBounce => {
                let x = t * PI * 2.0 - PI / 4.0;
                -(x.sin().powf(5.0) + x.cos().powf(5.0)) / 2.0 + 0.5
            }
            PatternKind::SharpBounce => {
                let x = (t + 0.41957) * PI / 2.0;
                let s = x.sin() * x.sin();
                let c = x.cos() * x.cos();
                let left = c - s;
                let right = s - c;
                // .NET Math.Max propagates NaN; f64::max instead selects the other operand.
                (if left.is_nan() || left > right {
                    left
                } else {
                    right
                })
                .sqrt()
            }
            PatternKind::Saw => t,
            PatternKind::Square => {
                if t < 0.5 {
                    1.0
                } else {
                    0.0
                }
            }
            PatternKind::Unknown(_) => 0.0,
        };
        self.value = self.settings.map(value);
        self.time += self.settings.speed * elapsed;
    }
}
