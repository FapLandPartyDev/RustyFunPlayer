mod common;

use std::error::Error;

use rfp_core::playback::{MediaLoop, Transition};
use serde::Deserialize;

use common::{assert_float, decode};

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Fixture {
    engine: Cases,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Cases {
    transitions: Vec<Sequence<TransitionStep>>,
    loops: Vec<Sequence<LoopStep>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Sequence<T> {
    steps: Vec<T>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct TransitionStep {
    operation: String,
    arguments: Vec<String>,
    value: Option<String>,
    initialized: bool,
    finished: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct LoopStep {
    operation: String,
    argument: Option<String>,
    start: Option<String>,
    end: Option<String>,
    valid: bool,
}

fn fixture() -> Result<Cases, Box<dyn Error>> {
    let fixture: Fixture = serde_json::from_str(include_str!(
        "../../../parity/fixtures/upstream-engine.json"
    ))?;
    Ok(fixture.engine)
}

#[test]
fn transitions_match_original_state_and_values() -> Result<(), Box<dyn Error>> {
    for (case, sequence) in fixture()?.transitions.into_iter().enumerate() {
        let mut transition = Transition::default();
        for (index, step) in sequence.steps.into_iter().enumerate() {
            let arguments = step
                .arguments
                .iter()
                .map(|value| decode(value))
                .collect::<Result<Vec<_>, _>>()?;
            let value = match (step.operation.as_str(), arguments.as_slice()) {
                ("set", &[from, to, duration]) => {
                    transition.set(from, to, duration);
                    None
                }
                ("append", &[offset, duration]) => {
                    transition.append(offset, duration);
                    None
                }
                ("update", &[elapsed]) => Some(transition.update(elapsed)),
                _ => panic!("unknown oracle operation"),
            };
            assert_eq!(value.is_some(), step.value.is_some());
            if let (Some(value), Some(expected)) = (value, step.value) {
                assert_float(
                    value,
                    decode(&expected)?,
                    format!("transition {case}, step {index}"),
                );
            }
            assert_eq!(
                transition.is_initialized(),
                step.initialized,
                "case {case}, step {index}"
            );
            assert_eq!(
                transition.is_finished(),
                step.finished,
                "case {case}, step {index}"
            );
        }
    }
    Ok(())
}

fn compare_endpoint(actual: Option<f64>, expected: Option<String>) -> Result<(), Box<dyn Error>> {
    assert_eq!(actual.is_some(), expected.is_some());
    if let (Some(actual), Some(expected)) = (actual, expected) {
        assert_float(actual, decode(&expected)?, "loop endpoint");
    }
    Ok(())
}

#[test]
fn loop_setter_order_and_invalid_values_match_original() -> Result<(), Box<dyn Error>> {
    for sequence in fixture()?.loops {
        let mut segment = MediaLoop::default();
        for step in sequence.steps {
            let argument = step.argument.as_deref().map(decode).transpose()?;
            match step.operation.as_str() {
                "start" => segment.set_start(argument),
                "end" => segment.set_end(argument),
                "clear" => segment.clear(),
                _ => panic!("unknown oracle operation"),
            }
            compare_endpoint(segment.start(), step.start)?;
            compare_endpoint(segment.end(), step.end)?;
            assert_eq!(segment.positions().is_some(), step.valid);
        }
    }
    Ok(())
}
