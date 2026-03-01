use std::{error::Error, sync::Arc};

use serde::Deserialize;
use serde_json::{Value, json};

use super::{Engine, ScriptChange, ScriptChangeError};
use crate::{
    axis::AxisId,
    keyframes::{Keyframe, Keyframes},
    media::{MediaContext, PathType, ResourceInfo},
    script::{Origin, Resource},
    text::ClrString,
};

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase", deny_unknown_fields)]
struct Metadata {
    #[serde(rename = "Type")]
    kind: i32,
    original_path: Option<Vec<u16>>,
    modified_path: Option<Vec<u16>>,
    source: Option<Vec<u16>>,
    name: Option<Vec<u16>>,
    context: Option<i32>,
}

fn resource(value: &Value) -> TestResult<Option<Arc<ResourceInfo<MediaContext>>>> {
    if value.is_null() {
        return Ok(None);
    }
    let value: Metadata = serde_json::from_value(value.clone())?;
    Ok(Some(Arc::new(ResourceInfo {
        path_type: PathType::from_raw(value.kind),
        original_path: value.original_path.map(ClrString::from_utf16),
        modified_path: value.modified_path.map(ClrString::from_utf16),
        source: value.source.map(ClrString::from_utf16),
        name: value.name.map(ClrString::from_utf16),
        context: value.context.map(|id| Arc::new(id) as Arc<MediaContext>),
    })))
}

fn context(engine: &Engine) -> Option<i32> {
    engine
        .media_resource
        .as_ref()?
        .context
        .as_ref()?
        .downcast_ref::<i32>()
        .copied()
}

fn observe(
    engine: &mut Engine,
    change: ScriptChange,
    mode: &str,
    events: &mut Vec<Value>,
) -> Result<(), &'static str> {
    events.push(json!({
        "Axis":change.axis,
        "Name":change.script.as_ref().and_then(|script| script.origin.name.as_ref()).map(|text|text.as_str().unwrap_or_else(||panic!("UTF-8 fixture produced unpaired text"))),
        "Linked":change.linked, "MediaContext":context(engine), "Bypass":engine.sync_bypass,
    }));
    if mode == "observer-reenters" {
        engine.media_resource = None;
    }
    if mode == "observer-nested-path" && change.axis == AxisId::STROKE && change.script.is_none() {
        let path = ClrString::from("mfp-fixture-media-inner.ext");
        let resource = Arc::new(ResourceInfo {
            path_type: PathType::FILE,
            modified_path: None,
            original_path: Some(path.clone()),
            source: Some("".into()),
            name: Some(path),
            context: Some(Arc::new(99_i32) as Arc<MediaContext>),
        });
        engine
            .media_resource_changed(
                Some(resource),
                false,
                &mut |engine, change| observe(engine, change, mode, events),
                &mut |_, _| Ok(()),
            )
            .map_err(|_| "Fixture nested path failure")?;
    }
    if mode == "observer-forwards-linked"
        && change.axis == AxisId::STROKE
        && change.script.is_none()
    {
        let script = engine.axes[3].script.clone();
        let target = engine.axes[1].id;
        engine
            .set_script(target, script, &mut |engine, change| {
                observe(engine, change, mode, events)
            })
            .map_err(|_| "Fixture nested script failure")?;
        engine.axes[1].settings.lock_script = true;
    }
    if mode == "observer-throws" {
        Err("Fixture observer failure")
    } else {
        Ok(())
    }
}

fn snapshot(engine: &Engine, events: &[Value], reloads: &[Value], error: Option<&str>) -> Value {
    let bits = |value: f64| format!("{:016x}", value.to_bits());
    let units = |value: &Option<ClrString>| {
        value
            .as_ref()
            .map(|value| value.utf16_units().collect::<Vec<_>>())
    };
    json!({
        "Error":error, "Media":engine.media_resource.as_ref().map(|resource| json!({
            "Type":resource.path_type.raw(), "OriginalPath":units(&resource.original_path),
            "ModifiedPath":units(&resource.modified_path), "Source":units(&resource.source),
            "Name":units(&resource.name), "Context":context(engine),
        })),
        "Bypass":engine.sync_bypass, "Playing":engine.playing,
        "Position":bits(engine.media_position), "Internal":bits(engine.internal_media_position),
        "Duration":bits(engine.media_duration), "Speed":bits(engine.playback_speed),
        "LoopStart":engine.media_loop.start().map(bits), "LoopEnd":engine.media_loop.end().map(bits),
        "Events":events, "Reloads":reloads,
        "Axes":engine.axes().iter().map(|axis| json!({
            "Axis":axis.id, "Name":axis.script.as_ref().and_then(|script| script.origin.name.as_ref()).map(|text|text.as_str().unwrap_or_else(||panic!("UTF-8 fixture produced unpaired text"))),
            "Linked":axis.script.as_ref().is_some_and(|script| script.is_linked()), "Index":axis.state.index, "Sync":bits(axis.state.sync_time),
        })).collect::<Vec<_>>(),
    })
}

#[test]
fn original_media_changes_preserve_identity_order_reentrancy_and_partial_failures() -> TestResult {
    let fixture: Value = serde_json::from_str(include_str!(
        "../../../../../parity/fixtures/upstream-engine.json"
    ))?;
    let cases = fixture["Engine"]["MediaLifecycle"]
        .as_array()
        .ok_or("missing media lifecycle")?;
    assert_eq!(cases.len(), 18);
    for case in cases {
        let mode = case["Mode"].as_str().ok_or("missing fixture mode")?;
        let mut engine = Engine::new(
            ["L0", "L1", "L2", "R0", "R1", "R2", "V0", "A0", "A1", "A2"]
                .map(|id| {
                    Ok((
                        id.parse::<AxisId>()?,
                        if id.starts_with('V') { 0.0 } else { 0.5 },
                    ))
                })
                .into_iter()
                .collect::<TestResult<Vec<_>>>()?,
        )?;
        engine.sync.on_media_resource_changed = case["Sync"].as_bool().ok_or("missing sync")?;
        let script = Arc::new(Resource {
            origin: Origin::new(Some("seed"), Some("oracle")),
            keyframes: Some(Arc::new(Keyframes::from_frames([
                Keyframe::new(0.0, 0.2),
                Keyframe::new(1.0, 0.8),
            ]))),
            ..Resource::default()
        });
        if mode == "locked" {
            engine.axes[0].settings.lock_script = true;
        }
        if matches!(mode, "linked" | "observer-forwards-linked") {
            engine.axes[3].settings.link_axis = Some(AxisId::STROKE);
        }
        let mut events = Vec::new();
        let mut reloads = Vec::new();
        for (index, step) in case["Steps"]
            .as_array()
            .ok_or("missing steps")?
            .iter()
            .enumerate()
        {
            let mut observer = |engine: &mut Engine, change: ScriptChange| {
                observe(engine, change, mode, &mut events)
            };
            let result = match step["Operation"].as_str().ok_or("missing operation")? {
                "seed" => {
                    engine.axes[0].script = Some(script.clone());
                    if mode == "observer-forwards-linked" {
                        engine.axes[3].script = Some(Arc::new(Resource::link_to(&script)));
                    }
                    engine.playing = true;
                    engine.media_duration = 30.0;
                    engine.playback_speed = 1.25;
                    engine.reset_media_clock(1.5);
                    engine.media_loop.set_start(Some(0.5));
                    engine.media_loop.set_end(Some(2.0));
                    for axis in &mut engine.axes {
                        axis.state.index = 123;
                        axis.state.sync_time = 0.25;
                    }
                    Ok(false)
                }
                "reset" => engine.media_reset(&mut observer),
                "path" => engine.media_resource_changed(
                    resource(&step["Resolved"])?,
                    step["Input"]["Reload"]
                        .as_bool()
                        .ok_or("missing reload input")?,
                    &mut observer,
                    &mut |engine, _| {
                        reloads.push(
                            json!({"MediaContext":context(engine), "Bypass":engine.sync_bypass}),
                        );
                        if mode == "reload-throws" {
                            return Err(ScriptChangeError::Observer("Fixture reload failure"));
                        }
                        if mode == "reload-reenters" {
                            engine.media_resource = None;
                        }
                        Ok(())
                    },
                ),
                other => return Err(format!("unknown media operation {other}").into()),
            };
            let error = match result {
                Ok(_) => None,
                Err(ScriptChangeError::Observer(_)) => Some("InvalidOperationException"),
                Err(ScriptChangeError::Engine(error)) => return Err(error.into()),
            };
            let mut expected = step.as_object().ok_or("missing step")?.clone();
            for field in ["Operation", "Input", "Resolved"] {
                expected.remove(field);
            }
            assert_eq!(
                snapshot(&engine, &events, &reloads, error),
                Value::Object(expected),
                "{mode}, step {index}"
            );
        }
    }
    Ok(())
}
