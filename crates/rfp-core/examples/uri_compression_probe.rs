//! Compare only the supplied path region against the original in-place helper.

use rfp_core::media::{
    path::PathFlavor,
    uri::{compression, parse_scheme},
};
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
    start: usize,
    length: usize,
    scheme: String,
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args_os().skip(1);
    let input = BufReader::new(File::open(args.next().ok_or("missing input")?)?);
    let mut output = BufWriter::new(File::create(args.next().ok_or("missing output")?)?);
    for line in input.lines() {
        let mut case: Case = serde_json::from_str(&line?)?;
        let flags = parse_scheme(
            &format!("{}://a/", case.scheme).into(),
            PathFlavor::native(),
        )
        .map_err(|error| format!("invalid probe scheme: {error:?}"))?
        .syntax_flags;
        let region = case
            .path
            .get_mut(case.start..case.length)
            .ok_or("untrusted path bounds")?;
        let length = case.start + compression::compress(region, flags);
        case.path.truncate(length);
        serde_json::to_writer(
            &mut output,
            &json!({"Path":case.path, "Length":length, "SyntaxFlags":flags}),
        )?;
        output.write_all(b"\n")?;
    }
    output.flush()?;
    Ok(())
}
