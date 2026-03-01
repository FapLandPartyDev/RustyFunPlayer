//! Properties used by the original builder's RelativeOrAbsolute URI branch.

use rfp_core::{
    media::{UriLocation, path::PathFlavor, uri::resource},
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
        let parsed = resource::resolve(&original, PathFlavor::native());
        let document = match parsed {
            None => json!({"Accepted":false}),
            Some(UriLocation::File(local)) => json!({"Accepted":true, "File":true,
                "Scheme":null, "Host":null, "Port":null, "LocalPath":local.utf16_units().collect::<Vec<_>>(),
                "SameInput":local.ptr_eq(&original), "IsEmpty":local.ptr_eq(&ClrString::empty())}),
            Some(UriLocation::Url {
                scheme,
                host,
                port,
                local_path,
            }) => json!({"Accepted":true, "File":false,
                "Scheme":scheme.utf16_units().collect::<Vec<_>>(), "Host":host.utf16_units().collect::<Vec<_>>(), "Port":port,
                "LocalPath":local_path.utf16_units().collect::<Vec<_>>(), "SameInput":local_path.ptr_eq(&original),
                "IsEmpty":local_path.ptr_eq(&ClrString::empty())}),
        };
        serde_json::to_writer(&mut output, &document)?;
        output.write_all(b"\n")?;
    }
    output.flush()?;
    Ok(())
}
