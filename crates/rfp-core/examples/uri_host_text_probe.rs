//! Compare raw host text, casing, slicing and CLR allocation identity.

use rfp_core::{
    media::uri::dns,
    text::{ClrString, casing::lowercase_fresh},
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
    start: usize,
    end: usize,
    identity: String,
    operation: String,
    loopback: bool,
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args_os().skip(1);
    let input = BufReader::new(File::open(args.next().ok_or("missing input")?)?);
    let mut output = BufWriter::new(File::create(args.next().ok_or("missing output")?)?);
    for line in input.lines() {
        let case: Case = serde_json::from_str(&line?)?;
        let text = match case.identity.as_str() {
            "Normal" => ClrString::from_utf16(case.path),
            "EmptyDistinct" if case.path.is_empty() => ClrString::from(Arc::<str>::from("")),
            "Localhost" if case.path == "localhost".encode_utf16().collect::<Vec<_>>() => {
                dns::localhost()
            }
            _ => return Err("invalid input identity".into()),
        };
        let range = case.start..case.end;
        let mut loopback = case.loopback;
        let result = match case.operation.as_str() {
            "Lower" if range.start <= range.end && range.end <= text.utf16_len() => {
                lowercase_fresh(text.utf16_units().skip(range.start).take(range.len()))
            }
            "Canonical" => {
                dns::canonical_name(&text, range, &mut loopback).ok_or("untrusted host bounds")?
            }
            "Substring" => text
                .substring_utf16(range)
                .ok_or("untrusted substring bounds")?,
            _ => return Err("invalid text operation".into()),
        };
        serde_json::to_writer(
            &mut output,
            &json!({
                "Text":result.utf16_units().collect::<Vec<_>>(), "Loopback":loopback,
                "SameInput":result.ptr_eq(&text), "SameEmpty":result.ptr_eq(&ClrString::empty()),
                "SameLocalhost":result.ptr_eq(&dns::localhost()),
            }),
        )?;
        output.write_all(b"\n")?;
    }
    output.flush()?;
    Ok(())
}
