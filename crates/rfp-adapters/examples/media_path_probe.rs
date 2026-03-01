//! Raw UTF-16 probe for the original builder's native-path fallback.

use std::{
    error::Error,
    fs::File,
    io::{BufRead, BufReader, BufWriter, Write},
};

use rfp_adapters::sources::media::{directory_exists, file_exists};
use rfp_core::{
    media::path::{PathFlavor, parse_file_path},
    text::ClrString,
};
use serde::Deserialize;
use serde_json::json;

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase", deny_unknown_fields)]
struct Case {
    path: Option<Vec<u16>>,
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args_os().skip(1);
    let input = BufReader::new(File::open(args.next().ok_or("missing input")?)?);
    let mut output = BufWriter::new(File::create(args.next().ok_or("missing output")?)?);
    #[cfg(windows)]
    let directory = {
        use std::os::windows::ffi::OsStrExt;
        ClrString::from_utf16(
            std::env::current_dir()?
                .as_os_str()
                .encode_wide()
                .collect::<Vec<_>>(),
        )
    };
    #[cfg(not(windows))]
    let directory = ClrString::from(std::env::current_dir()?.to_string_lossy().as_ref());
    let flavor = PathFlavor::native();
    for line in input.lines() {
        let case: Case = serde_json::from_str(&line?)?;
        let path = case.path.map(ClrString::from_utf16);
        let result = path
            .as_ref()
            .and_then(|path| parse_file_path(path, flavor, &directory, file_exists));
        let units = path
            .as_ref()
            .map(|path| path.utf16_units().collect::<Vec<_>>());
        let result = result.map(|value| {
            json!({
                "Source":value.source.utf16_units().collect::<Vec<_>>(),
                "Name":value.name.utf16_units().collect::<Vec<_>>(),
                "NameIsInput":path.as_ref().is_some_and(|input| input.ptr_eq(&value.name)),
            })
        });
        serde_json::to_writer(
            &mut output,
            &json!({
                "Path":units,
                "Name":path.as_ref().map(|_| flavor.file_name(units.as_deref().unwrap_or_default())),
                "DirectoryName":path.as_ref().map(|_| flavor.directory_name(units.as_deref().unwrap_or_default())),
                "RootLength":path.as_ref().map(|_| flavor.root_len(units.as_deref().unwrap_or_default())),
                "FullyQualified":path.as_ref().map(|_| flavor.is_fully_qualified(units.as_deref().unwrap_or_default())),
                "FileExists":path.as_ref().is_some_and(file_exists),
                "DirectoryExists":path.as_ref().is_some_and(directory_exists),
                "Result":result,
            }),
        )?;
        output.write_all(b"\n")?;
    }
    output.flush()?;
    Ok(())
}
