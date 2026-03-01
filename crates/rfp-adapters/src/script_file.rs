//! Native script files. Filesystem operations belong on an I/O worker.

use std::{
    fs::{File, OpenOptions},
    io::{self, BufWriter},
    path::Path,
};

use rfp_core::script::{ScriptEncoder, ScriptFormat};

#[derive(Debug)]
pub struct ScriptFile {
    encoder: Option<ScriptEncoder>,
    output: BufWriter<File>,
}

impl ScriptFile {
    /// Match FileMode.CreateNew: recording must never replace an existing file.
    pub fn create(path: &Path, format: ScriptFormat) -> io::Result<Self> {
        let file = OpenOptions::new().write(true).create_new(true).open(path)?;
        let mut output = BufWriter::with_capacity(4096, file);
        let encoder = ScriptEncoder::start(format, &mut output)?;
        Ok(Self {
            encoder: Some(encoder),
            output,
        })
    }

    pub fn write(&mut self, position: f64, value: f64) -> io::Result<()> {
        self.encoder
            .as_mut()
            .ok_or_else(|| io::Error::other("recording is already finalized"))?
            .write(&mut self.output, position, value)
    }

    /// Explicit finalization reports errors; Drop also closes normal and unwinding scopes.
    pub fn finish(mut self) -> io::Result<()> {
        self.finalize()
    }

    fn finalize(&mut self) -> io::Result<()> {
        if let Some(encoder) = self.encoder.take() {
            encoder.finish(&mut self.output)
        } else {
            Ok(())
        }
    }
}

impl Drop for ScriptFile {
    fn drop(&mut self) {
        // The recording owner calls finish to report failures. This fallback
        // retains the original using/finally behavior on early returns.
        let _ = self.finalize();
    }
}
