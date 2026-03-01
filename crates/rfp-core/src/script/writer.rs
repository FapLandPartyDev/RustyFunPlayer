use std::{
    fmt::Write as _,
    io::{self, Write},
};

use crate::formatting::{General, StackBuffer};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ScriptFormat {
    #[default]
    Funscript,
    Csv,
}

impl ScriptFormat {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Funscript => "funscript",
            Self::Csv => "csv",
        }
    }
}

/// Streaming encoding only; the adapter owns files, clocks and recording lifecycle.
/// The encoder borrows no sink; call finish after the last sample.
#[derive(Debug)]
pub struct ScriptEncoder {
    format: ScriptFormat,
    first: bool,
}

impl ScriptEncoder {
    pub fn start(format: ScriptFormat, output: &mut impl Write) -> io::Result<Self> {
        output.write_all(match format {
            ScriptFormat::Funscript => b"{ \"actions\": [",
            ScriptFormat::Csv => b"position;value\n",
        })?;
        Ok(Self {
            format,
            first: true,
        })
    }

    pub fn write(&mut self, output: &mut impl Write, position: f64, value: f64) -> io::Result<()> {
        // Bound by two shortest f64 strings plus punctuation. Emit one complete
        // record per stream write, as upstream does, without allocating a String.
        let mut record = StackBuffer::<128>::new();
        match self.format {
            ScriptFormat::Funscript => {
                if !self.first {
                    output.write_all(b",")?;
                }
                let at = (position * 1000.0).round_ties_even() as i32;
                let pos = (value * 100.0).clamp(0.0, 100.0);
                write!(record, "{{\"at\":{at},\"pos\":{}}}", General(pos))
                    .map_err(io::Error::other)?;
                output.write_all(record.as_str().map_err(io::Error::other)?.as_bytes())?;
                self.first = false;
            }
            ScriptFormat::Csv => {
                writeln!(record, "{};{}", General(position), General(value))
                    .map_err(io::Error::other)?;
                output.write_all(record.as_str().map_err(io::Error::other)?.as_bytes())?;
            }
        }
        Ok(())
    }

    pub fn finish(self, output: &mut impl Write) -> io::Result<()> {
        if self.format == ScriptFormat::Funscript {
            output.write_all(b"]}")?;
        }
        output.flush()
    }
}
