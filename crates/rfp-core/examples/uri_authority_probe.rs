//! Private authority stage, including returned partial state on errors.

use rfp_core::{
    media::{
        path::PathFlavor,
        uri::{authority, parse_scheme},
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
#[serde(rename_all = "PascalCase", deny_unknown_fields)]
struct Case {
    path: Vec<u16>,
    start: usize,
    length: usize,
    flags: u64,
    scheme: String,
    raw_syntax: Option<u32>,
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args_os().skip(1);
    let input = BufReader::new(File::open(args.next().ok_or("missing input")?)?);
    let mut output = BufWriter::new(File::create(args.next().ok_or("missing output")?)?);
    for line in input.lines() {
        let case: Case = serde_json::from_str(&line?)?;
        let text = ClrString::from_utf16(case.path);
        let syntax = match case.raw_syntax {
            Some(raw) => raw,
            None => {
                parse_scheme(
                    &format!("{}://a/", case.scheme).into(),
                    PathFlavor::native(),
                )
                .map_err(|error| format!("invalid probe scheme {error:?}"))?
                .syntax_flags
            }
        };
        let result = authority::parse(&text, case.start, case.length, case.flags, syntax)
            .ok_or("untrusted authority bounds")?;
        serde_json::to_writer(
            &mut output,
            &json!({
                "End":result.end, "Flags":result.flags, "Error":result.error.map(|error| format!("{error:?}")),
                "Exception":result.exception.map(|_| "ArgumentOutOfRangeException"),
                "NewHost":result.new_host.as_ref().map(|value| value.utf16_units().collect::<Vec<_>>()),
                "NewHostSameInput":result.new_host.as_ref().is_some_and(|value| value.ptr_eq(&text)),
                "NewHostEmpty":result.new_host.as_ref().is_some_and(|value| value.ptr_eq(&ClrString::empty())),
                "SyntaxFlags":syntax,
            }),
        )?;
        output.write_all(b"\n")?;
    }
    output.flush()?;
    Ok(())
}
