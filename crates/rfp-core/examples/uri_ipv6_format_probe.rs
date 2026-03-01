//! Canonical host formatting for already parsed IPv6 words.

use rfp_core::media::uri::ipv6;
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
    words: [u16; 8],
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args_os().skip(1);
    let input = BufReader::new(File::open(args.next().ok_or("missing input")?)?);
    let mut output = BufWriter::new(File::create(args.next().ok_or("missing output")?)?);
    for line in input.lines() {
        let case: Case = serde_json::from_str(&line?)?;
        serde_json::to_writer(
            &mut output,
            &json!({"Name":ipv6::canonical_name(&case.words), "Loopback":ipv6::is_loopback(&case.words), "Scope":null}),
        )?;
        output.write_all(b"\n")?;
    }
    output.flush()?;
    Ok(())
}
