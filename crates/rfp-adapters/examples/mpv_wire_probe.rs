//! Raw-unit control encoder probe. NumberFormat symbols are supplied by the
//! original runtime, never inferred from the expected wire output.

use rfp_adapters::sources::mpv::wire::{Control, ControlEncoder, WireError};
use rfp_core::{number::culture::NumberSymbols, text::ClrString, time::TimeSpan};
use serde::Deserialize;
use serde_json::json;
use std::{
    error::Error,
    fs::File,
    io::{BufRead, BufReader, BufWriter, Write},
};

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase", deny_unknown_fields)]
struct Symbols {
    negative: Vec<u16>,
    decimal: Vec<u16>,
    #[serde(rename = "NaN")]
    nan: Vec<u16>,
    positive_infinity: Vec<u16>,
    negative_infinity: Vec<u16>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase", deny_unknown_fields)]
struct Case {
    kind: String,
    path: Option<Vec<u16>>,
    playing: Option<bool>,
    ticks: Option<i64>,
    bits: Option<String>,
    symbols: Symbols,
    newline: Vec<u8>,
}

fn error(value: Option<WireError>) -> Option<&'static str> {
    value.map(|value| match value {
        WireError::NullPath => "NullReferenceException",
        WireError::InvalidUtf16 => "EncoderFallbackException",
    })
}

fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789ABCDEF";
    bytes
        .iter()
        .flat_map(|&byte| {
            [
                char::from(DIGITS[usize::from(byte >> 4)]),
                char::from(DIGITS[usize::from(byte & 15)]),
            ]
        })
        .collect()
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args_os().skip(1);
    let input = BufReader::new(File::open(args.next().ok_or("missing input")?)?);
    let mut output = BufWriter::new(File::create(args.next().ok_or("missing output")?)?);
    let mut encoder = ControlEncoder::default();
    let mut bytes = Vec::new();
    for line in input.lines() {
        let case: Case = serde_json::from_str(&line?)?;
        let control = match case.kind.as_str() {
            "load" => Control::Load(case.path.map(ClrString::from_utf16)),
            "pause" => Control::Pause(!case.playing.ok_or("missing playing input")?),
            "seek" => Control::Seek(TimeSpan::from_ticks(case.ticks.ok_or("missing ticks")?)),
            "speed" => Control::Speed(f64::from_bits(u64::from_str_radix(
                case.bits.as_deref().ok_or("missing bits")?,
                16,
            )?)),
            other => return Err(format!("unknown control {other}").into()),
        };
        let symbols = NumberSymbols {
            negative_sign: ClrString::from_utf16(case.symbols.negative),
            decimal_separator: ClrString::from_utf16(case.symbols.decimal),
            nan: ClrString::from_utf16(case.symbols.nan),
            positive_infinity: ClrString::from_utf16(case.symbols.positive_infinity),
            negative_infinity: ClrString::from_utf16(case.symbols.negative_infinity),
        };
        let result = encoder.encode(&control, &symbols, &case.newline, &mut bytes);
        serde_json::to_writer(
            &mut output,
            &json!({
                "Hex":hex(&bytes[..result.write_len]), "AfterDisposeHex":hex(&bytes),
                "Error":error(result.write_error), "DisposeError":error(result.dispose_error),
            }),
        )?;
        output.write_all(b"\n")?;
    }
    output.flush()?;
    Ok(())
}
