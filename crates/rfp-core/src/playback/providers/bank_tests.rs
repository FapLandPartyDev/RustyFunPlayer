use std::{error::Error, sync::Arc};

use serde::Deserialize;

use crate::{
    axis::AxisId,
    keyframes::{Keyframe, Keyframes},
    playback::MotionProviders,
    script::Resource,
};

use super::{ProviderBank, ProviderError, Random};

#[test]
fn random_lattice_failure_preserves_motion_and_allows_correction() -> Result<(), ProviderError> {
    use crate::playback::OpenSimplex;

    let id = AxisId::STROKE;
    let mut bank = ProviderBank::new([(id, 1)])?;
    bank.update(id, "Random", 1.0, &mut |_| Ok(()))?;
    let before = bank.value(id)?;
    let random = &mut bank
        .axis_mut(id)
        .ok_or(ProviderError::UnknownAxis(id))?
        .random;
    random.octaves = Random::MAX_REALTIME_OCTAVES;
    random.lacunarity = 2.0;
    let time = random.time;
    assert!(
        OpenSimplex::new(1)
            .calculate_fractal(
                time,
                time,
                random.octaves,
                random.persistence,
                random.lacunarity,
            )
            .is_err()
    );
    bank.update(id, "Random", 1.0, &mut |_| Ok(()))?;
    assert_eq!(bank.value(id)?.to_bits(), before.to_bits());
    let random = &mut bank
        .axis_mut(id)
        .ok_or(ProviderError::UnknownAxis(id))?
        .random;
    assert_eq!(random.time.to_bits(), time.to_bits());
    random.octaves = 12;
    random.lacunarity = 1.0;
    bank.update(id, "Random", 1.0, &mut |_| Ok(()))?;
    assert_ne!(bank.value(id)?.to_bits(), before.to_bits());
    Ok(())
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Fixture {
    engine: Engine,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Engine {
    motion_manager: Manager,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Manager {
    seed: i64,
    steps: Vec<Step>,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Step {
    operation: String,
    axis: AxisId,
    name: Option<String>,
    elapsed: String,
    error: Option<String>,
    cached: Vec<String>,
    values: Vec<Vec<String>>,
    sync_values: Vec<String>,
}
fn bits(value: f64) -> String {
    format!("{:016x}", value.to_bits())
}

#[test]
fn a_saved_looping_file_publishes_no_motion_until_read() -> Result<(), ProviderError> {
    let axis = AxisId::STROKE;
    let mut bank = ProviderBank::new([(axis, 1)])?;
    bank.update(axis, "Looping Script", 0.5, &mut |_| Ok(()))?;
    assert_eq!(bank.value(axis)?, 0.0);
    bank.axis_mut(axis)
        .ok_or(ProviderError::UnknownAxis(axis))?
        .script
        .remember_source_file(Arc::new("waiting.funscript".into()));
    bank.update(axis, "Looping Script", 0.5, &mut |_| Ok(()))?;
    assert!(bank.value(axis)?.is_nan());
    Ok(())
}

#[test]
fn unavailable_looping_file_keeps_its_last_sample_after_switching_providers()
-> Result<(), Box<dyn Error>> {
    let axis = AxisId::STROKE;
    let mut bank = ProviderBank::new([(axis, 1)])?;
    let looping = &mut bank
        .axis_mut(axis)
        .ok_or(ProviderError::UnknownAxis(axis))?
        .script;
    looping.replace_file(
        Arc::new("working.funscript".into()),
        Resource {
            keyframes: Some(Arc::new(Keyframes::from_frames([
                Keyframe::new(0.0, 0.0),
                Keyframe::new(1.0, 0.0),
            ]))),
            ..Resource::default()
        },
    )?;
    bank.update(axis, "Looping Script", 0.5, &mut |_| Ok(()))?;
    let last = bank.value(axis)?;
    assert_eq!(last.to_bits(), 0.0_f64.to_bits());
    let looping = &mut bank
        .axis_mut(axis)
        .ok_or(ProviderError::UnknownAxis(axis))?
        .script;
    looping.remember_source_file(Arc::new("unavailable.funscript".into()));
    looping.load(None)?;
    bank.update(axis, "Pattern", 0.25, &mut |_| Ok(()))?;
    assert_ne!(bank.value(axis)?.to_bits(), last.to_bits());
    bank.update(axis, "Looping Script", 1.0, &mut |_| Ok(()))?;
    assert_eq!(bank.value(axis)?.to_bits(), last.to_bits());
    Ok(())
}

#[test]
fn manager_preserves_cached_values_independent_generators_and_sync_failure_state()
-> Result<(), Box<dyn Error>> {
    let fixture: Fixture = serde_json::from_str(include_str!(
        "../../../../../parity/fixtures/upstream-engine.json"
    ))?;
    let fixture = fixture.engine.motion_manager;
    let definitions = ["L0", "L1", "L2", "R0", "R1", "R2", "V0", "A0", "A1", "A2"]
        .into_iter()
        .enumerate()
        .map(|(index, name)| Ok((name.parse::<AxisId>()?, fixture.seed + index as i64)))
        .collect::<Result<Vec<_>, Box<dyn Error>>>()?;
    let mut bank = ProviderBank::new(definitions)?;
    let curve = &mut bank
        .axis_mut(AxisId::STROKE)
        .ok_or("missing stroke providers")?
        .curve;
    curve.set_duration(0.1);
    curve.set_points(Some(vec![Keyframe::new(0.0, 0.4), Keyframe::new(0.1, 0.6)]));
    curve.set_looping(false);
    let mut observer_throws = false;
    let mut sync_values = Vec::new();
    for (index, step) in fixture.steps.into_iter().enumerate() {
        let mut error = None;
        match step.operation.as_str() {
            "initial" => {}
            "throw" => observer_throws = true,
            "recover" => observer_throws = false,
            "reset" => bank
                .axis_mut(AxisId::STROKE)
                .ok_or("missing stroke providers")?
                .curve
                .reset(),
            "update" => {
                let elapsed = f64::from_bits(u64::from_str_radix(&step.elapsed, 16)?);
                let result = bank.update(
                    step.axis,
                    step.name.as_deref().ok_or("missing provider name")?,
                    elapsed,
                    &mut |curve| {
                        sync_values.push(bits(curve.value()));
                        if observer_throws {
                            Err(ProviderError::Synchronization(
                                "Fixture manager observer failure".into(),
                            ))
                        } else {
                            Ok(())
                        }
                    },
                );
                match result {
                    Ok(()) => {}
                    Err(ProviderError::Synchronization(_)) => {
                        error = Some("InvalidOperationException")
                    }
                    Err(failure) => return Err(failure.into()),
                }
            }
            operation => return Err(format!("unknown manager operation: {operation}").into()),
        }
        assert_eq!(error, step.error.as_deref(), "manager step {index}: error");
        let axes = [AxisId::STROKE, "R0".parse()?];
        let cached = axes
            .into_iter()
            .map(|axis| bank.value(axis).map(bits))
            .collect::<Result<Vec<_>, _>>()?;
        assert_eq!(cached, step.cached, "manager step {index}: cached values");
        let values = axes
            .into_iter()
            .map(|axis| {
                let providers = bank.axis(axis).ok_or("missing provider group")?;
                Ok([
                    providers.random.value(),
                    providers.pattern.value(),
                    providers.curve.value(),
                    providers.script.value(),
                ]
                .map(bits)
                .into_iter()
                .collect::<Vec<_>>())
            })
            .collect::<Result<Vec<_>, Box<dyn Error>>>()?;
        assert_eq!(values, step.values, "manager step {index}: generator state");
        assert_eq!(
            sync_values, step.sync_values,
            "manager step {index}: synchronous observer values"
        );
    }
    Ok(())
}
