use std::error::Error;

use rfp_core::time::{TimeSpan, TimeSpanError};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Fixture {
    upstream: String,
    runtime: String,
    time_spans: Vec<Case>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase", deny_unknown_fields)]
struct Case {
    input: String,
    input_f4: String,
    ticks: Option<i64>,
    seconds: Option<String>,
    seconds_f4: Option<String>,
    error: Option<String>,
}

#[test]
fn media_time_matches_original_runtime_bits_and_errors() -> Result<(), Box<dyn Error>> {
    let fixture: Fixture =
        serde_json::from_str(include_str!("../../../parity/fixtures/upstream-mpv.json"))?;
    assert_eq!(fixture.upstream, "36c08fbb99ac9398a63ff1cca1bbf68cd2228a94");
    assert_eq!(fixture.runtime, "9.0.0");
    assert_eq!(fixture.time_spans.len(), 8219);
    for (index, case) in fixture.time_spans.into_iter().enumerate() {
        let input = f64::from_bits(u64::from_str_radix(&case.input, 16)?);
        assert_eq!(
            rfp_core::number::display_fixed(input, 4).to_string(),
            case.input_f4,
            "case {index}: {case:?}"
        );
        let result = TimeSpan::from_seconds(input);
        match case.error.as_deref() {
            Some("ArgumentException") => assert_eq!(result, Err(TimeSpanError::NotANumber)),
            Some("OverflowException") => assert_eq!(result, Err(TimeSpanError::Overflow)),
            Some(other) => return Err(format!("unexpected original error {other}").into()),
            None => {
                let result = result?;
                assert_eq!(Some(result.ticks()), case.ticks, "case {index}: {case:?}");
                let expected =
                    u64::from_str_radix(case.seconds.as_deref().ok_or("missing seconds")?, 16)?;
                assert_eq!(
                    result.seconds().to_bits(),
                    expected,
                    "case {index}: {case:?}"
                );
                assert_eq!(
                    Some(rfp_core::number::display_fixed(result.seconds(), 4).to_string()),
                    case.seconds_f4,
                    "case {index}: {case:?}"
                );
            }
        }
    }
    Ok(())
}
