//! Original-runtime IRI transformation and constructor gate over raw UTF-16.

use rfp_core::{media::uri::iri, text::ClrString};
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
    start: usize,
    end: usize,
    value: u32,
    query: bool,
    distinct_empty: bool,
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args_os().skip(1);
    let input = BufReader::new(File::open(args.next().ok_or("missing input")?)?);
    let mut output = BufWriter::new(File::create(args.next().ok_or("missing output")?)?);
    for line in input.lines() {
        let case: Case = serde_json::from_str(&line?)?;
        let region = case
            .path
            .get(case.start..case.end)
            .ok_or("untrusted IRI bounds")?;
        let units_result = iri::transform(region.iter().copied(), case.query);
        let text = if case.distinct_empty {
            if !case.path.is_empty() {
                return Err("distinct empty input must be empty".into());
            }
            ClrString::from(Arc::<str>::from(""))
        } else {
            ClrString::from_utf16(case.path)
        };
        let result = iri::transform(
            text.utf16_units()
                .skip(case.start)
                .take(case.end - case.start),
            case.query,
        );
        serde_json::to_writer(
            &mut output,
            &json!({
                "Text":result.utf16_units().collect::<Vec<_>>(), "UnitsText":units_result.utf16_units().collect::<Vec<_>>(),
                "NeedsTransform":iri::needs_transform(text.utf16_units()), "Allowed":iri::unicode_allowed(case.value, case.query),
                "SameInput":result.ptr_eq(&text), "IsEmpty":result.ptr_eq(&ClrString::empty())
            }),
        )?;
        output.write_all(b"\n")?;
    }
    output.flush()?;
    Ok(())
}
