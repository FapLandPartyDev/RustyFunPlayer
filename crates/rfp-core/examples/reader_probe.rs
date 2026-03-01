//! JSONL boundary probe used by the independent upstream differential runner.

use std::{
    error::Error,
    fs::File,
    io::{BufRead, BufReader, BufWriter, Write},
};

use rfp_core::{
    axis::AxisId,
    script::{self, Resource, Script},
    text::ClrString,
};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Kind {
    Json,
    Csv,
}

#[derive(Deserialize)]
struct Case {
    kind: Kind,
    text: String,
}

fn text(value: &Option<ClrString>) -> Option<&str> {
    // This legacy probe accepts UTF-8 fixture DTOs. Fail rather than conceal an
    // unexpected unpaired value; raw-text probes serialize UTF-16 units.
    value.as_ref().map(|text| {
        text.as_str()
            .unwrap_or_else(|| panic!("UTF-8 fixture produced unpaired text"))
    })
}

fn resource(resource: &Resource) -> Value {
    json!({
        "Name": text(&resource.origin.name), "Source": text(&resource.origin.source),
        "Frames": resource.keyframes.as_ref().map(|frames| frames.iter().map(|frame| json!({
            "Position": bits(frame.position), "Value": bits(frame.value)
        })).collect::<Vec<_>>()),
        "Chapters": resource.chapters.as_ref().map(|chapters| chapters.iter().map(|chapter| json!({
            "Name": text(&chapter.name), "Start": bits(chapter.start), "End": bits(chapter.end)
        })).collect::<Vec<_>>()),
        "Bookmarks": resource.bookmarks.as_ref().map(|bookmarks| bookmarks.iter().map(|bookmark| json!({
            "Name": text(&bookmark.name), "Position": bits(bookmark.position)
        })).collect::<Vec<_>>()),
    })
}

fn bits(value: f64) -> String {
    format!("{:016x}", value.to_bits())
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args_os().skip(1);
    let input = args
        .next()
        .ok_or("usage: reader_probe INPUT.jsonl OUTPUT.jsonl")?;
    let output = args
        .next()
        .ok_or("usage: reader_probe INPUT.jsonl OUTPUT.jsonl")?;
    let input = BufReader::new(File::open(input)?);
    let mut output = BufWriter::new(File::create(output)?);
    let axes = ["L0", "R0"]
        .map(str::parse)
        .into_iter()
        .collect::<Result<Vec<AxisId>, _>>()?;
    for line in input.lines() {
        let case: Case = serde_json::from_str(&line?)?;
        let result = match case.kind {
            Kind::Json => script::read_funscript(&case.text, &axes),
            Kind::Csv => script::read_csv(&case.text),
        };
        let result = result
            .map(|script| script.with_origin(script::Origin::new(Some("fixture"), Some("oracle"))));
        let result = match result {
            Err(_) => {
                json!({ "Name": null, "Source": null, "Success": false, "MultiAxis": false, "Resource": null, "Resources": null })
            }
            Ok(Script::Single(script)) => {
                json!({ "Name": text(&script.origin.name), "Source": text(&script.origin.source), "Success": true, "MultiAxis": false, "Resource": resource(&script), "Resources": null })
            }
            Ok(Script::Multi { origin, resources }) => json!({
                "Name": text(&origin.name), "Source": text(&origin.source),
                "Success": true, "MultiAxis": !resources.is_empty(), "Resource": null,
                "Resources": resources.iter().map(|(axis, script)| json!({ "Axis": axis, "Resource": resource(script) })).collect::<Vec<_>>()
            }),
        };
        serde_json::to_writer(&mut output, &result)?;
        output.write_all(b"\n")?;
    }
    output.flush()?;
    Ok(())
}
