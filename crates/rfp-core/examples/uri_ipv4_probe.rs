//! Original runtime IPv4 helper differential boundary, using raw UTF-16 units.

use rfp_core::media::uri::ipv4;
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
    not_implicit: bool,
    allow_ipv6: bool,
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args_os().skip(1);
    let input = BufReader::new(File::open(args.next().ok_or("missing input")?)?);
    let mut output = BufWriter::new(File::create(args.next().ok_or("missing output")?)?);
    for line in input.lines() {
        let case: Case = serde_json::from_str(&line?)?;
        let result = ipv4::noncanonical(&case.path, case.not_implicit);
        let canonical = ipv4::canonical_end(&case.path, case.allow_ipv6, case.not_implicit);
        serde_json::to_writer(
            &mut output,
            &json!({
                "Value":result.value, "End":result.end, "Canonical":canonical.is_some(),
                "CanonicalEnd":canonical.unwrap_or(case.path.len()),
            }),
        )?;
        output.write_all(b"\n")?;
    }
    output.flush()?;
    Ok(())
}
