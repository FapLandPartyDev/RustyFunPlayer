//! Stateful replacement decoding used by the original StreamReader encodings.

#[derive(Clone, Copy, Debug)]
pub(super) enum Encoding {
    Utf8,
    Utf16Le,
    Utf16Be,
    Utf32Le,
    Utf32Be,
}

impl Encoding {
    pub(super) fn max_chars(self) -> usize {
        match self {
            Self::Utf8 => 1025,
            Self::Utf16Le | Self::Utf16Be => 513,
            Self::Utf32Le | Self::Utf32Be => 514,
        }
    }
}

#[derive(Debug)]
pub(super) struct Decoder {
    encoding: Encoding,
    tail: [u8; 4],
    tail_len: usize,
    high_surrogate: Option<u16>,
}

impl Decoder {
    pub(super) fn new(encoding: Encoding) -> Self {
        Self {
            encoding,
            tail: [0; 4],
            tail_len: 0,
            high_surrogate: None,
        }
    }

    pub(super) fn decode(&mut self, input: &[u8], output: &mut [u16], flush: bool) -> usize {
        match self.encoding {
            Encoding::Utf8 => self.utf8(input, output, flush),
            Encoding::Utf16Le | Encoding::Utf16Be => self.utf16(input, output, flush),
            Encoding::Utf32Le | Encoding::Utf32Be => self.utf32(input, output, flush),
        }
    }

    fn utf8(&mut self, input: &[u8], output: &mut [u16], flush: bool) -> usize {
        // The ordinary ASCII/UTF-8 path reads directly from the byte buffer.
        // Only a sequence split across reads needs a combined scratch slice.
        let mut scratch;
        let mut remaining = if self.tail_len == 0 {
            input
        } else {
            scratch = [0; 1027];
            scratch[..self.tail_len].copy_from_slice(&self.tail[..self.tail_len]);
            scratch[self.tail_len..self.tail_len + input.len()].copy_from_slice(input);
            &scratch[..self.tail_len + input.len()]
        };
        self.tail_len = 0;
        let mut count = 0;
        while !remaining.is_empty() {
            match std::str::from_utf8(remaining) {
                Ok(text) => {
                    for unit in text.encode_utf16() {
                        output[count] = unit;
                        count += 1;
                    }
                    break;
                }
                Err(error) => {
                    let valid = error.valid_up_to();
                    for unit in String::from_utf8_lossy(&remaining[..valid]).encode_utf16() {
                        output[count] = unit;
                        count += 1;
                    }
                    remaining = &remaining[valid..];
                    if let Some(invalid) = error.error_len() {
                        output[count] = 0xfffd;
                        count += 1;
                        remaining = &remaining[invalid..];
                    } else {
                        if flush {
                            output[count] = 0xfffd;
                            count += 1;
                        } else {
                            self.tail[..remaining.len()].copy_from_slice(remaining);
                            self.tail_len = remaining.len();
                        }
                        break;
                    }
                }
            }
        }
        count
    }

    fn utf16(&mut self, input: &[u8], output: &mut [u16], flush: bool) -> usize {
        let mut count = 0;
        for &byte in input {
            self.tail[self.tail_len] = byte;
            self.tail_len += 1;
            if self.tail_len != 2 {
                continue;
            }
            self.tail_len = 0;
            let unit = if matches!(self.encoding, Encoding::Utf16Le) {
                u16::from_le_bytes([self.tail[0], self.tail[1]])
            } else {
                u16::from_be_bytes([self.tail[0], self.tail[1]])
            };
            if let Some(high) = self.high_surrogate.take() {
                if (0xdc00..=0xdfff).contains(&unit) {
                    output[count] = high;
                    output[count + 1] = unit;
                    count += 2;
                    continue;
                }
                output[count] = 0xfffd;
                count += 1;
            }
            if (0xd800..=0xdbff).contains(&unit) {
                self.high_surrogate = Some(unit);
            } else {
                output[count] = if (0xdc00..=0xdfff).contains(&unit) {
                    0xfffd
                } else {
                    unit
                };
                count += 1;
            }
        }
        if flush {
            if self.high_surrogate.take().is_some() {
                output[count] = 0xfffd;
                count += 1;
            }
            if self.tail_len != 0 {
                output[count] = 0xfffd;
                count += 1;
                self.tail_len = 0;
            }
        }
        count
    }

    fn utf32(&mut self, input: &[u8], output: &mut [u16], flush: bool) -> usize {
        let mut count = 0;
        for &byte in input {
            self.tail[self.tail_len] = byte;
            self.tail_len += 1;
            if self.tail_len != 4 {
                continue;
            }
            self.tail_len = 0;
            let scalar = if matches!(self.encoding, Encoding::Utf32Le) {
                u32::from_le_bytes(self.tail)
            } else {
                u32::from_be_bytes(self.tail)
            };
            let scalar = char::from_u32(scalar).unwrap_or(char::REPLACEMENT_CHARACTER);
            count += scalar.encode_utf16(&mut output[count..]).len();
        }
        if flush && self.tail_len != 0 {
            output[count] = 0xfffd;
            count += 1;
            self.tail_len = 0;
        }
        count
    }
}
