//! Native .NET FileSystemName comparisons for local script discovery.

use rfp_core::script::file_pattern::FilePattern;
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
    pattern: Vec<u16>,
    name: Vec<u16>,
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args_os().skip(1);
    let input = BufReader::new(File::open(args.next().ok_or("missing input")?)?);
    let mut output = BufWriter::new(File::create(args.next().ok_or("missing output")?)?);
    for line in input.lines() {
        let case: Case = serde_json::from_str(&line?)?;
        let pattern = FilePattern::win32(&case.pattern);
        serde_json::to_writer(
            &mut output,
            &json!({"Translated":pattern.expression(),
            "Sensitive":pattern.matches(&case.name, false), "Insensitive":pattern.matches(&case.name, true)}),
        )?;
        output.write_all(b"\n")?;
    }
    output.flush()?;
    Ok(())
}
