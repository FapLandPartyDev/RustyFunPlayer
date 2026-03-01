//! Original custom-number symbols followed by default SerialPort ASCII encoding.

use std::{error::Error, fs, path::Path};

use rfp_core::{axis::AxisId, number::culture::NumberSymbols, tcode::TCode, text::ClrString};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Fixture {
    precision: u8,
    cases: Vec<Case>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Case {
    name: String,
    negative_sign: Vec<u16>,
    nan: Vec<u16>,
    positive_infinity: Vec<u16>,
    negative_infinity: Vec<u16>,
    commands: Vec<Command>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Command {
    value: String,
    interval: Option<String>,
    ascii: String,
}

fn number(bits: &str) -> Result<f64, std::num::ParseIntError> {
    u64::from_str_radix(bits, 16).map(f64::from_bits)
}

#[test]
fn current_numeric_symbols_and_default_ascii_match_original() -> Result<(), Box<dyn Error>> {
    let axis = AxisId::STROKE;
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../parity/fixtures");
    let mut output = String::with_capacity(384);
    let mut compared = 0;
    for precision in [1, 3, 4, 10] {
        let fixture: Fixture = serde_json::from_slice(&fs::read(
            directory.join(format!("upstream-tcode-symbols-{precision}.json")),
        )?)?;
        assert_eq!(fixture.precision, precision);
        let encoder = TCode::new(precision)?;
        for case in fixture.cases {
            let symbols = NumberSymbols {
                negative_sign: ClrString::from_utf16(case.negative_sign),
                nan: ClrString::from_utf16(case.nan),
                positive_infinity: ClrString::from_utf16(case.positive_infinity),
                negative_infinity: ClrString::from_utf16(case.negative_infinity),
                ..NumberSymbols::default()
            };
            for command in case.commands {
                output.clear();
                encoder.write_ascii_frame(
                    &mut output,
                    [(axis, number(&command.value)?)],
                    command.interval.as_deref().map(number).transpose()?,
                    &symbols,
                )?;
                let expected = (0..command.ascii.len())
                    .step_by(2)
                    .map(|index| u8::from_str_radix(&command.ascii[index..index + 2], 16))
                    .collect::<Result<Vec<_>, _>>()?;
                assert_eq!(
                    output.as_bytes(),
                    expected,
                    "{} precision {precision}, value {}, interval {:?}",
                    case.name,
                    command.value,
                    command.interval
                );
                compared += 1;
            }
        }
    }
    assert_eq!(compared, 3276);
    Ok(())
}
