//! Compare original NFC errors/identity and both URI bidi-strip overloads.

use rfp_core::text::{ClrString, normalization};
use serde::Deserialize;
use serde_json::json;
use std::{
    error::Error,
    fs::File,
    io::{BufRead, BufReader, BufWriter, Write},
    sync::Arc,
};

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase", deny_unknown_fields)]
struct Case {
    path: Vec<u16>,
    operation: String,
    distinct_empty: bool,
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args_os().skip(1);
    let input = BufReader::new(File::open(args.next().ok_or("missing input")?)?);
    let mut output = BufWriter::new(File::create(args.next().ok_or("missing output")?)?);
    for line in input.lines() {
        let case: Case = serde_json::from_str(&line?)?;
        let text = if case.distinct_empty {
            if !case.path.is_empty() {
                return Err("distinct empty input must be empty".into());
            }
            ClrString::from(Arc::<str>::from(""))
        } else {
            ClrString::from_utf16(case.path)
        };
        let result = match case.operation.as_str() {
            "Nfc" => normalization::form_c(&text),
            "StripBacking" => Ok(normalization::strip_bidi(&text)),
            "StripFresh" => Ok(normalization::strip_bidi_fresh(text.utf16_units())),
            _ => return Err("unknown normalization operation".into()),
        };
        let (result, error) = match result {
            Ok(value) => (Some(value), None),
            Err(error) => (None, Some(error)),
        };
        serde_json::to_writer(
            &mut output,
            &json!({
                "Text":result.as_ref().map(|text|text.utf16_units().collect::<Vec<_>>()),
                "Error":error.map(normalization::NormalizationError::clr_exception_name),
                "Parameter":error.map(normalization::NormalizationError::clr_parameter_name),
                "SameInput":result.as_ref().is_some_and(|result|result.ptr_eq(&text)),
                "IsEmpty":result.as_ref().is_some_and(|result|result.ptr_eq(&ClrString::empty())),
            }),
        )?;
        output.write_all(b"\n")?;
    }
    output.flush()?;
    Ok(())
}
