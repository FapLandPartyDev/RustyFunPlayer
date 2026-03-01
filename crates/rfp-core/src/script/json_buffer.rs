//! JSON.NET13.0.3's UTF-16 refill/compaction boundary (MIT, James Newton-King).
//! This is the input buffer for the streaming reader, not a JSON deserializer.

use std::io::{self, Read};

use super::text_reader::TextReader;

/// Character reads are atomic results: an error must not expose partial output
/// as a successful prefix. Both byte streams and original text inputs use this
/// boundary before JSON tokenization.
pub trait ReadChars {
    fn read_chars(&mut self, output: &mut [u16]) -> io::Result<usize>;
}

impl<R: Read> ReadChars for TextReader<R> {
    fn read_chars(&mut self, output: &mut [u16]) -> io::Result<usize> {
        self.read(output)
    }
}

/// StringReader input already consists of CLR code units: it has neither BOM
/// detection nor a decoder that could replace literal unpaired surrogates.
impl ReadChars for &[u16] {
    fn read_chars(&mut self, output: &mut [u16]) -> io::Result<usize> {
        let length = output.len().min(self.len());
        output[..length].copy_from_slice(&self[..length]);
        *self = &self[length..];
        Ok(length)
    }
}

#[derive(Debug)]
pub struct Buffer<R> {
    source: R,
    chars: Vec<u16>,
    used: usize,
    position: usize,
    line_start: i32,
    line_number: i32,
    eof: bool,
}

impl<R: ReadChars> Buffer<R> {
    pub fn new(source: R) -> Self {
        Self {
            source,
            chars: vec![0; 1024],
            used: 0,
            position: 0,
            line_start: 0,
            line_number: 1,
            eof: false,
        }
    }

    pub fn into_inner(self) -> R {
        self.source
    }

    pub fn position(&self) -> usize {
        self.position
    }

    pub fn line_start(&self) -> i32 {
        self.line_start
    }

    pub fn line_number(&self) -> i32 {
        self.line_number
    }

    pub fn column(&self) -> i32 {
        (self.position as i32).wrapping_sub(self.line_start)
    }

    pub fn capacity(&self) -> usize {
        self.chars.len()
    }

    pub fn is_end_of_file(&self) -> bool {
        self.eof
    }

    /// The initialized input excludes the sentinel; embedded NUL is input.
    pub fn chars(&self) -> &[u16] {
        &self.chars[..self.used]
    }

    pub fn advance(&mut self, count: usize) {
        assert!(count <= self.used - self.position);
        self.position += count;
    }

    /// ProcessValueComma publishes its error at the advanced position, then
    /// restores this one character so configured recovery sees the comma.
    pub(crate) fn rewind_one(&mut self) {
        assert!(self.position > 0);
        self.position -= 1;
    }

    /// Called after consuming a newline. Compaction keeps this relative origin
    /// even when it becomes negative, preserving error line/column positions.
    pub fn start_line(&mut self) {
        self.line_number = self.line_number.wrapping_add(1);
        self.line_start = self.position as i32;
    }

    pub fn shift_if_needed(&mut self) {
        let length = self.chars.len();
        if (length - self.position) as f64 <= length as f64 * 0.1 || length >= i32::MAX as usize / 2
        {
            self.compact();
            self.chars[self.used] = 0;
        }
    }

    fn compact(&mut self) {
        self.chars.copy_within(self.position..self.used, 0);
        self.used -= self.position;
        self.line_start = self.line_start.wrapping_sub(self.position as i32);
        self.position = 0;
    }

    pub fn read_data(&mut self, append: bool, required: usize) -> io::Result<usize> {
        if self.eof {
            return Ok(0);
        }
        if self.used + required >= self.chars.len() - 1 {
            if append {
                let doubled = (self.chars.len() * 2).min(i32::MAX as usize);
                let length = doubled.max(self.used + required + 1);
                self.chars.resize(length, 0);
            } else {
                let remaining = self.used - self.position;
                if remaining + required + 1 >= self.chars.len() {
                    // JSON.NET allocates before copying. Preserve allocation
                    // order rather than silently doubling this branch.
                    let mut replacement = vec![0; remaining + required + 1];
                    replacement[..remaining].copy_from_slice(&self.chars[self.position..self.used]);
                    self.chars = replacement;
                    self.line_start = self.line_start.wrapping_sub(self.position as i32);
                    self.position = 0;
                    self.used = remaining;
                } else {
                    self.compact();
                }
            }
        }
        let end = self.chars.len() - 1;
        let read = self.source.read_chars(&mut self.chars[self.used..end])?;
        if read > end - self.used {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "invalid character read count",
            ));
        }
        self.used += read;
        self.eof = read == 0;
        self.chars[self.used] = 0;
        Ok(read)
    }

    /// Ensure a relative lookahead without consuming it. Appending retains a
    /// token's earlier characters; non-appending may compact consumed input.
    pub fn ensure(&mut self, relative: usize, append: bool) -> io::Result<bool> {
        if self.position + relative < self.used {
            return Ok(true);
        }
        if self.eof {
            return Ok(false);
        }
        let required = self.position + relative - self.used + 1;
        let mut read = 0;
        loop {
            let count = self.read_data(append, required - read)?;
            if count == 0 {
                return Ok(false);
            }
            read += count;
            if read >= required {
                return Ok(true);
            }
        }
    }
}
