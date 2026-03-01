//! Original published mpv string events. JSON.NET's additional coercion grammar
//! is recorded in the same fixture but requires separate parser compatibility work.

use std::error::Error;

use rfp_adapters::sources::{media::MediaEvent, mpv::PropertyDecoder};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Fixture {
    upstream: String,
    runtime: String,
    cases: Vec<Sequence>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase", deny_unknown_fields)]
struct Sequence {
    kind: String,
    steps: Vec<Step>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase", deny_unknown_fields)]
struct Step {
    line: String,
    messages: Vec<Value>,
    error: Option<String>,
}

fn snapshot(event: MediaEvent) -> Value {
    let bits = |value: f64| format!("{:016x}", value.to_bits());
    match event {
        MediaEvent::Path(path) => json!({"Kind":"path", "Value":path.as_ref()}),
        MediaEvent::Reset => json!({"Kind":"reset"}),
        MediaEvent::Playing(playing) => json!({"Kind":"playing", "Value":playing}),
        MediaEvent::Duration(time) => json!({"Kind":"duration", "Value":bits(time.seconds())}),
        MediaEvent::Position { time, force_seek } => {
            json!({"Kind":"position", "Value":bits(time.seconds()), "ForceSeek":force_seek})
        }
        MediaEvent::Speed(speed) => json!({"Kind":"speed", "Value":bits(speed)}),
        MediaEvent::ControlsChanged => panic!("mpv emitted a server capability event"),
        MediaEvent::ItemChanged { .. }
        | MediaEvent::InternalItemChanged { .. }
        | MediaEvent::PlaylistEnd { .. }
        | MediaEvent::DurationCleared => {
            panic!("mpv emitted an Internal playlist event")
        }
    }
}

#[test]
fn original_mpv_numeric_messages_match_ticks_and_seek_order() -> Result<(), Box<dyn Error>> {
    let fixture: Fixture =
        serde_json::from_str(include_str!("../../../parity/fixtures/upstream-mpv.json"))?;
    assert_eq!(fixture.upstream, "36c08fbb99ac9398a63ff1cca1bbf68cd2228a94");
    assert_eq!(fixture.runtime, "9.0.0");
    assert_eq!(fixture.cases.len(), 3306);
    let mut tested = 0;
    let mut conversions = 0;
    for sequence in fixture.cases {
        match sequence.kind.as_str() {
            "conversion" => {
                conversions += 1;
                continue;
            }
            "protocol" => tested += 1,
            other => return Err(format!("unknown fixture family {other}").into()),
        }
        let mut decoder = PropertyDecoder::default();
        for step in sequence.steps {
            assert!(
                step.error.is_none(),
                "unexpected original error: {}",
                step.line
            );
            let event = match serde_json::from_str(&step.line) {
                Ok(document) => decoder.decode(&document)?,
                Err(_) => None,
            };
            let messages = event.into_iter().map(snapshot).collect::<Vec<_>>();
            assert_eq!(messages, step.messages, "{}", step.line);
        }
    }
    assert_eq!(tested, 3075);
    assert_eq!(
        conversions, 231,
        "JSON.NET coercion coverage remains a separate requirement"
    );
    Ok(())
}
