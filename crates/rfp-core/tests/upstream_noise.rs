mod common;

use std::error::Error;

use rfp_core::playback::OpenSimplex;
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Fixture {
    engine: Engine,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Engine {
    noise: Vec<Case>,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Case {
    seed: String,
    x: String,
    y: String,
    octaves: i32,
    persistence: String,
    lacunarity: String,
    value: Option<String>,
    error: Option<String>,
}

#[test]
fn seeded_noise_matches_original_values_and_index_errors() -> Result<(), Box<dyn Error>> {
    let fixture: Fixture = serde_json::from_str(include_str!(
        "../../../parity/fixtures/upstream-engine.json"
    ))?;
    for (index, case) in fixture.engine.noise.into_iter().enumerate() {
        let noise = OpenSimplex::new(case.seed.parse()?);
        let result = noise.calculate_fractal(
            common::decode(&case.x)?,
            common::decode(&case.y)?,
            case.octaves,
            common::decode(&case.persistence)?,
            common::decode(&case.lacunarity)?,
        );
        match (result, case.value, case.error) {
            (Ok(actual), Some(expected), None) => common::assert_float(
                actual,
                common::decode(&expected)?,
                format!("noise case {index}"),
            ),
            (Err(_), None, Some(error)) => assert_eq!(error, "IndexOutOfRangeException"),
            (actual, expected, error) => {
                panic!("noise case {index}: {actual:?} != {expected:?}/{error:?}")
            }
        }
    }
    Ok(())
}
