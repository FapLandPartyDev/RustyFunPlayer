//! Evaluate the same complete name queries as the unchanged C# oracle.

use rfp_core::{
    axis::AxisId,
    media::path::PathFlavor,
    script::matching::{NameLookupError, NameMatcher, NullScriptName},
    text::ClrString,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    error::Error,
    fs::File,
    io::{BufRead, BufReader, BufWriter, Write},
};

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase", deny_unknown_fields)]
struct Case {
    extensions: Vec<Vec<u16>>,
    name: Option<Vec<u16>>,
    media: Option<Vec<u16>>,
    names: Vec<Option<Vec<u16>>>,
    aliases: Vec<Option<Vec<u16>>>,
    axes: Vec<Vec<Option<Vec<u16>>>>,
    unnamed: bool,
}

fn strings(values: Vec<Option<Vec<u16>>>) -> Vec<Option<ClrString>> {
    values
        .into_iter()
        .map(|v| v.map(ClrString::from_utf16))
        .collect()
}

fn query<T: serde::Serialize>(result: Result<T, NullScriptName>) -> Value {
    match result {
        Ok(value) => json!(value),
        Err(_) => json!({"Error":"NullReferenceException"}),
    }
}

fn evaluate(case: Case) -> Result<Value, Box<dyn Error>> {
    let extensions: Vec<_> = case
        .extensions
        .into_iter()
        .map(ClrString::from_utf16)
        .collect();
    let matcher = NameMatcher::new(&extensions, PathFlavor::native());
    let name = case.name.map(ClrString::from_utf16);
    let media = case.media.map(ClrString::from_utf16);
    let names = strings(case.names);
    let aliases = strings(case.aliases);
    let axes: Vec<_> = case
        .axes
        .into_iter()
        .enumerate()
        .map(|(i, aliases)| {
            let letter = b'A'
                .checked_add(u8::try_from(i / 10)?)
                .ok_or("too many axes")?;
            Ok::<_, Box<dyn Error>>((
                format!("{}{digit}", char::from(letter), digit = i % 10).parse::<AxisId>()?,
                strings(aliases),
            ))
        })
        .collect::<Result<_, _>>()?;
    let axis_iter = || axes.iter().map(|(id, aliases)| (*id, aliases.as_slice()));
    let indices = |result: Result<Vec<AxisId>, NullScriptName>| -> Result<Value, Box<dyn Error>> {
        Ok(match result {
            Err(error) => query::<Vec<usize>>(Err(error)),
            Ok(ids) => json!(
                ids.into_iter()
                    .map(|id| {
                        axes.iter()
                            .position(|(candidate, _)| *candidate == id)
                            .ok_or("unknown selected axis")
                    })
                    .collect::<Result<Vec<_>, _>>()?
            ),
        })
    };
    let base = match matcher.base_name_with_extension(name.as_ref()) {
        Err(_) => json!({"Error":"NullReferenceException"}),
        Ok(result) => json!({
            "Text":result.as_ref().map(|s| s.utf16_units().collect::<Vec<_>>()),
            "SameInput":match (&result, &name) {
                (Some(a), Some(b)) => a.ptr_eq(b), (None, None) => true, _ => false,
            },
            "IsEmpty":result.as_ref().is_some_and(|s| s.ptr_eq(&ClrString::empty())),
        }),
    };
    let generic = match matcher.names_for_unique_items(&aliases, &names, media.as_ref()) {
        Ok(indices) => json!(indices),
        Err(error) => json!({"Error":match error {
            NameLookupError::NullKey => "ArgumentNullException",
            NameLookupError::DuplicateKey => "ArgumentException",
            NameLookupError::Matching(_) => "NullReferenceException",
        }}),
    };
    Ok(
        json!({"Base":base, "Names":query(matcher.names_for_axis(&aliases, &names, media.as_ref())),
            "Generic":generic,
            "AxesOnly":indices(matcher.axes_for_script_name(axis_iter(), name.as_ref()))?,
            "AxesMedia":indices(matcher.axes_for_name(axis_iter(), name.as_ref(), media.as_ref()))?,
            "AxesKind":indices(matcher.axes_for_name_kind(axis_iter(), name.as_ref(), case.unnamed))?,
        }),
    )
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args_os().skip(1);
    let input = BufReader::new(File::open(args.next().ok_or("missing input")?)?);
    let mut output = BufWriter::new(File::create(args.next().ok_or("missing output")?)?);
    for line in input.lines() {
        serde_json::to_writer(&mut output, &evaluate(serde_json::from_str(&line?)?)?)?;
        output.write_all(b"\n")?;
    }
    output.flush()?;
    Ok(())
}
