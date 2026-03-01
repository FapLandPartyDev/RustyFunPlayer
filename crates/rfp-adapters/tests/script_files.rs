use std::{error::Error, fs, io::ErrorKind};

use rfp_adapters::script_file::ScriptFile;
use rfp_core::script::ScriptFormat;
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Fixture {
    engine: Engine,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Engine {
    writer_sequences: Vec<Sequence>,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Sequence {
    samples: Vec<[String; 2]>,
    csv: String,
    funscript: String,
}

#[test]
fn native_files_preserve_original_recording_bytes_and_refuse_overwrite()
-> Result<(), Box<dyn Error>> {
    let fixture: Fixture = serde_json::from_str(include_str!(
        "../../../parity/fixtures/upstream-engine.json"
    ))?;
    let directory = tempfile::tempdir()?;
    for (index, sequence) in fixture.engine.writer_sequences.into_iter().enumerate() {
        for (format, expected) in [
            (ScriptFormat::Csv, sequence.csv),
            (ScriptFormat::Funscript, sequence.funscript),
        ] {
            let path = directory
                .path()
                .join(format!("記録-{index}.{}", format.extension()));
            let mut writer = ScriptFile::create(&path, format)?;
            for [position, value] in &sequence.samples {
                writer.write(
                    f64::from_bits(u64::from_str_radix(position, 16)?),
                    f64::from_bits(u64::from_str_radix(value, 16)?),
                )?;
            }
            writer.finish()?;
            assert_eq!(fs::read_to_string(&path)?, expected);
            assert_eq!(
                ScriptFile::create(&path, format)
                    .err()
                    .ok_or("existing file was replaced")?
                    .kind(),
                ErrorKind::AlreadyExists
            );
            assert_eq!(
                fs::read_to_string(&path)?,
                expected,
                "collision changed the existing recording"
            );
        }
    }
    Ok(())
}

#[test]
fn early_return_still_finalizes_the_funscript_like_using() -> Result<(), Box<dyn Error>> {
    fn interrupted(path: &std::path::Path) -> std::io::Result<()> {
        let mut writer = ScriptFile::create(path, ScriptFormat::Funscript)?;
        writer.write(0.0, 0.2)?;
        Err(std::io::Error::other("fixture body failure"))
    }
    let directory = tempfile::tempdir()?;
    let path = directory.path().join("interrupted.funscript");
    assert!(interrupted(&path).is_err());
    assert_eq!(
        fs::read_to_string(path)?,
        "{ \"actions\": [{\"at\":0,\"pos\":20}]}"
    );
    Ok(())
}
