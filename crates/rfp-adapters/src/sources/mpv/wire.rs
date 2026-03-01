//! Original MPV control text and strict StreamWriter UTF-8 behavior.
//!
//! Control construction follows MultiFunPlayer 1.32.1 WriteAsync (MIT, Yoooi).
//! Buffer/encoder semantics follow dotnet/runtime v9.0.0 StreamWriter (MIT).

use rfp_core::{number::culture::NumberSymbols, text::ClrString, time::TimeSpan};

#[derive(Clone, Debug)]
pub enum Control {
    /// True pauses playback, as in the Rust transport's existing API.
    Pause(bool),
    Seek(TimeSpan),
    Speed(f64),
    Load(Option<ClrString>),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
pub enum WireError {
    #[error("mpv media path is null")]
    NullPath,
    #[error("mpv control text contains an unpaired UTF-16 surrogate")]
    InvalidUtf16,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct EncodeOutcome {
    /// Bytes produced before WriteLineAsync returns or throws. Remaining bytes
    /// in the output buffer belong to the subsequent disposal flush.
    pub write_len: usize,
    pub write_error: Option<WireError>,
    pub dispose_error: Option<WireError>,
}

#[derive(Debug, Default)]
pub struct ControlEncoder {
    text: Vec<u16>,
    chunk: Vec<u8>,
}

impl ControlEncoder {
    /// Reuse caller-owned output and scratch storage. Raw quoting is intentional:
    /// escaping a quote, control or newline changes the original mpv behavior.
    pub fn encode(
        &mut self,
        control: &Control,
        symbols: &NumberSymbols,
        newline: &[u8],
        output: &mut Vec<u8>,
    ) -> EncodeOutcome {
        self.text.clear();
        output.clear();
        match control {
            Control::Load(None) => {
                return EncodeOutcome {
                    write_error: Some(WireError::NullPath),
                    ..EncodeOutcome::default()
                };
            }
            Control::Load(Some(path)) => {
                self.text
                    .extend("{ \"command\": [\"loadfile\", \"".encode_utf16());
                self.text.extend(path.utf16_units().map(|unit| {
                    if unit == b'\\' as u16 {
                        b'/' as u16
                    } else {
                        unit
                    }
                }));
            }
            Control::Pause(paused) => {
                self.text
                    .extend("{ \"command\": [\"set_property\", \"pause\", \"".encode_utf16());
                self.text
                    .extend(if *paused { "yes" } else { "no" }.encode_utf16());
            }
            Control::Seek(time) => self.append_numeric("time-pos", time.seconds(), symbols),
            Control::Speed(value) => self.append_numeric("speed", *value, symbols),
        }
        self.text.extend("\"] }".encode_utf16());
        self.text
            .extend(newline.iter().map(|&byte| u16::from(byte)));
        let mut pending = None;
        for text in self.text.chunks(1024) {
            self.chunk.clear();
            if let Err(error) = encode_chunk(text, false, &mut pending, &mut self.chunk) {
                // GetBytes threw before resetting StreamWriter._charPos. During
                // unwind DisposeAsync retries this same buffer with flush=true.
                let write_len = output.len();
                self.chunk.clear();
                let dispose_error = encode_chunk(text, true, &mut pending, &mut self.chunk).err();
                if dispose_error.is_none() {
                    output.extend_from_slice(&self.chunk);
                }
                return EncodeOutcome {
                    write_len,
                    write_error: Some(error),
                    dispose_error,
                };
            }
            output.extend_from_slice(&self.chunk);
        }
        EncodeOutcome {
            write_len: output.len(),
            ..EncodeOutcome::default()
        }
    }

    fn append_numeric(&mut self, property: &str, value: f64, symbols: &NumberSymbols) {
        self.text
            .extend("{ \"command\": [\"set_property\", \"".encode_utf16());
        self.text.extend(property.encode_utf16());
        self.text.extend("\", \"".encode_utf16());
        let start = self.text.len();
        symbols.append_fixed(&mut self.text, value, 4);
        for unit in &mut self.text[start..] {
            if *unit == b',' as u16 {
                *unit = b'.' as u16;
            }
        }
    }
}

fn encode_chunk(
    input: &[u16],
    flush: bool,
    pending: &mut Option<u16>,
    output: &mut Vec<u8>,
) -> Result<(), WireError> {
    let mut index = 0;
    if let Some(high) = pending.take() {
        if let Some(&low @ 0xdc00..=0xdfff) = input.first() {
            scalar(
                output,
                0x10000 + ((u32::from(high) - 0xd800) << 10) + u32::from(low) - 0xdc00,
            )?;
            index = 1;
        } else if input.is_empty() && !flush {
            *pending = Some(high);
        } else {
            return Err(WireError::InvalidUtf16);
        }
    }
    while let Some(&unit) = input.get(index) {
        match unit {
            0xd800..=0xdbff => {
                if let Some(&low @ 0xdc00..=0xdfff) = input.get(index + 1) {
                    scalar(
                        output,
                        0x10000 + ((u32::from(unit) - 0xd800) << 10) + u32::from(low) - 0xdc00,
                    )?;
                    index += 1;
                } else if index + 1 == input.len() && !flush {
                    *pending = Some(unit);
                } else {
                    return Err(WireError::InvalidUtf16);
                }
            }
            0xdc00..=0xdfff => return Err(WireError::InvalidUtf16),
            _ => scalar(output, u32::from(unit))?,
        }
        index += 1;
    }
    Ok(())
}

fn scalar(output: &mut Vec<u8>, value: u32) -> Result<(), WireError> {
    let value = char::from_u32(value).ok_or(WireError::InvalidUtf16)?;
    let mut encoded = [0; 4];
    output.extend_from_slice(value.encode_utf8(&mut encoded).as_bytes());
    Ok(())
}
