use std::error::Error;

use rfp_core::script::{ScriptEncoder, ScriptFormat};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Fixture {
    engine: Engine,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Engine {
    writers: Vec<Case>,
    writer_sequences: Vec<Sequence>,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Case {
    position: String,
    value: String,
    csv: String,
    funscript: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Sequence {
    samples: Vec<[String; 2]>,
    csv: String,
    funscript: String,
}

fn decode(bits: &str) -> Result<f64, std::num::ParseIntError> {
    Ok(f64::from_bits(u64::from_str_radix(bits, 16)?))
}

#[test]
fn streaming_script_bytes_match_original_invariant_formatting() -> Result<(), Box<dyn Error>> {
    let fixture: Fixture = serde_json::from_str(include_str!(
        "../../../parity/fixtures/upstream-engine.json"
    ))?;
    for (index, case) in fixture.engine.writers.into_iter().enumerate() {
        let position = decode(&case.position)?;
        let value = decode(&case.value)?;
        for (format, expected) in [
            (ScriptFormat::Csv, case.csv),
            (ScriptFormat::Funscript, case.funscript),
        ] {
            let mut bytes = Vec::new();
            let mut encoder = ScriptEncoder::start(format, &mut bytes)?;
            encoder.write(&mut bytes, position, value)?;
            encoder.finish(&mut bytes)?;
            assert_eq!(
                String::from_utf8(bytes)?,
                expected,
                "writer case {index}: {format:?}"
            );
        }
    }
    for (index, sequence) in fixture.engine.writer_sequences.into_iter().enumerate() {
        for (format, expected) in [
            (ScriptFormat::Csv, sequence.csv),
            (ScriptFormat::Funscript, sequence.funscript),
        ] {
            let mut bytes = Vec::new();
            let mut encoder = ScriptEncoder::start(format, &mut bytes)?;
            for [position, value] in &sequence.samples {
                encoder.write(&mut bytes, decode(position)?, decode(value)?)?;
            }
            encoder.finish(&mut bytes)?;
            assert_eq!(
                String::from_utf8(bytes)?,
                expected,
                "writer sequence {index}: {format:?}"
            );
        }
    }
    Ok(())
}
