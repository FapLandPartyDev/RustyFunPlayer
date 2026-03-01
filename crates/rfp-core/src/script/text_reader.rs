//! Synchronous .NET9 StreamReader byte/BOM/refill behavior (MIT, .NET Foundation).
//! UTF-16 reads preserve the original requested sizes and short-read boundaries.

use std::io::{self, Read};

mod decoder;
use decoder::{Decoder, Encoding};

#[derive(Debug)]
pub struct TextReader<R> {
    stream: R,
    bytes: [u8; 1024],
    byte_len: usize,
    byte_pos: usize,
    chars: [u16; 1025],
    char_len: usize,
    char_pos: usize,
    decoder: Decoder,
    max_chars: usize,
    check_preamble: bool,
    detect_encoding: bool,
    blocked: bool,
}

impl<R: Read> TextReader<R> {
    pub fn new(stream: R) -> Self {
        Self {
            stream,
            bytes: [0; 1024],
            byte_len: 0,
            byte_pos: 0,
            chars: [0; 1025],
            char_len: 0,
            char_pos: 0,
            decoder: Decoder::new(Encoding::Utf8),
            max_chars: 1025,
            check_preamble: true,
            detect_encoding: true,
            blocked: false,
        }
    }

    pub fn into_inner(self) -> R {
        self.stream
    }

    /// An error may follow earlier writes into `output`. As in StreamReader,
    /// those partial characters are not returned as a successful read.
    pub fn read(&mut self, output: &mut [u16]) -> io::Result<usize> {
        let mut count = 0;
        let mut direct = false;
        while count < output.len() {
            let mut available = self.char_len - self.char_pos;
            if available == 0 {
                (available, direct) = self.refill(&mut output[count..])?;
            }
            if available == 0 {
                break;
            }
            let copied = available.min(output.len() - count);
            if !direct {
                output[count..count + copied]
                    .copy_from_slice(&self.chars[self.char_pos..self.char_pos + copied]);
                self.char_pos += copied;
            }
            count += copied;
            if self.blocked {
                break;
            }
        }
        Ok(count)
    }

    /// ReadLine recognizes CR, LF and CRLF. A terminal CR still probes the
    /// following buffer before returning, so a read error cannot be hidden.
    pub fn read_line(&mut self) -> io::Result<Option<Vec<u16>>> {
        if self.char_pos == self.char_len && self.refill(&mut [])?.0 == 0 {
            return Ok(None);
        }
        let mut line = Vec::new();
        loop {
            let remaining = &self.chars[self.char_pos..self.char_len];
            if let Some(index) = remaining.iter().position(|&unit| matches!(unit, 10 | 13)) {
                let delimiter = remaining[index];
                line.extend_from_slice(&remaining[..index]);
                self.char_pos += index + 1;
                if delimiter == 13 {
                    if self.char_pos == self.char_len {
                        self.refill(&mut [])?;
                    }
                    if self.char_pos < self.char_len && self.chars[self.char_pos] == 10 {
                        self.char_pos += 1;
                    }
                }
                return Ok(Some(line));
            }
            line.extend_from_slice(remaining);
            self.char_pos = self.char_len;
            if self.refill(&mut [])?.0 == 0 {
                return Ok(Some(line));
            }
        }
    }

    fn refill(&mut self, output: &mut [u16]) -> io::Result<(usize, bool)> {
        self.char_len = 0;
        self.char_pos = 0;
        if !self.check_preamble {
            self.byte_len = 0;
        }
        let mut direct = output.len() >= self.max_chars;
        let count = loop {
            let start = if self.check_preamble {
                self.byte_pos
            } else {
                0
            };
            let read = self.stream.read(&mut self.bytes[start..])?;
            if read > self.bytes.len() - start {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "stream returned an invalid read count",
                ));
            }
            if !self.check_preamble {
                self.byte_len = read;
            } else if read != 0 {
                self.byte_len += read;
            }
            if read == 0 {
                let count = self.decode(output, direct, true);
                self.byte_pos = 0;
                self.byte_len = 0;
                break count;
            }
            self.blocked = self.byte_len < self.bytes.len();
            if self.preamble() {
                continue;
            }
            if self.detect_encoding && self.byte_len >= 2 {
                self.detect();
                direct = output.len() >= self.max_chars;
            }
            let count = self.decode(output, direct, false);
            if count != 0 {
                break count;
            }
        };
        // Empty output selects the buffered ReadBuffer() overload used by
        // ReadLine. Only the span overload applies the user's short-read test.
        if !output.is_empty() {
            self.blocked &= count < output.len();
        }
        Ok((count, direct))
    }

    fn decode(&mut self, output: &mut [u16], direct: bool, flush: bool) -> usize {
        if direct {
            self.decoder
                .decode(&self.bytes[..self.byte_len], output, flush)
        } else {
            self.char_len =
                self.decoder
                    .decode(&self.bytes[..self.byte_len], &mut self.chars, flush);
            self.char_len
        }
    }

    fn compress(&mut self, count: usize) {
        self.bytes.copy_within(count..self.byte_len, 0);
        self.byte_len -= count;
    }

    fn preamble(&mut self) -> bool {
        if !self.check_preamble {
            return false;
        }
        const PREAMBLE: [u8; 3] = [0xef, 0xbb, 0xbf];
        let end = self.byte_len.min(PREAMBLE.len());
        if self.bytes[self.byte_pos..end] != PREAMBLE[self.byte_pos..end] {
            self.byte_pos = 0;
            self.check_preamble = false;
            return false;
        }
        self.byte_pos = end;
        if end == PREAMBLE.len() {
            self.compress(end);
            self.byte_pos = 0;
            self.check_preamble = false;
            self.detect_encoding = false;
        }
        self.check_preamble
    }

    fn detect(&mut self) {
        self.detect_encoding = false;
        let (encoding, count) = match (&self.bytes[..self.byte_len], self.byte_len) {
            ([0xfe, 0xff, ..], _) => (Encoding::Utf16Be, 2),
            ([0xff, 0xfe, 0, 0, ..], _) => (Encoding::Utf32Le, 4),
            ([0xff, 0xfe, ..], _) => (Encoding::Utf16Le, 2),
            ([0xef, 0xbb, 0xbf, ..], _) => (Encoding::Utf8, 3),
            ([0, 0, 0xfe, 0xff, ..], _) => (Encoding::Utf32Be, 4),
            (_, length) => {
                self.detect_encoding = length == 2;
                return;
            }
        };
        self.decoder = Decoder::new(encoding);
        self.max_chars = encoding.max_chars();
        self.compress(count);
    }
}
