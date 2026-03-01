mod common;

use std::{collections::HashMap, error::Error, io};

use rfp_core::{
    axis::AxisId,
    output::{AxisOutputSettings, FixedOutputSettings, OutputError, TCodeOutput},
    tcode::TCode,
};
use serde::Deserialize;

use common::{assert_float, decode};

#[test]
fn duration_stretch_keeps_exact_ranges_and_respects_offloading() -> Result<(), Box<dyn Error>> {
    let mut output = TCodeOutput::new([(AxisId::STROKE, 0.5)], TCode::new(4)?)?;
    *output
        .settings_mut(AxisId::STROKE)
        .ok_or("missing stroke axis")? = AxisOutputSettings {
        minimum: 0.3,
        maximum: 0.7,
        enabled: true,
    };
    let mut settings = FixedOutputSettings {
        offload_elapsed_time: false,
        send_dirty_values_only: false,
        additional_elapsed_ms: 2.375,
    };
    output.sample_values(|_| Ok::<_, io::Error>(0.0))?;
    assert_eq!(output.prepare_fixed(0.010, settings)?, "L03000I13\n");
    output.acknowledge_fixed();
    output.sample_values(|_| Ok::<_, io::Error>(1.0))?;
    assert_eq!(output.prepare_fixed(0.010, settings)?, "L06999I13\n");
    output.acknowledge_fixed();

    settings.offload_elapsed_time = true;
    assert_eq!(output.prepare_fixed(0.010, settings)?, "L06999\n");
    output.acknowledge_fixed();
    settings.offload_elapsed_time = false;
    settings.additional_elapsed_ms = 0.0;
    assert_eq!(output.prepare_fixed(0.010, settings)?, "L06999I10\n");
    Ok(())
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Fixture {
    precision: u8,
    cases: Vec<Case>,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Case {
    name: String,
    steps: Vec<Step>,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Step {
    elapsed: String,
    values: Vec<String>,
    settings: Vec<Settings>,
    send_dirty_values_only: bool,
    offload_elapsed_time: bool,
    disable_during_write: Option<AxisId>,
    change_after_sampling: bool,
    fail_at: Option<AxisId>,
    fail_write: bool,
    polled_axis: Option<AxisId>,
    polled_target: String,
    error: Option<String>,
    writes: Vec<String>,
    reads: Vec<AxisId>,
    cached: Vec<Cached>,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Settings {
    axis: AxisId,
    enabled: bool,
    minimum: String,
    maximum: String,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Cached {
    axis: AxisId,
    current: String,
    last_sent: String,
}

#[test]
fn output_mapping_filtering_and_write_commit_match_original() -> Result<(), Box<dyn Error>> {
    run_original_output_traces(false)?;
    run_original_output_traces(true)
}

fn run_original_output_traces(live: bool) -> Result<(), Box<dyn Error>> {
    for text in [
        include_str!("../../../parity/fixtures/upstream-output-3.json"),
        include_str!("../../../parity/fixtures/upstream-output-4.json"),
    ] {
        let fixture: Fixture = serde_json::from_str(text)?;
        for case in fixture.cases {
            let first = case.steps.first().ok_or("empty output fixture")?;
            let definitions = first.settings.iter().map(|settings| {
                (
                    settings.axis,
                    if settings.axis.as_bytes()[0] == b'V' {
                        0.0
                    } else {
                        0.5
                    },
                )
            });
            let mut output = TCodeOutput::new(definitions, TCode::new(fixture.precision)?)?;
            for (index, step) in case.steps.into_iter().enumerate() {
                let mut external = HashMap::new();
                for settings in &step.settings {
                    let settings_value = AxisOutputSettings {
                        minimum: decode(&settings.minimum)?,
                        maximum: decode(&settings.maximum)?,
                        enabled: settings.enabled,
                    };
                    external.insert(settings.axis, settings_value);
                    *output
                        .settings_mut(settings.axis)
                        .ok_or("unknown output settings")? = settings_value;
                }
                let mut reads = Vec::new();
                let elapsed = decode(&step.elapsed)?;
                let prepared = if let Some(axis) = step.polled_axis {
                    output
                        .prepare_polled(axis, decode(&step.polled_target)?, elapsed)
                        .map(str::to_owned)
                        .map_err(|error| io::Error::other(error.to_string()))
                } else {
                    let values = step
                        .values
                        .iter()
                        .map(|value| decode(value))
                        .collect::<Result<Vec<_>, _>>()?;
                    let read = |axis| {
                        reads.push(axis);
                        if Some(axis) == step.fail_at {
                            return Err(io::Error::other("provider"));
                        }
                        let position = step
                            .settings
                            .iter()
                            .position(|settings| settings.axis == axis)
                            .ok_or_else(|| io::Error::other("missing value"))?;
                        Ok(values[position])
                    };
                    let sampled = if live {
                        output.sample_values_with_ranges(read, |axis| {
                            let settings = external[&axis];
                            (settings.minimum, settings.maximum)
                        })
                    } else {
                        output.sample_values(read)
                    };
                    match sampled {
                        Err(error) => Err(match error {
                            OutputError::Value { .. } => io::Error::other("provider"),
                            error => io::Error::other(error.to_string()),
                        }),
                        Ok(()) => {
                            if step.change_after_sampling {
                                output
                                    .settings_mut(step.settings[0].axis)
                                    .ok_or("missing input-phase axis")?
                                    .enabled = false;
                                let settings = output
                                    .settings_mut(step.settings[1].axis)
                                    .ok_or("missing input-phase range")?;
                                settings.minimum = 0.2;
                                settings.maximum = 0.8;
                                external
                                    .get_mut(&step.settings[0].axis)
                                    .ok_or("missing live input-phase axis")?
                                    .enabled = false;
                                let settings = external
                                    .get_mut(&step.settings[1].axis)
                                    .ok_or("missing live input-phase range")?;
                                settings.minimum = 0.2;
                                settings.maximum = 0.8;
                            }
                            let settings = FixedOutputSettings {
                                offload_elapsed_time: step.offload_elapsed_time,
                                send_dirty_values_only: step.send_dirty_values_only,
                                additional_elapsed_ms: 0.0,
                            };
                            let command = if live {
                                output.prepare_fixed_with_enabled(elapsed, settings, |axis| {
                                    external[&axis].enabled
                                })
                            } else {
                                output.prepare_fixed(elapsed, settings)
                            };
                            command
                                .map(str::to_owned)
                                .map_err(|error| io::Error::other(error.to_string()))
                        }
                    }
                };
                let mut writes = Vec::new();
                let error = match prepared {
                    Err(error) => Some(error.to_string()),
                    Ok(command) if command.is_empty() => None,
                    Ok(command) => {
                        writes.push(command);
                        if let Some(axis) = step.disable_during_write {
                            output
                                .settings_mut(axis)
                                .ok_or("missing write-time axis")?
                                .enabled = false;
                            external
                                .get_mut(&axis)
                                .ok_or("missing live write-time axis")?
                                .enabled = false;
                        }
                        if step.fail_write {
                            Some("write".into())
                        } else {
                            if step.polled_axis.is_none() {
                                if live {
                                    output.acknowledge_fixed_with_enabled(|axis| {
                                        external[&axis].enabled
                                    });
                                } else {
                                    output.acknowledge_fixed();
                                }
                            }
                            None
                        }
                    }
                };
                let context = format!(
                    "{}, precision {}, step {index}, live {live}",
                    case.name, fixture.precision
                );
                assert_eq!(error, step.error, "{context}");
                assert_eq!(reads, step.reads, "{context}");
                assert_eq!(writes, step.writes, "{context}");
                for expected in step.cached {
                    let (current, last) = output
                        .cached_values(expected.axis)
                        .ok_or("missing cached axis")?;
                    assert_float(current, decode(&expected.current)?, &context);
                    assert_float(last, decode(&expected.last_sent)?, &context);
                }
            }
        }
    }
    Ok(())
}
