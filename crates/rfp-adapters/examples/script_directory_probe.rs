//! Native library enumeration against unchanged directory guards and .NET APIs.

use rfp_adapters::script_directory::{DirectorySearch, discover};
use rfp_core::text::ClrString;
use serde::Deserialize;
use serde_json::json;
use std::{
    cmp::Ordering,
    error::Error,
    fs::File,
    io::{BufRead, BufReader, BufWriter, Write},
};

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase", deny_unknown_fields)]
struct Case {
    directory: Vec<u16>,
    pattern: Vec<u16>,
    library: bool,
    recursive: bool,
    ordinal: bool,
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args_os().skip(1);
    let input = BufReader::new(File::open(args.next().ok_or("missing input")?)?);
    let mut output = BufWriter::new(File::create(args.next().ok_or("missing output")?)?);
    for line in input.lines() {
        let q: Case = serde_json::from_str(&line?)?;
        let result = discover(
            &ClrString::from_utf16(q.directory),
            &ClrString::from_utf16(q.pattern),
            if q.library {
                DirectorySearch::Library {
                    recursive: q.recursive,
                }
            } else {
                DirectorySearch::MediaLocation
            },
            |a, b| {
                if q.ordinal {
                    a.utf16_units().cmp(b.utf16_units())
                } else {
                    Ordering::Equal
                }
            },
        );
        let result = match result {
            Ok(entries) => json!({"Entries":entries.iter().map(|entry| json!({
                "Name":entry.name.utf16_units().collect::<Vec<_>>(), "Source":entry.source.utf16_units().collect::<Vec<_>>(),
                "FullName":entry.full_name.utf16_units().collect::<Vec<_>>() })).collect::<Vec<_>>() }),
            Err(error) => {
                json!({"Error":if path_too_long(&error) { "PathTooLongException" } else { match error.kind() {
                    std::io::ErrorKind::InvalidInput if error.raw_os_error().is_none() => "ArgumentException",
                    std::io::ErrorKind::PermissionDenied => "UnauthorizedAccessException",
                    std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory => "DirectoryNotFoundException",
                    _ => "IOException",
                }}})
            }
        };
        serde_json::to_writer(&mut output, &result)?;
        output.write_all(b"\n")?;
    }
    output.flush()?;
    Ok(())
}

fn path_too_long(error: &std::io::Error) -> bool {
    #[cfg(unix)]
    {
        error.raw_os_error() == Some(rustix::io::Errno::NAMETOOLONG.raw_os_error())
    }
    #[cfg(windows)]
    {
        error.raw_os_error() == Some(206)
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = error;
        false
    }
}
