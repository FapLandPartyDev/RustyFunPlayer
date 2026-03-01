mod common;

use std::{
    collections::{HashMap, HashSet},
    error::Error,
    sync::Arc,
};

use rfp_core::{
    axis::AxisId,
    keyframes::{Keyframe, Keyframes},
    math::Interpolation,
    playback::{
        AxisSettings, AxisState, Engine, EventKind, LimitPoint, MotionProviders, SmartLimitMode,
        SyncSettings,
    },
    script::Resource,
};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Map, Value};

use common::{assert_float, decode};

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Fixture {
    engine: Cases,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Cases {
    ticks: Vec<Case>,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Case {
    name: String,
    axes: Vec<AxisSetup>,
    sync: Map<String, Value>,
    global_offset: String,
    steps: Vec<Step>,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct AxisSetup {
    id: AxisId,
    default: String,
    settings: Map<String, Value>,
    frames: Option<Vec<Frame>>,
    initial: State,
}
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "PascalCase")]
struct Frame {
    position: String,
    value: String,
}
impl Frame {
    fn decode(&self) -> TestResult<Keyframe> {
        Ok(Keyframe::new(decode(&self.position)?, decode(&self.value)?))
    }
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Step {
    elapsed: String,
    position: Option<String>,
    playing: bool,
    speed: String,
    provider: String,
    operations: Vec<Operation>,
    dirty: bool,
    media_position: String,
    states: Vec<AxisExpectation>,
    provider_calls: Vec<ProviderCall>,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Operation {
    axis: AxisId,
    operation: String,
    arguments: Vec<String>,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct AxisExpectation {
    axis: AxisId,
    state: State,
    provider_updated: bool,
}
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "PascalCase")]
struct State {
    index: i32,
    value: String,
    script_value: String,
    motion_provider_value: String,
    transition_value: String,
    speed: String,
    inside_gap: bool,
    is_dirty: bool,
    is_auto_homing: bool,
    is_speed_limited: bool,
    is_smart_limited: bool,
    sync_time: String,
    auto_home_time: String,
    auto_home_start_value: String,
    event_count: u64,
    event: Option<Event>,
}
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "PascalCase")]
struct Event {
    kind: String,
    target: String,
    duration: String,
    speed_limit: Option<String>,
    from: Option<Frame>,
    to: Option<Frame>,
}
#[derive(Debug, Deserialize, PartialEq)]
#[serde(rename_all = "PascalCase")]
struct ProviderCall {
    axis: AxisId,
    name: String,
    elapsed: String,
}

#[derive(Default)]
struct Providers {
    values: HashMap<AxisId, f64>,
    next: f64,
    calls: Vec<ProviderCall>,
}
impl MotionProviders for Providers {
    fn update(
        &mut self,
        axis: AxisId,
        name: &str,
        elapsed: f64,
        _: &mut dyn FnMut(
            &mut rfp_core::playback::providers::CustomCurve,
        ) -> Result<(), rfp_core::playback::providers::ProviderError>,
    ) -> Result<(), rfp_core::playback::providers::ProviderError> {
        self.values.insert(axis, self.next);
        self.calls.push(ProviderCall {
            axis,
            name: name.into(),
            elapsed: format!("{:016x}", elapsed.to_bits()),
        });
        Ok(())
    }
    fn value(&self, axis: AxisId) -> Result<f64, rfp_core::playback::providers::ProviderError> {
        Ok(self
            .values
            .get(&axis)
            .copied()
            .unwrap_or(f64::from_bits(0xfff8_0000_0000_0000)))
    }
}

// The fixture's property names and exact float bits belong to the C# boundary.
// Explicit mapping keeps this adapter independent of production settings persistence.
fn take<T: DeserializeOwned>(values: &mut Map<String, Value>, name: &str) -> TestResult<T> {
    let value = values
        .remove(name)
        .ok_or_else(|| format!("missing oracle property {name}"))?;
    Ok(serde_json::from_value(value)?)
}

fn apply_settings(settings: &mut AxisSettings, mut values: Map<String, Value>) -> TestResult {
    macro_rules! scalar {
        ($($name:literal => $field:ident),* $(,)?) => { $(settings.$field = take(&mut values, $name)?;)* };
    }
    macro_rules! number {
        ($($name:literal => $field:ident),* $(,)?) => { $(settings.$field = decode(&take::<String>(&mut values, $name)?)?;)* };
    }
    scalar! {
        "LinkAxisHasPriority" => link_axis_has_priority, "LinkAxis" => link_axis,
        "SmartLimitInputAxis" => smart_limit_input_axis,
        "AutoHomeEnabled" => auto_home_enabled, "AutoHomeInsideScript" => auto_home_inside_script,
        "InvertScript" => invert_script, "LockScript" => lock_script, "BypassScript" => bypass_script,
        "BypassMotionProvider" => bypass_motion_provider, "BypassTransition" => bypass_transition,
        "MotionProviderFillGaps" => motion_provider_fill_gaps,
        "MotionProviderSpeedLimitWithAxis" => motion_provider_speed_limit_with_axis,
        "UpdateMotionProviderWhenPaused" => update_motion_provider_when_paused,
        "UpdateMotionProviderWithoutScript" => update_motion_provider_without_script,
        "UpdateMotionProviderWithAxis" => update_motion_provider_with_axis,
        "SelectedMotionProvider" => selected_motion_provider, "SpeedLimitEnabled" => speed_limit_enabled,
    }
    number! {
        "SmartLimitTargetValue" => smart_limit_target, "AutoHomeDelay" => auto_home_delay,
        "AutoHomeDuration" => auto_home_duration, "AutoHomeTargetValue" => auto_home_target,
        "Offset" => offset, "ScriptScale" => script_scale, "MotionProviderBlend" => motion_provider_blend,
        "MotionProviderMinimumGapDuration" => motion_provider_minimum_gap_duration,
        "SpeedLimitUnitsPerSecond" => speed_limit_units_per_second,
    }
    settings.interpolation = match take::<String>(&mut values, "InterpolationType")?.as_str() {
        "Linear" => Interpolation::Linear,
        "Pchip" => Interpolation::Pchip,
        "Makima" => Interpolation::Makima,
        "Step" => Interpolation::Step,
        _ => return Err("unknown oracle interpolation mode".into()),
    };
    settings.smart_limit_mode = match take::<String>(&mut values, "SmartLimitMode")?.as_str() {
        "Value" => SmartLimitMode::Value,
        "Speed" => SmartLimitMode::Speed,
        _ => return Err("unknown oracle smart limit mode".into()),
    };
    settings.smart_limit_points = take::<Vec<Map<String, Value>>>(&mut values, "SmartLimitPoints")?
        .into_iter()
        .map(|mut point| {
            Ok(LimitPoint {
                input: decode(&take::<String>(&mut point, "Input")?)?,
                output: decode(&take::<String>(&mut point, "Output")?)?,
            })
        })
        .collect::<TestResult<_>>()?;
    assert!(values.is_empty(), "unmapped settings: {values:?}");
    Ok(())
}

fn sync_settings(mut values: Map<String, Value>) -> TestResult<SyncSettings> {
    let result = SyncSettings {
        duration: decode(&take::<String>(&mut values, "Duration")?)?,
        on_media_resource_changed: take(&mut values, "SyncOnMediaResourceChanged")?,
        on_script_resource_changed: take(&mut values, "SyncOnScriptResourceChanged")?,
        on_script_start: take(&mut values, "SyncOnScriptStart")?,
        on_script_end: take(&mut values, "SyncOnScriptEnd")?,
        on_media_play_pause: take(&mut values, "SyncOnMediaPlayPause")?,
        on_seek: take(&mut values, "SyncOnSeek")?,
        on_auto_home_start_end: take(&mut values, "SyncOnAutoHomeStartEnd")?,
    };
    assert!(values.is_empty(), "unmapped sync settings");
    Ok(result)
}

fn compare_frame(actual: Option<Keyframe>, expected: &Option<Frame>) -> TestResult {
    assert_eq!(actual.is_some(), expected.is_some());
    if let (Some(actual), Some(expected)) = (actual, expected) {
        assert_float(
            actual.position,
            decode(&expected.position)?,
            "event frame position",
        );
        assert_float(actual.value, decode(&expected.value)?, "event frame value");
    }
    Ok(())
}

fn compare_state(actual: &AxisState, expected: &State, context: &str) -> TestResult {
    macro_rules! number {
        ($($field:ident),*) => { $(assert_float(actual.$field, decode(&expected.$field)?, format!("{context}, {}", stringify!($field)));)* };
    }
    macro_rules! scalar {
        ($($field:ident),*) => { $(assert_eq!(actual.$field, expected.$field, "{context}, {}", stringify!($field));)* };
    }
    number!(
        value,
        script_value,
        motion_provider_value,
        transition_value,
        speed,
        sync_time,
        auto_home_time,
        auto_home_start_value
    );
    scalar!(
        index,
        inside_gap,
        is_dirty,
        is_auto_homing,
        is_speed_limited,
        is_smart_limited,
        event_count
    );
    assert_eq!(
        actual.event.is_some(),
        expected.event.is_some(),
        "{context}"
    );
    if let (Some(actual), Some(expected)) = (actual.event, &expected.event) {
        let kind = match actual.kind {
            EventKind::Script => "DeviceAxisScriptEvent",
            EventKind::SpeedLimitedScript => "DeviceAxisSpeedLimitedScriptEvent",
            EventKind::AutoHome => "DeviceAxisAutoHomeEvent",
        };
        assert_eq!(kind, expected.kind, "{context}");
        assert_float(
            actual.target,
            decode(&expected.target)?,
            format!("{context}, event target"),
        );
        assert_float(
            actual.duration,
            decode(&expected.duration)?,
            format!("{context}, event duration"),
        );
        assert_eq!(actual.speed_limit.is_some(), expected.speed_limit.is_some());
        if let (Some(actual), Some(expected)) = (actual.speed_limit, &expected.speed_limit) {
            assert_float(actual, decode(expected)?, "event speed limit");
        }
        compare_frame(actual.from, &expected.from)?;
        compare_frame(actual.to, &expected.to)?;
    }
    Ok(())
}

#[test]
fn update_kernel_matches_original_for_every_axis_and_tick() -> TestResult {
    check_kernel(false)
}

#[test]
fn update_kernel_with_native_value_polling_matches_the_same_original_bits() -> TestResult {
    check_kernel(true)
}

fn check_kernel(attach_native_values: bool) -> TestResult {
    let fixture: Fixture = serde_json::from_str(include_str!(
        "../../../parity/fixtures/upstream-engine.json"
    ))?;
    for case in fixture.engine.ticks {
        let definitions = case
            .axes
            .iter()
            .map(|axis| Ok((axis.id, decode(&axis.default)?)))
            .collect::<TestResult<Vec<_>>>()?;
        let mut engine = Engine::new(definitions)?;
        engine.sync = sync_settings(case.sync)?;
        engine.global_offset = decode(&case.global_offset)?;
        for setup in case.axes {
            engine.initialize_axis_state(
                setup.id,
                AxisState {
                    value: decode(&setup.initial.value)?,
                    ..AxisState::default()
                },
            )?;
            let axis = engine.axis_mut(setup.id).ok_or("unknown oracle axis")?;
            apply_settings(&mut axis.settings, setup.settings)?;
            if let Some(frames) = setup.frames {
                let frames = frames
                    .iter()
                    .map(Frame::decode)
                    .collect::<TestResult<Vec<_>>>()?;
                axis.script = Some(Arc::new(Resource {
                    keyframes: Some(Arc::new(Keyframes::from_frames(frames))),
                    ..Resource::default()
                }));
            }
            compare_state(
                axis.state(),
                &setup.initial,
                &format!("{}, initial {}", case.name, setup.id),
            )?;
        }
        let values = attach_native_values.then(|| engine.live_values());
        let mut providers = Providers::default();
        for (index, step) in case.steps.into_iter().enumerate() {
            if let Some(position) = step.position {
                engine.reset_media_clock(decode(&position)?);
            }
            engine.playing = step.playing;
            engine.playback_speed = decode(&step.speed)?;
            providers.next = decode(&step.provider)?;
            providers.calls.clear();
            for operation in step.operations {
                let transition = &mut engine
                    .axis_mut(operation.axis)
                    .ok_or("unknown transition axis")?
                    .external_transition;
                let arguments = operation
                    .arguments
                    .iter()
                    .map(|value| decode(value))
                    .collect::<Result<Vec<_>, _>>()?;
                match (operation.operation.as_str(), arguments.as_slice()) {
                    ("set", &[from, to, duration]) => transition.set(from, to, duration),
                    ("append", &[offset, duration]) => transition.append(offset, duration),
                    _ => return Err("unknown transition operation".into()),
                }
            }
            let dirty = engine.tick(decode(&step.elapsed)?, &mut providers)?;
            let context = format!("{}, tick {index}", case.name);
            assert_eq!(dirty, step.dirty, "{context}");
            assert_float(
                engine.media_position,
                decode(&step.media_position)?,
                format!("{context}, media position"),
            );
            assert_eq!(providers.calls, step.provider_calls, "{context}");
            for expected in step.states {
                let axis = engine.axis(expected.axis).ok_or("unknown expected axis")?;
                compare_state(
                    axis.state(),
                    &expected.state,
                    &format!("{context}, {}", expected.axis),
                )?;
                if let Some(values) = &values {
                    assert_eq!(
                        values
                            .get(expected.axis)
                            .ok_or("missing native value")?
                            .to_bits(),
                        axis.state().value.clamp(0.0, 1.0).to_bits(),
                        "native value publication for {}",
                        expected.axis,
                    );
                }
                assert_eq!(
                    providers
                        .calls
                        .iter()
                        .any(|call| call.axis == expected.axis),
                    expected.provider_updated
                );
            }
        }
    }
    Ok(())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NanFixture {
    upstream: String,
    runtime: String,
    policy: String,
    cases: Vec<NanCase>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NanCase {
    input: NanInput,
    before: Vec<NanTrace>,
    after: Vec<NanTrace>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NanInput {
    name: String,
    axes: Vec<NanAxisSetup>,
    sync: Map<String, Value>,
    #[serde(rename = "global")]
    global_offset: String,
    position: String,
    steps: Vec<NanStep>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NanAxisSetup {
    id: AxisId,
    settings: Map<String, Value>,
    initial: State,
    frames: Option<Vec<Frame>>,
    provider: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NanStep {
    playing: bool,
    speed: String,
    elapsed: String,
    provider: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NanTrace {
    error: Option<String>,
    dirty: bool,
    position: String,
    states: Vec<NanAxisTrace>,
    calls: Vec<ProviderCall>,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase", deny_unknown_fields)]
struct NanAxisTrace {
    axis: AxisId,
    state: State,
}

#[test]
fn scaling_accepts_only_per_case_nan_variants_observed_in_original_release() -> TestResult {
    let fixture: NanFixture = serde_json::from_str(include_str!(
        "../../../parity/fixtures/upstream-nan-variants.json"
    ))?;
    assert_eq!(fixture.upstream, "36c08fbb99ac9398a63ff1cca1bbf68cd2228a94");
    assert_eq!(
        fixture.runtime,
        ".NET9.0.0 Release/default tiering Linux x86_64"
    );
    assert_eq!(
        fixture.policy,
        "Only the original per-case observed ScriptValue NaNs may vary; all other fields stay exact."
    );
    assert_eq!(fixture.cases.len(), 4);
    let mut names = HashSet::new();
    for case in fixture.cases {
        assert!(
            names.insert(case.input.name.clone()),
            "duplicate observed input"
        );
        let axes = [AxisId::STROKE, "R0".parse()?, "V0".parse()?];
        assert!(case.input.axes.iter().map(|axis| axis.id).eq(axes));
        let mut engine = Engine::new([
            (AxisId::STROKE, 0.5),
            ("R0".parse()?, 0.5),
            ("V0".parse()?, 0.0),
        ])?;
        engine.sync = sync_settings(case.input.sync)?;
        engine.global_offset = decode(&case.input.global_offset)?;
        engine.reset_media_clock(decode(&case.input.position)?);
        let mut providers = Providers::default();
        for setup in case.input.axes {
            engine.initialize_axis_state(
                setup.id,
                AxisState {
                    value: decode(&setup.initial.value)?,
                    speed: decode(&setup.initial.speed)?,
                    ..AxisState::default()
                },
            )?;
            let axis = engine.axis_mut(setup.id).ok_or("missing observed axis")?;
            apply_settings(&mut axis.settings, setup.settings)?;
            compare_state(
                axis.state(),
                &setup.initial,
                &format!("{}, initial {}", case.input.name, setup.id),
            )?;
            if let Some(frames) = setup.frames {
                axis.script = Some(Arc::new(Resource {
                    keyframes: Some(Arc::new(Keyframes::from_frames(
                        frames
                            .iter()
                            .map(Frame::decode)
                            .collect::<TestResult<Vec<_>>>()?,
                    ))),
                    ..Resource::default()
                }));
            }
            providers.values.insert(setup.id, decode(&setup.provider)?);
        }
        assert_eq!(case.input.steps.len(), 1);
        assert_eq!(case.before.len(), 1);
        assert_eq!(case.after.len(), 1);
        for ((step, before), after) in case
            .input
            .steps
            .into_iter()
            .zip(case.before)
            .zip(case.after)
        {
            assert!(before.error.is_none() && after.error.is_none());
            assert_eq!(before.dirty, after.dirty);
            assert_eq!(before.position, after.position);
            assert_eq!(before.calls, after.calls);
            engine.playing = step.playing;
            engine.playback_speed = decode(&step.speed)?;
            providers.next = decode(&step.provider)?;
            assert_eq!(
                engine.tick(decode(&step.elapsed)?, &mut providers)?,
                before.dirty
            );
            assert_float(
                engine.media_position,
                decode(&before.position)?,
                &case.input.name,
            );
            assert_eq!(providers.calls, before.calls);
            assert_eq!(before.states.len(), engine.axes().len());
            assert_eq!(before.states.len(), after.states.len());
            assert!(before.states.iter().map(|state| state.axis).eq(axes));
            assert!(after.states.iter().map(|state| state.axis).eq(axes));
            let mut variants = 0;
            for (cold, warm) in before.states.into_iter().zip(after.states) {
                assert_eq!(cold.axis, warm.axis);
                let mut unchanged = warm.state.clone();
                unchanged.script_value = cold.state.script_value.clone();
                assert_eq!(
                    unchanged, cold.state,
                    "only the observed ScriptValue may vary"
                );
                if cold.state.script_value != warm.state.script_value {
                    assert_eq!(cold.axis, AxisId::STROKE);
                    variants += 1;
                    assert!(decode(&cold.state.script_value)?.is_nan());
                    assert!(decode(&warm.state.script_value)?.is_nan());
                }
                let actual = engine
                    .axis(cold.axis)
                    .ok_or("missing observed output")?
                    .state();
                let reference = if actual.script_value.to_bits()
                    == decode(&cold.state.script_value)?.to_bits()
                {
                    &cold.state
                } else {
                    &warm.state
                };
                // An unobserved NaN fails this ordinary exact assertion. Every
                // finite value, zero sign, error, flag and event remains exact.
                compare_state(actual, reference, &case.input.name)?;
            }
            assert_eq!(variants, 1);
        }
    }
    Ok(())
}
