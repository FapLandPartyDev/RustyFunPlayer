use std::error::Error;

use serde::Deserialize;

use super::*;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    mode: String,
    args: Vec<String>,
    name: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase", deny_unknown_fields)]
struct Original {
    upstream: String,
    runtime: String,
    values: Vec<String>,
}

#[test]
fn marked_and_generated_nan_interpolation_matches_original_bits() -> Result<(), Box<dyn Error>> {
    let original: Original = serde_json::from_str(include_str!(
        "../../../../parity/fixtures/upstream-interpolation.json"
    ))?;
    assert_eq!(
        original.upstream,
        "36c08fbb99ac9398a63ff1cca1bbf68cd2228a94"
    );
    assert_eq!(original.runtime, "9.0.0");
    let cases = include_str!("../../../../parity/fixtures/interpolation-inputs.jsonl");
    assert_eq!(original.values.len(), cases.lines().count());
    assert_eq!(original.values.len(), 19556);
    for (index, (line, expected)) in cases.lines().zip(original.values).enumerate() {
        let case: Case = serde_json::from_str(line)?;
        let arguments = case
            .args
            .iter()
            .map(|bits| u64::from_str_radix(bits, 16).map(f64::from_bits))
            .collect::<Result<Vec<_>, _>>()?;
        let actual = match (case.mode.as_str(), arguments.as_slice()) {
            ("hermite", &[x0, y0, x1, y1, s0, s1, x]) => {
                cubic_hermite(Keyframe::new(x0, y0), Keyframe::new(x1, y1), s0, s1, x)
            }
            ("linear", &[x0, y0, x1, y1, x]) => {
                linear(Keyframe::new(x0, y0), Keyframe::new(x1, y1), x)
            }
            ("pchip", &[x0, y0, x1, y1, x2, y2, x3, y3, x]) => pchip(
                [
                    Keyframe::new(x0, y0),
                    Keyframe::new(x1, y1),
                    Keyframe::new(x2, y2),
                    Keyframe::new(x3, y3),
                ],
                x,
            ),
            ("makima", &[x0, y0, x1, y1, x2, y2, x3, y3, x4, y4, x5, y5, x]) => makima(
                [
                    Keyframe::new(x0, y0),
                    Keyframe::new(x1, y1),
                    Keyframe::new(x2, y2),
                    Keyframe::new(x3, y3),
                    Keyframe::new(x4, y4),
                    Keyframe::new(x5, y5),
                ],
                x,
            ),
            _ => return Err("unknown interpolation case or argument count".into()),
        };
        assert_eq!(
            actual.to_bits(),
            u64::from_str_radix(&expected, 16)?,
            "case {index}, {}, {}",
            case.mode,
            case.name
        );
    }
    Ok(())
}
