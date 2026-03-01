use std::error::Error;

use serde::Deserialize;
use serde_json::Value;

use super::*;
use crate::{
    axis::AxisId,
    keyframes::{Keyframe, Keyframes},
    math::Interpolation,
    script::read_funscript,
};

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Fixture {
    engine: EngineFixture,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct EngineFixture {
    motion: Vec<Case>,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Case {
    kind: String,
    seed: String,
    steps: Vec<Step>,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Step {
    operation: String,
    input: Value,
    error: Option<String>,
    value: String,
    time: String,
    index: Option<isize>,
    playing: Option<bool>,
    pending_refresh: Option<bool>,
    frames: Option<Vec<[String; 2]>>,
    sync_requests: usize,
    sync_values: Vec<String>,
}

enum Provider {
    Random(Random),
    Pattern(Pattern),
    Curve(CustomCurve),
    Script(LoopingScript),
}

impl Provider {
    fn settings(&mut self) -> &mut ProviderSettings {
        match self {
            Self::Random(provider) => &mut provider.settings,
            Self::Pattern(provider) => &mut provider.settings,
            Self::Curve(provider) => &mut provider.settings,
            Self::Script(provider) => &mut provider.settings,
        }
    }
    fn value(&self) -> f64 {
        match self {
            Self::Random(provider) => provider.value(),
            Self::Pattern(provider) => provider.value(),
            Self::Curve(provider) => provider.value(),
            Self::Script(provider) => provider.value(),
        }
    }
    fn time(&self) -> f64 {
        match self {
            Self::Random(provider) => provider.time,
            Self::Pattern(provider) => provider.time,
            Self::Curve(provider) => provider.time,
            Self::Script(provider) => provider.time,
        }
    }
    fn frames(&self) -> Option<&Keyframes> {
        match self {
            Self::Curve(provider) => provider.keyframes.as_ref(),
            Self::Script(provider) => provider
                .script
                .as_ref()
                .and_then(|script| script.keyframes.as_deref()),
            _ => None,
        }
    }
    fn apply(
        &mut self,
        step: &Step,
        sync_values: &mut Vec<String>,
        sync_throws: &mut bool,
    ) -> Result<Option<&'static str>, Box<dyn Error>> {
        match step.operation.as_str() {
            "syncThrows" => *sync_throws = step.input.as_bool().ok_or("missing throw boolean")?,
            "syncOnEnd" => {
                if let Self::Curve(provider) = self {
                    provider.sync_on_end = step.input.as_bool().ok_or("missing sync boolean")?;
                } else {
                    return Err("sync operation on another provider".into());
                }
            }
            "speed" => self.settings().speed = number(&step.input)?,
            "range" => {
                self.settings().minimum = number(&step.input[0])?;
                self.settings().maximum = number(&step.input[1])?;
            }
            "noise" => {
                if let Self::Random(provider) = self {
                    provider.octaves = number(&step.input[0])? as i32;
                    provider.persistence = number(&step.input[1])?;
                    provider.lacunarity = number(&step.input[2])?;
                } else {
                    return Err("noise operation on another provider".into());
                }
            }
            "pattern" => {
                if let Self::Pattern(provider) = self {
                    provider.kind =
                        match step.input.as_i64().ok_or("missing pattern integer")? as i32 {
                            0 => PatternKind::Triangle,
                            1 => PatternKind::Sine,
                            2 => PatternKind::DoubleBounce,
                            3 => PatternKind::SharpBounce,
                            4 => PatternKind::Saw,
                            5 => PatternKind::Square,
                            unknown => PatternKind::Unknown(unknown),
                        };
                } else {
                    return Err("pattern operation on another provider".into());
                }
            }
            "interpolation" => {
                let interpolation = match step.input.as_str().ok_or("missing interpolation")? {
                    "Linear" => Interpolation::Linear,
                    "Pchip" => Interpolation::Pchip,
                    "Makima" => Interpolation::Makima,
                    "Step" => Interpolation::Step,
                    _ => return Err("unknown interpolation".into()),
                };
                match self {
                    Self::Curve(provider) => provider.interpolation = interpolation,
                    Self::Script(provider) => provider.interpolation = interpolation,
                    _ => return Err("interpolation operation on another provider".into()),
                }
            }
            "points" => {
                if let Self::Curve(provider) = self {
                    let points = step
                        .input
                        .as_array()
                        .map(|points| {
                            points
                                .iter()
                                .map(|point| {
                                    Ok(Keyframe::new(number(&point[0])?, number(&point[1])?))
                                })
                                .collect::<Result<Vec<_>, Box<dyn Error>>>()
                        })
                        .transpose()?;
                    provider.set_points(points);
                } else {
                    return Err("points operation on another provider".into());
                }
            }
            "duration" => {
                if let Self::Curve(provider) = self {
                    provider.set_duration(number(&step.input)?);
                } else {
                    return Err("duration operation on another provider".into());
                }
            }
            "looping" => {
                if let Self::Curve(provider) = self {
                    provider.set_looping(step.input.as_bool().ok_or("missing looping boolean")?);
                } else {
                    return Err("looping operation on another provider".into());
                }
            }
            "reset" => {
                if let Self::Curve(provider) = self {
                    provider.reset();
                } else {
                    return Err("reset operation on another provider".into());
                }
            }
            "source" => {
                if let Self::Script(provider) = self {
                    let axes = ["L0", "L1", "L2", "R0", "R1", "R2", "V0", "A0", "A1", "A2"]
                        .into_iter()
                        .map(str::parse)
                        .collect::<Result<Vec<AxisId>, _>>()?;
                    let script =
                        read_funscript(step.input.as_str().ok_or("missing source")?, &axes).ok();
                    return Ok(match provider.load(script) {
                        Ok(()) => None,
                        Err(ScriptLoadError::MissingKeyframes) => Some("NullReferenceException"),
                        Err(ScriptLoadError::EmptyKeyframes) => Some("ArgumentOutOfRangeException"),
                    });
                } else {
                    return Err("source operation on another provider".into());
                }
            }
            "update" => {
                let elapsed = number(&step.input)?;
                match self {
                    Self::Pattern(provider) => provider.update(elapsed),
                    Self::Script(provider) => provider.update(elapsed),
                    Self::Random(provider) => {
                        if provider.update(elapsed).is_err() {
                            return Ok(Some("IndexOutOfRangeException"));
                        }
                    }
                    Self::Curve(provider) => match provider.update(elapsed, |provider| {
                        sync_values.push(format!("{:016x}", provider.value().to_bits()));
                        if *sync_throws {
                            Err("Fixture sync observer failure")
                        } else {
                            Ok(())
                        }
                    }) {
                        Ok(()) => {}
                        Err(CurveUpdateError::InvalidDuration(_)) => {
                            return Ok(Some("ArgumentException"));
                        }
                        Err(CurveUpdateError::Sync(_)) => {
                            return Ok(Some("InvalidOperationException"));
                        }
                    },
                }
            }
            _ => return Err(format!("unknown operation {}", step.operation).into()),
        }
        Ok(None)
    }
}

fn decode(bits: &str) -> Result<f64, std::num::ParseIntError> {
    Ok(f64::from_bits(u64::from_str_radix(bits, 16)?))
}
fn number(input: &Value) -> Result<f64, Box<dyn Error>> {
    Ok(decode(input.as_str().ok_or("missing number bit string")?)?)
}

/// The traces come from .NET on Linux x86_64, whose `Math.Sin`, `Math.Cos`
/// and `Math.Pow` call glibc, like `f64::sin`, `f64::cos` and `f64::powf`
/// here. Pattern values pass through them. macOS's libm rounds some
/// arguments one ULP away from glibc (in the case checked, glibc was the
/// correctly rounded one), as .NET on macOS would too, and the bounce
/// patterns' cancellation magnifies that.
/// Only there may pattern values differ, by at most 1e-12 (the fixture's
/// largest difference is 6.4e-16). Their time and every other provider stay
/// bit-exact.
fn system_libm_rounds_differently() -> bool {
    cfg!(target_os = "macos")
}

fn nearly_equal(actual: f64, expected: f64) -> bool {
    actual.to_bits() == expected.to_bits()
        || (actual - expected).abs() <= 1e-12 * expected.abs().max(1.0)
}

#[test]
fn motion_generators_match_original_state_and_configuration_transitions()
-> Result<(), Box<dyn Error>> {
    let fixture: Fixture = serde_json::from_str(include_str!(
        "../../../../../parity/fixtures/upstream-engine.json"
    ))?;
    for (case_index, case) in fixture.engine.motion.into_iter().enumerate() {
        let mut provider = match case.kind.as_str() {
            "random" => Provider::Random(Random::new(case.seed.parse()?)),
            "pattern" => Provider::Pattern(Pattern::default()),
            "curve" => Provider::Curve(CustomCurve::default()),
            "script" => Provider::Script(LoopingScript::default()),
            _ => return Err("unknown provider kind".into()),
        };
        let mut sync_values = Vec::new();
        let mut sync_throws = false;
        for (step_index, step) in case.steps.into_iter().enumerate() {
            let context = format!(
                "{} case {case_index}, step {step_index} ({})",
                case.kind, step.operation
            );
            let error = provider.apply(&step, &mut sync_values, &mut sync_throws)?;
            assert_eq!(error, step.error.as_deref(), "{context}: error");
            let expected = decode(&step.value)?;
            if matches!(provider, Provider::Pattern(_)) && system_libm_rounds_differently() {
                assert!(
                    nearly_equal(provider.value(), expected),
                    "{context}: value {} != {expected}",
                    provider.value()
                );
            } else {
                assert_eq!(
                    provider.value().to_bits(),
                    expected.to_bits(),
                    "{context}: value"
                );
            }
            assert_eq!(
                provider.time().to_bits(),
                decode(&step.time)?.to_bits(),
                "{context}: time"
            );
            assert_eq!(
                sync_values.len(),
                step.sync_requests,
                "{context}: explicit sync events"
            );
            assert_eq!(
                sync_values, step.sync_values,
                "{context}: values visible in sync observers"
            );
            let index = match &provider {
                Provider::Curve(p) => Some(p.index),
                Provider::Script(p) => Some(p.index),
                _ => None,
            };
            assert_eq!(index, step.index, "{context}: index");
            let (playing, pending) = match &provider {
                Provider::Curve(p) => (Some(p.playing), Some(p.pending_refresh)),
                _ => (None, None),
            };
            assert_eq!(playing, step.playing, "{context}: playing");
            assert_eq!(pending, step.pending_refresh, "{context}: pending refresh");
            let frames = provider.frames().map(|frames| {
                frames
                    .iter()
                    .map(|frame| {
                        [
                            format!("{:016x}", frame.position.to_bits()),
                            format!("{:016x}", frame.value.to_bits()),
                        ]
                    })
                    .collect::<Vec<_>>()
            });
            assert_eq!(frames, step.frames, "{context}: refreshed keyframes");
        }
    }
    Ok(())
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct WovenFixture {
    cases: Vec<WovenCase>,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct WovenCase {
    steps: Vec<WovenStep>,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct WovenStep {
    operation: String,
    input: Value,
    error: Option<String>,
    value: String,
    time: String,
    pending: bool,
}

#[test]
fn woven_duration_setter_preserves_equal_values_nan_and_signed_zero() -> Result<(), Box<dyn Error>>
{
    let fixture: WovenFixture = serde_json::from_str(include_str!(
        "../../../../../parity/fixtures/upstream-woven.json"
    ))?;
    for (case_index, case) in fixture.cases.into_iter().enumerate() {
        let mut curve = CustomCurve::default();
        for (step_index, step) in case.steps.into_iter().enumerate() {
            let mut error = None;
            match step.operation.as_str() {
                "duration" => curve.set_duration(number(&step.input)?),
                "points" => {
                    curve.set_points(Some(vec![Keyframe::new(0.2, 0.1), Keyframe::new(0.8, 0.9)]))
                }
                "looping" => curve.set_looping(step.input.as_bool().ok_or("missing boolean")?),
                "update" => {
                    if let Err(failure) = curve.update(number(&step.input)?, |_| {
                        Ok::<_, std::convert::Infallible>(())
                    }) {
                        match failure {
                            CurveUpdateError::InvalidDuration(_) => {
                                error = Some("ArgumentException")
                            }
                            CurveUpdateError::Sync(never) => match never {},
                        }
                    }
                }
                operation => return Err(format!("unknown woven operation: {operation}").into()),
            }
            let context = format!(
                "woven case {case_index}, step {step_index}: {}",
                step.operation
            );
            assert_eq!(error, step.error.as_deref(), "{context}: error");
            assert_eq!(
                curve.value().to_bits(),
                decode(&step.value)?.to_bits(),
                "{context}: value"
            );
            assert_eq!(
                curve.time().to_bits(),
                decode(&step.time)?.to_bits(),
                "{context}: time"
            );
            assert_eq!(curve.pending_refresh, step.pending, "{context}: refresh");
        }
    }
    Ok(())
}
