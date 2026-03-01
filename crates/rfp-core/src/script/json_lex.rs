//! JSON.NET13.0.3 keywords and comments (MIT, James Newton-King).
//! Lookahead/refill and cursor publication are part of error recovery.

use std::{io, ops::Range};

use super::{
    json_buffer::{Buffer, ReadChars},
    json_number::white_space,
};

#[derive(Debug, thiserror::Error)]
pub enum LexError {
    #[error(transparent)]
    Input(#[from] io::Error),
    #[error("unexpected end while matching a keyword")]
    LiteralEnd,
    #[error("unexpected end while parsing a comment")]
    CommentEnd,
    #[error("invalid comment marker: {0:04x}")]
    CommentMarker(u16),
}

/// Match a nonempty ASCII keyword, consuming only a matched prefix on failure.
pub fn match_value<R: ReadChars>(
    buffer: &mut Buffer<R>,
    expected: &[u8],
) -> Result<bool, LexError> {
    assert!(!expected.is_empty() && expected.is_ascii());
    if !buffer.ensure(expected.len() - 1, true)? {
        buffer.advance(buffer.chars().len() - buffer.position());
        return Err(LexError::LiteralEnd);
    }
    for (index, &unit) in expected.iter().enumerate() {
        if buffer.chars()[buffer.position() + index] != u16::from(unit) {
            buffer.advance(index);
            return Ok(false);
        }
    }
    buffer.advance(expected.len());
    Ok(true)
}

/// A closing parenthesis is a separator only in Constructor/ConstructorStart.
pub fn literal<R: ReadChars>(
    buffer: &mut Buffer<R>,
    expected: &[u8],
    constructor: bool,
) -> Result<bool, LexError> {
    if !match_value(buffer, expected)? {
        return Ok(false);
    }
    if !buffer.ensure(0, false)? {
        return Ok(true);
    }
    let unit = buffer.chars()[buffer.position()];
    Ok(match unit {
        0 | 125 | 93 | 44 => true,
        41 => constructor,
        47 => buffer.ensure(1, false)? && matches!(buffer.chars()[buffer.position() + 1], 42 | 47),
        _ => white_space(unit),
    })
}

/// The first slash is already buffered. Return a range so typed reads can
/// ignore the comment without allocating its text. A line comment leaves its
/// newline for the caller; block-comment newlines update the shared counters.
pub fn comment<R: ReadChars>(buffer: &mut Buffer<R>) -> Result<Range<usize>, LexError> {
    assert_eq!(buffer.chars().get(buffer.position()), Some(&47));
    buffer.advance(1);
    if !buffer.ensure(1, false)? {
        return Err(LexError::CommentEnd);
    }
    let single = match buffer.chars()[buffer.position()] {
        42 => false,
        47 => true,
        unit => return Err(LexError::CommentMarker(unit)),
    };
    buffer.advance(1);
    let initial = buffer.position();
    loop {
        let unit = buffer.chars().get(buffer.position()).copied().unwrap_or(0);
        match unit {
            0 if buffer.position() == buffer.chars().len() => {
                if buffer.read_data(true, 0)? == 0 {
                    return if single {
                        Ok(initial..buffer.position())
                    } else {
                        Err(LexError::CommentEnd)
                    };
                }
            }
            42 => {
                buffer.advance(1);
                if !single && buffer.ensure(0, true)? && buffer.chars()[buffer.position()] == 47 {
                    let end = buffer.position() - 1;
                    buffer.advance(1);
                    return Ok(initial..end);
                }
            }
            10 | 13 if single => return Ok(initial..buffer.position()),
            13 => {
                buffer.advance(1);
                let next = buffer.ensure(1, true)?;
                if next && buffer.chars()[buffer.position()] == 10 {
                    buffer.advance(1);
                }
                buffer.start_line();
            }
            10 => {
                buffer.advance(1);
                buffer.start_line();
            }
            _ => buffer.advance(1),
        }
    }
}
