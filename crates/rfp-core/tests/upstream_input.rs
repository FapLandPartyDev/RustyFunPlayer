use std::{cell::RefCell, error::Error};

use rfp_core::{
    tcode::input::{Gesture, InputError, InputNumberFormat, InputProcessor, parse_integer},
    text::ClrString,
};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Fixture {
    engine: Engine,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Engine {
    t_code_input: Vec<Case>,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Case {
    culture: String,
    ascii_minus_allowed: bool,
    throw_at: Option<usize>,
    steps: Vec<Step>,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Step {
    input: String,
    error: Option<String>,
    events: Vec<Event>,
}
#[derive(Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "PascalCase")]
struct Event {
    kind: String,
    name: String,
    state: Option<bool>,
    value: Option<String>,
    delta: Option<String>,
    elapsed: Option<String>,
}
impl From<Gesture<'_>> for Event {
    fn from(gesture: Gesture<'_>) -> Self {
        let bits = |value: f64| Some(format!("{:016x}", value.to_bits()));
        match gesture {
            Gesture::Button { name, pressed } => Self {
                kind: "button".into(),
                name: name.into(),
                state: Some(pressed),
                value: None,
                delta: None,
                elapsed: None,
            },
            Gesture::Axis {
                name,
                value,
                delta,
                elapsed,
            } => Self {
                kind: "axis".into(),
                name: name.into(),
                state: None,
                value: bits(value),
                delta: bits(delta),
                elapsed: bits(elapsed),
            },
        }
    }
}

#[test]
fn inbound_tcode_preserves_fragmentation_matching_deltas_and_observer_failures()
-> Result<(), Box<dyn Error>> {
    let fixture: Fixture = serde_json::from_str(include_str!(
        "../../../parity/fixtures/upstream-engine.json"
    ))?;
    for (case_index, case) in fixture.engine.t_code_input.into_iter().enumerate() {
        let mut processor = InputProcessor::with_number_format(InputNumberFormat {
            allow_ascii_minus: case.ascii_minus_allowed,
        });
        let mut count = 0;
        for (step_index, step) in case.steps.into_iter().enumerate() {
            let mut events = Vec::new();
            let result = processor.parse(&step.input, |gesture| {
                events.push(Event::from(gesture));
                count += 1;
                if Some(count) == case.throw_at {
                    Err("Fixture input observer failure")
                } else {
                    Ok(())
                }
            });
            let error = match result {
                Ok(()) => None,
                Err(InputError::InvalidInteger) => Some("FormatException"),
                Err(InputError::Observer(_)) => Some("InvalidOperationException"),
                Err(InputError::Conversion(error)) => {
                    return Err(format!(
                        "static input path invoked an external converter: {error}"
                    )
                    .into());
                }
            };
            assert_eq!(
                error,
                step.error.as_deref(),
                "{} case {case_index}, step {step_index}: error",
                case.culture
            );
            assert_eq!(
                events, step.events,
                "{} case {case_index}, step {step_index}: ordered gesture payloads",
                case.culture
            );
        }
    }
    Ok(())
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct LiveFixture {
    cases: Vec<LiveCase>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct LiveCase {
    name: String,
    steps: Vec<Step>,
}

#[test]
fn integer_conversion_observes_changes_from_preceding_synchronous_gestures()
-> Result<(), Box<dyn Error>> {
    let fixture: LiveFixture = serde_json::from_str(include_str!(
        "../../../parity/fixtures/upstream-input-live-culture.json"
    ))?;
    for case in fixture.cases {
        let signs = RefCell::new((ClrString::from("+"), ClrString::from("-")));
        let mut processor = InputProcessor::default();
        for (index, step) in case.steps.into_iter().enumerate() {
            let mut events = Vec::new();
            let result = processor.parse_with_integer(
                &step.input,
                |text| {
                    let signs = signs.borrow();
                    parse_integer(text, &signs.0, &signs.1).ok_or("FormatException")
                },
                |gesture| {
                    if matches!(gesture, Gesture::Button { .. }) {
                        let mut signs = signs.borrow_mut();
                        if case.name == "negative-sign" {
                            signs.1 = if signs.1.as_str() == Some("-") {
                                "--".into()
                            } else {
                                "-".into()
                            };
                        } else {
                            signs.0 = "1".into();
                        }
                    }
                    events.push(Event::from(gesture));
                    Ok(())
                },
            );
            let error = match result {
                Ok(()) => None,
                Err(InputError::Conversion(error)) => Some(error),
                Err(error) => return Err(format!("unexpected live input error: {error}").into()),
            };
            assert_eq!(error, step.error.as_deref(), "{} step {index}", case.name);
            assert_eq!(events, step.events, "{} step {index}", case.name);
        }
    }
    Ok(())
}
