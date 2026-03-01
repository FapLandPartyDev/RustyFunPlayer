use std::{error::Error, fs, path::Path};

use rfp_core::{axis::AxisId, tcode::TCode};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Fixture {
    precision: u8,
    wire: Vec<Command>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Command {
    value: String,
    interval: String,
    text: String,
    dirty_from_half: bool,
    dirty_from_na_n: bool,
    dirty_with_epsilon: bool,
}

#[test]
fn tcode_matches_upstream_for_every_precision() -> Result<(), Box<dyn Error>> {
    let axis: AxisId = "L0".parse()?;
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../parity/fixtures");
    let mut output = String::with_capacity(384);
    for precision in 1..=10 {
        let fixture: Fixture = serde_json::from_slice(&fs::read(
            directory.join(format!("upstream-wire-{precision}.json")),
        )?)?;
        assert_eq!(fixture.precision, precision);
        assert!(
            !fixture.wire.is_empty(),
            "missing precision-{precision} vectors"
        );
        let encoder = TCode::new(precision)?;
        for command in fixture.wire {
            let value = f64::from_bits(u64::from_str_radix(&command.value, 16)?);
            let interval = f64::from_bits(u64::from_str_radix(&command.interval, 16)?);
            output.clear();
            encoder.write_axis(&mut output, axis, value, Some(interval))?;
            assert_eq!(
                output, command.text,
                "precision {precision}, value {value}, interval {interval}"
            );
            assert_eq!(encoder.is_value_dirty(value, 0.5), command.dirty_from_half);
            assert_eq!(
                encoder.is_value_dirty(value, f64::NAN),
                command.dirty_from_na_n
            );
            assert_eq!(
                TCode::is_value_dirty_with_epsilon(value, 0.5, 0.001),
                command.dirty_with_epsilon
            );
        }
    }
    Ok(())
}

#[test]
fn frame_order_spacing_and_empty_output_match_upstream() -> Result<(), Box<dyn Error>> {
    let encoder = TCode::new(4)?;
    let values = [
        ("R0".parse()?, 0.25),
        ("L0".parse()?, 0.5),
        ("V0".parse()?, 0.0),
    ];
    let mut output = String::with_capacity(64);
    encoder.write_frame(&mut output, values, Some(33.25))?;
    assert_eq!(output, "R02500I34 L05000I34 V00000I34\n");
    output.clear();
    encoder.write_frame(&mut output, [], None)?;
    assert!(output.is_empty());
    Ok(())
}
