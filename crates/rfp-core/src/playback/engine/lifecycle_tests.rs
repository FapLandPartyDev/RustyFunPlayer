use std::{collections::HashMap, error::Error, sync::Arc};

use serde::Deserialize;
use serde_json::Value;

use super::{Engine, ScriptChange, ScriptChangeError};
use crate::{
    axis::AxisId,
    keyframes::{Keyframe, Keyframes},
    script::{Origin, Resource},
};

type TestResult<T = ()> = Result<T, Box<dyn Error>>;
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Fixture {
    engine: EngineFixture,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct EngineFixture {
    lifecycle: Vec<Case>,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Case {
    steps: Vec<Step>,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Step {
    operation: String,
    input: Value,
    error: Option<String>,
    position: String,
    internal: String,
    playing: bool,
    speed: String,
    duration: String,
    loop_start: Option<String>,
    loop_end: Option<String>,
    events: Vec<Event>,
    axes: Vec<Axis>,
}
#[derive(Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "PascalCase")]
struct Event {
    axis: AxisId,
    resource: usize,
    linked: bool,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Axis {
    axis: AxisId,
    resource: usize,
    frames: usize,
    linked: bool,
    name: Option<String>,
    index: i32,
    sync: String,
}

#[derive(Default)]
struct Identities {
    next: usize,
    ids: HashMap<(u8, usize), usize>,
    // Retain old objects, as the C# reference-keyed dictionary does. Freed address
    // reuse must never collapse two different resource identities in this test.
    resources: Vec<Arc<Resource>>,
    frames: Vec<Arc<Keyframes>>,
}
impl Identities {
    fn id(&mut self, kind: u8, address: usize) -> usize {
        *self.ids.entry((kind, address)).or_insert_with(|| {
            self.next += 1;
            self.next
        })
    }
    fn resource(&mut self, resource: Option<&Arc<Resource>>) -> usize {
        let Some(resource) = resource else {
            return 0;
        };
        self.resources.push(resource.clone());
        self.id(0, Arc::as_ptr(resource) as usize)
    }
    fn frames(&mut self, frames: Option<&Arc<Keyframes>>) -> usize {
        let Some(frames) = frames else {
            return 0;
        };
        self.frames.push(frames.clone());
        self.id(1, Arc::as_ptr(frames) as usize)
    }
}
fn string(value: &Value) -> TestResult<&str> {
    value.as_str().ok_or("missing string".into())
}
fn decode(bits: &str) -> TestResult<f64> {
    Ok(f64::from_bits(u64::from_str_radix(bits, 16)?))
}
fn number(value: &Value) -> TestResult<f64> {
    decode(string(value)?)
}
fn boolean(value: &Value) -> TestResult<bool> {
    value.as_bool().ok_or("missing boolean".into())
}
fn compare(actual: f64, expected: &str, context: &str) -> TestResult {
    assert_eq!(actual.to_bits(), decode(expected)?.to_bits(), "{context}");
    Ok(())
}

#[test]
fn clock_and_script_notifications_match_original_order_and_partial_state() -> TestResult {
    let fixture: Fixture = serde_json::from_str(include_str!(
        "../../../../../parity/fixtures/upstream-engine.json"
    ))?;
    for (case_index, case) in fixture.engine.lifecycle.into_iter().enumerate() {
        let definitions = ["L0", "L1", "L2", "R0", "R1", "R2", "V0", "A0", "A1", "A2"]
            .into_iter()
            .map(|name| Ok((name.parse()?, if name == "V0" { 0.0 } else { 0.5 })))
            .collect::<TestResult<Vec<_>>>()?;
        let mut engine = Engine::new(definitions)?;
        let frames = Arc::new(Keyframes::from_frames([
            Keyframe::new(0.0, 0.2),
            Keyframe::new(1.0, 0.8),
        ]));
        let resources = ["A", "B", "C", "D"]
            .into_iter()
            .map(|name| {
                (
                    name,
                    Arc::new(Resource {
                        origin: Origin::new(
                            Some(if matches!(name, "A" | "B") {
                                "same"
                            } else {
                                name
                            }),
                            Some("oracle"),
                        ),
                        keyframes: Some(frames.clone()),
                        ..Resource::default()
                    }),
                )
            })
            .collect::<HashMap<_, _>>();
        let mut identities = Identities::default();
        let mut changes = Vec::new();
        let mut observer_throws = false;
        for (step_index, step) in case.steps.into_iter().enumerate() {
            let mut observer = |_: &mut Engine, change: ScriptChange| {
                changes.push(change);
                if observer_throws {
                    Err("Fixture script observer failure")
                } else {
                    Ok(())
                }
            };
            let context = format!("case {case_index}, step {step_index} ({})", step.operation);
            let mut error = None;
            match step.operation.as_str() {
                "initial" => {}
                "position" => {
                    engine.media_position_changed(
                        number(&step.input[0])?,
                        boolean(&step.input[1])?,
                    )?;
                }
                "playing" => engine.media_playing_changed(boolean(&step.input)?)?,
                "speed" => engine.playback_speed = number(&step.input)?,
                "reset" => engine.invalidate_media_state(),
                "loop" => {
                    engine.media_loop.set_start(Some(number(&step.input[0])?));
                    engine.media_loop.set_end(Some(number(&step.input[1])?));
                }
                "sync" => {
                    let axes = step.input[1]
                        .as_array()
                        .map(|axes| {
                            axes.iter()
                                .map(|axis| Ok(string(axis)?.parse()?))
                                .collect::<TestResult<Vec<AxisId>>>()
                        })
                        .transpose()?;
                    engine.reset_sync(boolean(&step.input[0])?, axes.as_deref())?;
                }
                "script" => {
                    let resource = if step.input[1].is_null() {
                        None
                    } else {
                        Some(resources[string(&step.input[1])?].clone())
                    };
                    if let Err(failure) =
                        engine.set_script(string(&step.input[0])?.parse()?, resource, &mut observer)
                    {
                        match failure {
                            ScriptChangeError::Observer(_) => {
                                error = Some("InvalidOperationException")
                            }
                            ScriptChangeError::Engine(failure) => return Err(failure.into()),
                        }
                    }
                }
                "link" => {
                    let id = string(&step.input[0])?.parse()?;
                    engine
                        .axis_mut(id)
                        .ok_or("missing link axis")?
                        .settings
                        .link_axis = if step.input[1].is_null() {
                        None
                    } else {
                        Some(string(&step.input[1])?.parse()?)
                    };
                }
                "refresh" => engine.refresh_link(string(&step.input)?.parse()?, &mut observer)?,
                "lock" | "priority" => {
                    let axis = engine
                        .axis_mut(string(&step.input[0])?.parse()?)
                        .ok_or("missing settings axis")?;
                    if step.operation == "lock" {
                        axis.settings.lock_script = boolean(&step.input[1])?;
                    } else {
                        axis.settings.link_axis_has_priority = boolean(&step.input[1])?;
                    }
                }
                "bypass" => engine.sync_bypass = boolean(&step.input)?,
                "seekSync" => engine.sync.on_seek = boolean(&step.input)?,
                "playSync" => engine.sync.on_media_play_pause = boolean(&step.input)?,
                "observerThrows" => observer_throws = boolean(&step.input)?,
                _ => return Err(format!("unknown lifecycle operation: {}", step.operation).into()),
            }
            assert_eq!(error, step.error.as_deref(), "{context}: error");
            compare(engine.media_position, &step.position, &context)?;
            compare(engine.internal_media_position, &step.internal, &context)?;
            compare(engine.playback_speed, &step.speed, &context)?;
            compare(engine.media_duration, &step.duration, &context)?;
            assert_eq!(engine.playing, step.playing, "{context}: playing");
            assert_eq!(
                engine.media_loop.start().map(f64::to_bits),
                step.loop_start
                    .as_deref()
                    .map(decode)
                    .transpose()?
                    .map(f64::to_bits),
                "{context}: loop start"
            );
            assert_eq!(
                engine.media_loop.end().map(f64::to_bits),
                step.loop_end
                    .as_deref()
                    .map(decode)
                    .transpose()?
                    .map(f64::to_bits),
                "{context}: loop end"
            );
            let events = changes
                .iter()
                .map(|change| Event {
                    axis: change.axis,
                    resource: identities.resource(change.script.as_ref()),
                    linked: change.linked,
                })
                .collect::<Vec<_>>();
            assert_eq!(events, step.events, "{context}: ordered publications");
            for expected in step.axes {
                let axis = engine.axis(expected.axis).ok_or("missing snapshot axis")?;
                assert_eq!(
                    identities.resource(axis.script.as_ref()),
                    expected.resource,
                    "{context}: {} resource identity",
                    expected.axis
                );
                assert_eq!(
                    identities.frames(
                        axis.script
                            .as_ref()
                            .and_then(|script| script.keyframes.as_ref())
                    ),
                    expected.frames,
                    "{context}: shared keyframes"
                );
                assert_eq!(
                    engine.script_is_linked(expected.axis)?,
                    expected.linked,
                    "{context}: linked type"
                );
                assert_eq!(
                    axis.script
                        .as_ref()
                        .and_then(|script| script.origin.name.as_ref())
                        .cloned(),
                    expected.name.as_deref().map(crate::text::ClrString::from),
                    "{context}: name"
                );
                assert_eq!(axis.state.index, expected.index, "{context}: index");
                compare(axis.state.sync_time, &expected.sync, &context)?;
            }
        }
    }
    Ok(())
}
