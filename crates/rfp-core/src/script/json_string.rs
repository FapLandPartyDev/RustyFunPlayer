//! Incremental JSON.NET13.0.3 quoted strings (MIT, James Newton-King).
//! Keep local scan and published cursor positions distinct: recovery observes
//! the published position after an escape, newline, refill or syntax failure.

use std::io;

use super::json_buffer::{Buffer, ReadChars};

#[derive(Debug, thiserror::Error)]
pub enum StringError {
    #[error(transparent)]
    Input(#[from] io::Error),
    #[error("unterminated string")]
    Unterminated,
    #[error("invalid JSON escape: {0:04x}")]
    Escape(u16),
    #[error("incomplete Unicode escape")]
    UnicodeEnd,
    #[error("invalid Unicode escape")]
    Unicode([u16; 4]),
}

/// The opening quote is already buffered at the current position. Newlines and
/// literal NUL/surrogate units are retained, while escaped surrogates follow
/// JSON.NET's replacement/pair rules. The closing quote is consumed.
pub fn read_string<R: ReadChars>(
    buffer: &mut Buffer<R>,
    quote: u16,
) -> Result<Vec<u16>, StringError> {
    read_reference(buffer, quote).map(|reference| reference.units)
}

#[derive(Debug)]
pub struct StringReference {
    pub units: Vec<u16>,
    /// Unescaped strings reference the input buffer. Escapes use the separate
    /// string buffer at index zero; Microsoft-date offset parsing observes it.
    pub start: usize,
}

pub fn read_reference<R: ReadChars>(
    buffer: &mut Buffer<R>,
    quote: u16,
) -> Result<StringReference, StringError> {
    assert!(matches!(quote, 34 | 39));
    assert_eq!(buffer.chars().get(buffer.position()), Some(&quote));
    buffer.advance(1);
    buffer.shift_if_needed();
    let initial = buffer.position();
    let mut cursor = initial;
    let mut written = initial;
    let mut decoded = Vec::new();
    loop {
        let unit = buffer.chars().get(cursor).copied().unwrap_or(0);
        cursor += 1;
        match unit {
            0 if buffer.chars().len() == cursor - 1 => {
                cursor -= 1;
                if buffer.read_data(true, 0)? == 0 {
                    advance_to(buffer, cursor);
                    return Err(StringError::Unterminated);
                }
            }
            92 => {
                advance_to(buffer, cursor);
                if !buffer.ensure(0, true)? {
                    return Err(StringError::Unterminated);
                }
                let escape_start = cursor - 1;
                let escaped = buffer.chars()[cursor];
                cursor += 1;
                let write = match escaped {
                    98 => 8,
                    116 => 9,
                    110 => 10,
                    102 => 12,
                    114 => 13,
                    34 | 39 | 47 | 92 => escaped,
                    117 => {
                        advance_to(buffer, cursor);
                        let mut value = unicode(buffer)?;
                        if (0xdc00..=0xdfff).contains(&value) {
                            value = 0xfffd;
                        } else if (0xd800..=0xdbff).contains(&value) {
                            loop {
                                if !buffer.ensure(2, true)?
                                    || buffer.chars()[buffer.position()..buffer.position() + 2]
                                        != [92, 117]
                                {
                                    value = 0xfffd;
                                    break;
                                }
                                let high = value;
                                buffer.advance(2);
                                value = unicode(buffer)?;
                                let another_high = (0xd800..=0xdbff).contains(&value);
                                let high = if (0xdc00..=0xdfff).contains(&value) {
                                    high
                                } else {
                                    0xfffd
                                };
                                append(&mut decoded, buffer, high, written, escape_start);
                                written = buffer.position();
                                if !another_high {
                                    break;
                                }
                            }
                        }
                        cursor = buffer.position();
                        value
                    }
                    _ => {
                        advance_to(buffer, cursor);
                        return Err(StringError::Escape(escaped));
                    }
                };
                append(&mut decoded, buffer, write, written, escape_start);
                written = cursor;
            }
            13 => {
                advance_to(buffer, cursor);
                let next = buffer.ensure(1, true)?;
                if next && buffer.chars()[buffer.position()] == 10 {
                    buffer.advance(1);
                }
                buffer.start_line();
                cursor = buffer.position();
            }
            10 => {
                advance_to(buffer, cursor);
                buffer.start_line();
            }
            34 | 39 if unit == quote => {
                let end = cursor - 1;
                if written == initial {
                    decoded.extend_from_slice(&buffer.chars()[initial..end]);
                } else if end > written {
                    decoded.extend_from_slice(&buffer.chars()[written..end]);
                }
                advance_to(buffer, cursor);
                return Ok(StringReference {
                    units: decoded,
                    start: if written == initial { initial } else { 0 },
                });
            }
            _ => {}
        }
    }
}

fn advance_to<R: ReadChars>(buffer: &mut Buffer<R>, position: usize) {
    buffer.advance(position - buffer.position());
}

fn append<R: ReadChars>(
    output: &mut Vec<u16>,
    buffer: &Buffer<R>,
    unit: u16,
    start: usize,
    end: usize,
) {
    if end > start {
        output.extend_from_slice(&buffer.chars()[start..end]);
    }
    output.push(unit);
}

fn unicode<R: ReadChars>(buffer: &mut Buffer<R>) -> Result<u16, StringError> {
    if !buffer.ensure(4, true)? {
        return Err(StringError::UnicodeEnd);
    }
    let source = &buffer.chars()[buffer.position()..buffer.position() + 4];
    let digits = [source[0], source[1], source[2], source[3]];
    let mut result = 0;
    for digit in digits {
        let value = match digit {
            48..=57 => digit - 48,
            65..=70 => digit - 65 + 10,
            97..=102 => digit - 97 + 10,
            _ => return Err(StringError::Unicode(digits)),
        };
        result = result * 16 + value;
    }
    buffer.advance(4);
    Ok(result)
}
