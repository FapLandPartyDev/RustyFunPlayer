//! JSON.NET13.0.3 number scanning (MIT, James Newton-King).
//! Validation/conversion happens after scanning; a scan error keeps the cursor
//! before the unexpected unit so configured recovery sees the same input.

use std::{io, ops::Range};

use super::json_buffer::{Buffer, ReadChars};

#[derive(Debug, thiserror::Error)]
pub enum ScanError {
    #[error(transparent)]
    Input(#[from] io::Error),
    #[error("unexpected character in number: {0:04x}")]
    Character(u16),
}

/// Return a range in the buffer, without allocating a second copy of the token.
/// The caller validates/converts it before any operation can compact the buffer.
pub fn scan<R: ReadChars>(buffer: &mut Buffer<R>) -> Result<Range<usize>, ScanError> {
    buffer.shift_if_needed();
    let initial = buffer.position();
    let mut cursor = initial;
    loop {
        let unit = buffer.chars().get(cursor).copied().unwrap_or(0);
        if unit == 0 {
            buffer.advance(cursor - buffer.position());
            if cursor == buffer.chars().len() && buffer.read_data(true, 0)? != 0 {
                continue;
            }
            return Ok(initial..cursor);
        }
        if matches!(unit, 43 | 45 | 46 | 48..=57 | 65..=70 | 88 | 97..=102 | 120) {
            cursor += 1;
            continue;
        }
        buffer.advance(cursor - buffer.position());
        if matches!(unit, 44 | 125 | 93 | 41 | 47) || white_space(unit) {
            return Ok(initial..cursor);
        }
        return Err(ScanError::Character(unit));
    }
}

// Char.IsWhiteSpace includes Unicode space separators, unlike the invariant
// numeric parser's narrower leading/trailing whitespace grammar.
pub fn white_space(unit: u16) -> bool {
    matches!(unit, 9..=13 | 32 | 0x85 | 0xa0 | 0x1680 | 0x2000..=0x200a | 0x2028 | 0x2029 | 0x202f | 0x205f | 0x3000)
}
