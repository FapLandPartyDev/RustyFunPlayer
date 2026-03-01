//! Full unescaping and string identity at the actual URI helper boundary.

use rfp_core::{media::uri::unescape, text::ClrString};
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
    prefix: Vec<u16>,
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
        let result = unescape::data_string(&text);
        let mut appended = case.prefix;
        unescape::all_into(text.utf16_units(), &mut appended);
        serde_json::to_writer(
            &mut output,
            &json!({
                "Text":result.utf16_units().collect::<Vec<_>>(), "SameInput":result.ptr_eq(&text),
                "IsEmpty":result.ptr_eq(&ClrString::empty()), "Appended":appended,
            }),
        )?;
        output.write_all(b"\n")?;
    }
    output.flush()?;
    Ok(())
}
