//! Full built-in absolute parsing, before creating lazy host/property strings.

use rfp_core::{
    media::{
        path::PathFlavor,
        uri::{
            components::{ComponentError, Components},
            minimal,
        },
    },
    text::ClrString,
};
use serde::Deserialize;
use serde_json::json;
use std::{
    error::Error,
    fs::File,
    io::{BufRead, BufReader, BufWriter, Write},
};

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Case {
    path: Vec<u16>,
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args_os().skip(1);
    let input = BufReader::new(File::open(args.next().ok_or("missing input")?)?);
    let mut output = BufWriter::new(File::create(args.next().ok_or("missing output")?)?);
    for line in input.lines() {
        let case: Case = serde_json::from_str(&line?)?;
        let original = ClrString::from_utf16(case.path);
        let parsed = minimal::parse(&original, PathFlavor::native())
            .ok()
            .map(|minimal| Components::parse(&original, minimal));
        let document = if let Some(Ok(parsed)) = &parsed {
            let offsets = parsed.offsets;
            json!({"Accepted":true, "Flags":parsed.minimal.flags,
                "Working":parsed.minimal.working.utf16_units().collect::<Vec<_>>(),
                "SameInput":parsed.minimal.working.ptr_eq(&original), "IsEmpty":parsed.minimal.working.ptr_eq(&ClrString::empty()),
                "Scheme":offsets.scheme, "User":offsets.user, "Host":offsets.host, "Port":offsets.port,
                "Path":offsets.path, "Query":offsets.query, "Fragment":offsets.fragment, "End":offsets.end})
        } else if matches!(parsed, Some(Err(ComponentError::IndexOutOfRange))) {
            json!({"Accepted":false, "Exception":"IndexOutOfRangeException"})
        } else {
            json!({"Accepted":false})
        };
        serde_json::to_writer(&mut output, &document)?;
        output.write_all(b"\n")?;
    }
    output.flush()?;
    Ok(())
}
