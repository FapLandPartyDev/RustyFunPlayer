//! Editable provider parameters. The runtime clock and current value belong to each generator.

use serde::{Deserialize, Serialize};

use crate::math::Interpolation;

use super::{AxisProviders, PatternKind, ProviderSettings, Random};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProviderKind {
    CustomCurve,
    LoopingScript,
    Pattern,
    Random,
}

impl ProviderKind {
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "Custom Curve" => Some(Self::CustomCurve),
            "Looping Script" => Some(Self::LoopingScript),
            "Pattern" => Some(Self::Pattern),
            "Random" => Some(Self::Random),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RandomParameters {
    pub octaves: i32,
    pub persistence: f64,
    pub lacunarity: f64,
}

impl Default for RandomParameters {
    fn default() -> Self {
        Self {
            octaves: 1,
            persistence: 1.0,
            lacunarity: 1.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CurveParameters {
    pub interpolation: Interpolation,
    pub duration: f64,
    pub looping: bool,
    pub sync_on_end: bool,
}

impl Default for CurveParameters {
    fn default() -> Self {
        Self {
            interpolation: Interpolation::Linear,
            duration: 10.0,
            looping: true,
            sync_on_end: true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProviderConfiguration {
    pub curve: ProviderSettings,
    pub curve_shape: CurveParameters,
    pub script: ProviderSettings,
    pub pattern: ProviderSettings,
    pub random: ProviderSettings,
    pub waveform: PatternKind,
    pub script_interpolation: Interpolation,
    pub noise: RandomParameters,
}

impl Default for ProviderConfiguration {
    fn default() -> Self {
        Self {
            curve: ProviderSettings::default(),
            curve_shape: CurveParameters::default(),
            script: ProviderSettings::default(),
            pattern: ProviderSettings::default(),
            random: ProviderSettings {
                speed: 0.3,
                ..ProviderSettings::default()
            },
            waveform: PatternKind::default(),
            script_interpolation: Interpolation::Pchip,
            noise: RandomParameters::default(),
        }
    }
}

impl ProviderConfiguration {
    pub fn settings(&self, kind: ProviderKind) -> ProviderSettings {
        match kind {
            ProviderKind::CustomCurve => self.curve,
            ProviderKind::LoopingScript => self.script,
            ProviderKind::Pattern => self.pattern,
            ProviderKind::Random => self.random,
        }
    }

    pub fn valid(&self) -> bool {
        [self.curve, self.script, self.pattern, self.random]
            .into_iter()
            .all(|settings| {
                settings.speed.is_finite()
                    && settings.speed >= 0.01
                    && (0.0..=1.0).contains(&settings.minimum)
                    && (0.0..=1.0).contains(&settings.maximum)
            })
            && (1.0..=60.0).contains(&self.curve_shape.duration)
            && (1..=Random::MAX_REALTIME_OCTAVES).contains(&self.noise.octaves)
            && self.noise.persistence.is_finite()
            && self.noise.persistence >= 0.01
            && (0.1..=2.0).contains(&self.noise.lacunarity)
    }
}

impl AxisProviders {
    pub fn configuration(&self) -> ProviderConfiguration {
        ProviderConfiguration {
            curve: self.curve.settings,
            curve_shape: CurveParameters {
                interpolation: self.curve.interpolation,
                duration: self.curve.duration(),
                looping: self.curve.is_looping(),
                sync_on_end: self.curve.sync_on_end,
            },
            script: self.script.settings,
            pattern: self.pattern.settings,
            random: self.random.settings,
            waveform: self.pattern.kind,
            script_interpolation: self.script.interpolation,
            noise: RandomParameters {
                octaves: self.random.octaves,
                persistence: self.random.persistence,
                lacunarity: self.random.lacunarity,
            },
        }
    }

    pub fn configure(&mut self, configuration: ProviderConfiguration) {
        self.curve.settings = configuration.curve;
        let shape = configuration.curve_shape;
        self.curve.interpolation = shape.interpolation;
        self.curve.set_looping(shape.looping);
        self.curve.sync_on_end = shape.sync_on_end;
        if self.curve.duration() != shape.duration {
            if let Some(points) = self.curve.points()
                && points.iter().any(|point| point.position > shape.duration)
            {
                let visible = points
                    .iter()
                    .copied()
                    .filter(|point| point.position <= shape.duration)
                    .collect::<Vec<_>>();
                self.curve.set_points(Some(visible));
            }
            self.curve.set_duration(shape.duration);
        }
        self.script.settings = configuration.script;
        self.script.interpolation = configuration.script_interpolation;
        self.pattern.settings = configuration.pattern;
        self.pattern.kind = configuration.waveform;
        self.random.settings = configuration.random;
        self.random.octaves = configuration.noise.octaves;
        self.random.persistence = configuration.noise.persistence;
        self.random.lacunarity = configuration.noise.lacunarity;
    }
}

/// Individual edits are applied by the playback owner in arrival order.
#[derive(Clone, Copy, Debug)]
pub enum ProviderEdit {
    Speed(ProviderKind, f64),
    Range(ProviderKind, [f64; 2]),
    Pattern(PatternKind),
    ScriptInterpolation(Interpolation),
    CurveInterpolation(Interpolation),
    CurveDuration(f64),
    CurveLooping(Option<bool>),
    CurveSyncOnEnd(bool),
    Octaves(i32),
    Persistence(f64),
    Lacunarity(f64),
}

impl ProviderEdit {
    pub fn kind(self) -> ProviderKind {
        match self {
            Self::Speed(kind, _) | Self::Range(kind, _) => kind,
            Self::Pattern(_) => ProviderKind::Pattern,
            Self::ScriptInterpolation(_) => ProviderKind::LoopingScript,
            Self::CurveInterpolation(_)
            | Self::CurveDuration(_)
            | Self::CurveLooping(_)
            | Self::CurveSyncOnEnd(_) => ProviderKind::CustomCurve,
            Self::Octaves(_) | Self::Persistence(_) | Self::Lacunarity(_) => ProviderKind::Random,
        }
    }
}

impl ProviderConfiguration {
    pub fn apply(&mut self, edit: ProviderEdit) {
        match edit {
            ProviderEdit::Speed(kind, speed) => self.common_mut(kind).speed = speed,
            ProviderEdit::Range(kind, [minimum, maximum]) => {
                let range = self.common_mut(kind);
                range.minimum = minimum;
                range.maximum = maximum;
            }
            ProviderEdit::Pattern(pattern) => self.waveform = pattern,
            ProviderEdit::ScriptInterpolation(interpolation) => {
                self.script_interpolation = interpolation
            }
            ProviderEdit::CurveInterpolation(mode) => self.curve_shape.interpolation = mode,
            ProviderEdit::CurveDuration(duration) => self.curve_shape.duration = duration,
            ProviderEdit::CurveLooping(looping) => {
                self.curve_shape.looping = looping.unwrap_or(!self.curve_shape.looping);
            }
            ProviderEdit::CurveSyncOnEnd(enabled) => self.curve_shape.sync_on_end = enabled,
            ProviderEdit::Octaves(octaves) => self.noise.octaves = octaves,
            ProviderEdit::Persistence(persistence) => self.noise.persistence = persistence,
            ProviderEdit::Lacunarity(lacunarity) => self.noise.lacunarity = lacunarity,
        }
    }

    fn common_mut(&mut self, kind: ProviderKind) -> &mut ProviderSettings {
        match kind {
            ProviderKind::CustomCurve => &mut self.curve,
            ProviderKind::LoopingScript => &mut self.script,
            ProviderKind::Pattern => &mut self.pattern,
            ProviderKind::Random => &mut self.random,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        axis::AxisId,
        playback::providers::{ProviderBank, ProviderError},
    };

    #[test]
    fn editing_a_pattern_preserves_its_phase_and_the_other_providers() -> Result<(), ProviderError>
    {
        let axis = AxisId::STROKE;
        let mut providers = ProviderBank::new([(axis, 1)])?;
        let provider = providers
            .axis_mut(axis)
            .ok_or(ProviderError::UnknownAxis(axis))?;
        provider.pattern.update(1.0);
        let before = provider.configuration();
        let mut configuration = before;
        configuration.apply(ProviderEdit::Range(ProviderKind::Pattern, [0.25, 0.75]));
        configuration.apply(ProviderEdit::Speed(ProviderKind::Pattern, 1.25));
        assert!(configuration.valid());
        provider.configure(configuration);
        provider.pattern.update(0.0);
        assert_eq!(provider.pattern.value(), 0.25);
        assert_eq!(provider.configuration().random, before.random);
        assert_eq!(provider.configuration().curve, before.curve);
        assert_eq!(provider.configuration().script, before.script);
        Ok(())
    }
}
