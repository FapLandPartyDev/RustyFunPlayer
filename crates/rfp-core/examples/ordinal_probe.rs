//! Raw UTF-16 ordinal matching at complete and suffix boundaries.

use rfp_core::text::{ClrString, ordinal};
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
    left: Vec<u16>,
    right: Vec<u16>,
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args_os().skip(1);
    let input = BufReader::new(File::open(args.next().ok_or("missing input")?)?);
    let mut output = BufWriter::new(File::create(args.next().ok_or("missing output")?)?);
    for line in input.lines() {
        let case: Case = serde_json::from_str(&line?)?;
        let left = ClrString::from_utf16(case.left);
        let right = ClrString::from_utf16(case.right);
        serde_json::to_writer(
            &mut output,
            &json!({"Equals":ordinal::equals(&left, &right),"EndsWith":ordinal::ends_with(&left, &right)}),
        )?;
        output.write_all(b"\n")?;
    }
    output.flush()?;
    Ok(())
}
