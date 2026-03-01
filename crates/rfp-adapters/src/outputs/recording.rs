//! Sample native axis values into the original funscript or CSV file formats.

use std::{
    fmt::Write as _,
    fs, io,
    path::{Path, PathBuf},
};

use rfp_core::{axis::AxisId, math, script::ScriptFormat};

use crate::{outputs::tcode_worker::FixedOutputState, script_file::ScriptFile};

const DIRTY_THRESHOLD: f64 = 1e-10;

#[derive(Debug)]
struct RecordingAxis {
    id: AxisId,
    default: f64,
    last_saved: f64,
    sampled: f64,
    file: ScriptFile,
}

#[derive(Debug)]
pub(crate) struct RecordingSession {
    axes: Vec<RecordingAxis>,
    seconds: f64,
}

impl RecordingSession {
    pub fn open<S: FixedOutputState>(
        directory: &Path,
        basename: &str,
        format: ScriptFormat,
        axes: Vec<(AxisId, f64)>,
        state: &S,
    ) -> io::Result<Self> {
        if !directory.is_dir() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "Output directory does not exist",
            ));
        }
        let extension = format.extension();
        let mut writers = Vec::with_capacity(axes.len());
        let mut created: Vec<PathBuf> = Vec::with_capacity(axes.len());
        for (id, default) in axes {
            if state.enabled(id) {
                let path = directory.join(format!("{basename}.{id}.{extension}"));
                let file = match ScriptFile::create(&path, format) {
                    Ok(file) => file,
                    Err(error) => {
                        // Close the handles before removing files, including on
                        // Windows. Only this attempt's create_new files are owned.
                        drop(writers);
                        let mut message = format!("{}: {error}", path.display());
                        for created in created {
                            if let Err(cleanup) = fs::remove_file(&created) {
                                let _ = write!(
                                    message,
                                    ". Cannot remove {}: {cleanup}",
                                    created.display()
                                );
                            }
                        }
                        return Err(io::Error::new(error.kind(), message));
                    }
                };
                created.push(path);
                writers.push(RecordingAxis {
                    id,
                    default,
                    last_saved: f64::NAN,
                    sampled: f64::NAN,
                    file,
                });
            }
        }
        if writers.is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "At least one axis must be enabled",
            ));
        }
        Ok(Self {
            axes: writers,
            seconds: 0.0,
        })
    }

    pub fn update(&mut self, elapsed: f64, state: &impl FixedOutputState) -> io::Result<()> {
        self.seconds += elapsed;
        for axis in &mut self.axes {
            let value = state
                .value(axis.id)
                .map_err(|error| io::Error::other(error.to_string()))?;
            let value = if value.is_finite() {
                value
            } else {
                axis.default
            };
            let (minimum, maximum) = state.range(axis.id);
            axis.sampled = math::lerp(minimum, maximum, value);
        }
        for axis in &mut self.axes {
            if state.enabled(axis.id)
                && (!axis.last_saved.is_finite()
                    || (axis.sampled - axis.last_saved).abs() >= DIRTY_THRESHOLD)
            {
                axis.file.write(self.seconds, axis.sampled)?;
                axis.last_saved = axis.sampled;
            }
        }
        Ok(())
    }

    pub fn finish(self) -> io::Result<()> {
        let mut failure = None;
        for axis in self.axes {
            if let Err(error) = axis.file.finish() {
                failure.get_or_insert(error);
            }
        }
        failure.map_or(Ok(()), Err)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use rfp_core::{
        number::culture::NumberSymbols, output::FixedOutputSettings, tcode::input::Gesture,
    };

    use super::*;

    struct Sample(f64);

    impl FixedOutputState for Sample {
        type Error = io::Error;

        fn value(&self, _: AxisId) -> io::Result<f64> {
            Ok(self.0)
        }
        fn range(&self, _: AxisId) -> (f64, f64) {
            (0.0, 1.0)
        }
        fn enabled(&self, _: AxisId) -> bool {
            true
        }
        fn publish(&self, _: Gesture<'_>) -> io::Result<()> {
            Ok(())
        }
        fn parse_input_integer(&self, _: &str) -> io::Result<i32> {
            Ok(0)
        }
        fn update_settings(&self) -> FixedOutputSettings {
            FixedOutputSettings::default()
        }
        fn output_symbols(&self) -> Arc<NumberSymbols> {
            Arc::new(NumberSymbols::default())
        }
    }

    #[test]
    fn rolls_back_a_partial_open_and_records_at_the_original_dirty_boundary()
    -> Result<(), Box<dyn std::error::Error>> {
        let directory = tempfile::tempdir()?;
        let [first, second, ..] = AxisId::SR6;
        let stable = directory.path().join("collision.L1.funscript");
        fs::write(&stable, "preexisting")?;
        let error = RecordingSession::open(
            directory.path(),
            "collision",
            ScriptFormat::Funscript,
            vec![(first, 0.0), (second, 0.0)],
            &Sample(0.0),
        )
        .err()
        .ok_or_else(|| io::Error::other("would overwrite a file"))?;
        assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read_to_string(stable)?, "preexisting");
        assert!(!directory.path().join("collision.L0.funscript").exists());

        let mut recording = RecordingSession::open(
            directory.path(),
            "sample",
            ScriptFormat::Funscript,
            vec![(first, 0.0)],
            &Sample(0.0),
        )?;
        recording.update(0.001, &Sample(0.0))?;
        recording.update(0.002, &Sample(DIRTY_THRESHOLD))?;
        recording.update(0.002, &Sample(DIRTY_THRESHOLD))?;
        recording.finish()?;
        let disk = fs::read(directory.path().join("sample.L0.funscript"))?;
        let decoded: serde_json::Value = serde_json::from_slice(&disk)?;
        let rows = decoded["actions"].as_array().ok_or("missing actions")?;
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0]["at"].as_u64(), Some(1));
        assert_eq!(rows[1]["at"].as_u64(), Some(3));
        assert_eq!(rows[0]["pos"].as_f64(), Some(0.0));
        assert_eq!(rows[1]["pos"].as_f64(), Some(DIRTY_THRESHOLD * 100.0));
        Ok(())
    }
}
