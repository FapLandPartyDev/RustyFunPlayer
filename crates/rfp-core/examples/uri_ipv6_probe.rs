//! Compare URI IPv6 validation and scope parsing at trusted UTF-16 boundaries.

use rfp_core::{media::uri::ipv6, text::ClrString};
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
    end: usize,
    scope: Option<Vec<u16>>,
    loopback: bool,
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args_os().skip(1);
    let input = BufReader::new(File::open(args.next().ok_or("missing input")?)?);
    let mut output = BufWriter::new(File::create(args.next().ok_or("missing output")?)?);
    for line in input.lines() {
        let case: Case = serde_json::from_str(&line?)?;
        let valid_end = ipv6::valid_end(&case.path, case.start + 1, case.end);
        let parsed = ipv6::parse(&case.path, case.start, case.end);
        let mut scope = case.scope;
        let mut loopback = case.loopback;
        let mut name = None;
        let mut error = None;
        let mut scope_is_input = true;
        if let Ok(Some(parsed)) = &parsed {
            name = Some(ipv6::canonical_name(&parsed.words));
            loopback = ipv6::is_loopback(&parsed.words);
            if let Some(new_scope) = &parsed.scope_id {
                scope = Some(new_scope.utf16_units().collect());
                scope_is_input = false;
            }
        } else if let Err(failure) = parsed {
            error = Some(failure.clr_exception_name());
        }
        // Exercise the same text representation used by media resources.
        let scope = scope.map(ClrString::from_utf16);
        serde_json::to_writer(
            &mut output,
            &json!({
                "Valid": valid_end.is_some(), "End":valid_end.unwrap_or(case.end),
                "Name":name, "Error":error, "Loopback":loopback,
                "Scope":scope.map(|text| text.utf16_units().collect::<Vec<_>>()), "ScopeIsInput":scope_is_input
            }),
        )?;
        output.write_all(b"\n")?;
    }
    output.flush()?;
    Ok(())
}
