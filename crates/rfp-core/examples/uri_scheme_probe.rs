//! Raw UTF-16 probe for the source-ported System.Uri scheme recognition stage.

use std::{
    error::Error,
    fs::File,
    io::{BufRead, BufReader, BufWriter, Write},
};

use rfp_core::{
    media::{path::PathFlavor, uri::parse_scheme},
    text::ClrString,
};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase", deny_unknown_fields)]
struct Case {
    path: Vec<u16>,
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args_os().skip(1);
    let input = BufReader::new(File::open(args.next().ok_or("missing input")?)?);
    let mut output = BufWriter::new(File::create(args.next().ok_or("missing output")?)?);
    for line in input.lines() {
        let case: Case = serde_json::from_str(&line?)?;
        let result = match parse_scheme(&ClrString::from_utf16(case.path), PathFlavor::native()) {
            Ok(value) => json!({
                "Error":null, "Name":value.name, "DefaultPort":value.default_port, "SyntaxFlags":value.syntax_flags,
                "Position":value.position, "ImplicitFile":value.implicit_file.map(|kind| format!("{kind:?}")),
            }),
            Err(error) => {
                json!({"Error":format!("{error:?}"), "Name":Value::Null, "DefaultPort":Value::Null,
                "Position":0, "ImplicitFile":Value::Null, "SyntaxFlags":Value::Null})
            }
        };
        serde_json::to_writer(&mut output, &result)?;
        output.write_all(b"\n")?;
    }
    output.flush()?;
    Ok(())
}
