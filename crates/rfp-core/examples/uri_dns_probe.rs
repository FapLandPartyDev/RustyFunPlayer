//! Original-runtime DNS label differential, preserving every UTF-16 unit.

use rfp_core::media::uri::{dns, unc};
use serde::Deserialize;
use serde_json::json;
use std::{
    error::Error,
    fs::File,
    io::{BufRead, BufReader, BufWriter, Write},
};

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase", deny_unknown_fields)]
struct Case {
    path: Vec<u16>,
    iri: bool,
    not_implicit: bool,
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args_os().skip(1);
    let input = BufReader::new(File::open(args.next().ok_or("missing input")?)?);
    let mut output = BufWriter::new(File::create(args.next().ok_or("missing output")?)?);
    for line in input.lines() {
        let case: Case = serde_json::from_str(&line?)?;
        let result = dns::validate(&case.path, case.iri, case.not_implicit);
        let unc_end = unc::valid_end(&case.path, case.not_implicit);
        serde_json::to_writer(
            &mut output,
            &json!({"Valid":result.valid, "Length":result.length, "UncValid":unc_end.is_some(), "UncEnd":unc_end.unwrap_or(case.path.len())}),
        )?;
        output.write_all(b"\n")?;
    }
    output.flush()?;
    Ok(())
}
