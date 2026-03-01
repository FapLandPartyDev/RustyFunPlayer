//! Original absolute-constructor minimal stage, before remaining components.

use rfp_core::{
    media::{path::PathFlavor, uri::minimal},
    text::ClrString,
};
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
        let document = match minimal::parse(&text, PathFlavor::native()) {
            Ok(parsed) => json!({
                "SchemeError":null, "Error":parsed.error.map(|error| format!("{error:?}")),
                "Exception":parsed.exception.map(|_| "ArgumentOutOfRangeException"), "Flags":parsed.flags,
                "Name":parsed.parser_name(), "DefaultPort":parsed.default_port(), "SyntaxFlags":parsed.syntax_flags,
                "UnixFileParser":parsed.unix_file_parser, "Working":parsed.working.utf16_units().collect::<Vec<_>>(),
                "SameInput":parsed.working.ptr_eq(&text), "IsEmpty":parsed.working.ptr_eq(&ClrString::empty()),
            }),
            Err(error) => json!({
                "SchemeError":format!("{error:?}"), "Error":null, "Exception":null, "Flags":0,
                "Name":null, "DefaultPort":null, "SyntaxFlags":null, "UnixFileParser":false,
                "Working":text.utf16_units().collect::<Vec<_>>(), "SameInput":true, "IsEmpty":text.ptr_eq(&ClrString::empty()),
            }),
        };
        serde_json::to_writer(&mut output, &document)?;
        output.write_all(b"\n")?;
    }
    output.flush()?;
    Ok(())
}
