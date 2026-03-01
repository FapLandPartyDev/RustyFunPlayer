//! Execute the original builder branches with native filesystem state.

use rfp_adapters::sources::media::file_exists;
use rfp_core::{
    media::{ResourceBuilder, path::PathFlavor},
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
    for line in input.lines() {
        let case: Case = serde_json::from_str(&line?)?;
        let builder = ResourceBuilder::<()>::new(case.path.map(ClrString::from_utf16));
        let result = builder.build(PathFlavor::native(), &directory, &"-".into(), file_exists);
        let snapshot = result.as_ref().map(|resource| {
            let fields = [resource.original_path.as_ref(), resource.modified_path.as_ref(), resource.source.as_ref(), resource.name.as_ref(), resource.path()];
            let aliases = fields.iter().flat_map(|left| fields.iter().map(move |right| match (left, right) {
                (Some(left), Some(right)) => left.ptr_eq(right), (None, None) => true, _ => false,
            })).collect::<Vec<_>>();
            let units = |value: Option<&ClrString>| value.map(|value| value.utf16_units().collect::<Vec<_>>());
            json!({"Type":resource.path_type.raw(), "OriginalPath":units(resource.original_path.as_ref()),
                "ModifiedPath":units(resource.modified_path.as_ref()), "Source":units(resource.source.as_ref()),
                "Name":units(resource.name.as_ref()), "StringAliases":aliases})
        });
        serde_json::to_writer(&mut output, &json!({"Error":null,"Result":snapshot}))?;
        output.write_all(b"\n")?;
    }
    output.flush()?;
    Ok(())
}
