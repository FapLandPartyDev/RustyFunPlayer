//! Canonical IPv6 host text from dotnet/runtime v9.0.0 IPv6AddressHelper (MIT).
//!
//! URI validation accepts scope text and one- or two-digit prefixes that differ
//! from IPAddress/standard-library parsing. Keep raw UTF-16 until host formatting.

use std::ops::Range;

use crate::text::ClrString;

use super::ipv4;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ParsedAddress {
    pub words: [u16; 8],
    /// Newly encountered scope, including '%'. None leaves an existing CLR
    /// scope reference untouched; it does not instruct the caller to clear it.
    pub scope_id: Option<ClrString>,
    pub end: usize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
pub enum ParseError {
    #[error("IPv6 canonicalization accessed an invalid index")]
    IndexOutOfRange,
    #[error("IPv6 canonicalization encountered a non-hexadecimal digit")]
    Argument,
}

impl ParseError {
    #[cfg(feature = "oracle")]
    pub fn clr_exception_name(self) -> &'static str {
        match self {
            Self::IndexOutOfRange => "IndexOutOfRangeException",
            Self::Argument => "ArgumentException",
        }
    }
}

/// Match Uri's IsValid, with start immediately after '[' and an exclusive end.
/// On rejection the managed helper leaves its supplied end unchanged.
pub fn valid_end(input: &[u16], start: usize, end: usize) -> Option<usize> {
    if start >= end || end > input.len() {
        return None;
    }
    if input[start] == 58 && input.get(start + 1).filter(|_| start + 1 < end) != Some(&58) {
        return None;
    }
    let mut sequences = 0;
    let mut length = 0;
    let mut compressed = false;
    let mut embedded = false;
    let mut prefix = false;
    let mut expecting_number = true;
    let mut last_sequence = 1;
    let mut index = start;
    while index < end {
        let unit = input[index];
        if if prefix {
            is_digit(unit)
        } else {
            hex_digit(unit).is_some()
        } {
            length += 1;
            expecting_number = false;
            index += 1;
            continue;
        }
        if length > 4 {
            return None;
        }
        if length != 0 {
            sequences += 1;
            last_sequence = index - length;
        }
        let unit = if unit == 37 {
            // Scope IDs accept every UTF-16 unit, including NUL and unpaired
            // surrogates, until a closing bracket or prefix delimiter.
            loop {
                index += 1;
                if index == end {
                    return None;
                }
                if matches!(input[index], 93 | 47) {
                    break input[index];
                }
            }
        } else {
            unit
        };
        match unit {
            93 => {
                let expected = 8 + usize::from(prefix);
                return (!expecting_number
                    && (!prefix || (1..=2).contains(&length))
                    && if compressed {
                        sequences < expected
                    } else {
                        sequences == expected
                    })
                .then_some(index + 1);
            }
            58 => {
                if index > 0 && input[index - 1] == 58 {
                    if compressed {
                        return None;
                    }
                    compressed = true;
                    expecting_number = false;
                } else {
                    expecting_number = true;
                }
            }
            47 => {
                if sequences == 0 || prefix {
                    return None;
                }
                prefix = true;
                expecting_number = true;
            }
            46 => {
                if embedded {
                    return None;
                }
                let consumed = ipv4::canonical_end(&input[last_sequence..end], true, false)?;
                sequences += 1;
                embedded = true;
                index = last_sequence + consumed - 1;
            }
            _ => return None,
        }
        length = 0;
        index += 1;
    }
    None
}

/// Validate and parse a bracketed URI host. The prefix is accepted and ignored,
/// and the scope is retained separately rather than included in Host text.
pub fn parse(input: &[u16], start: usize, end: usize) -> Result<Option<ParsedAddress>, ParseError> {
    if input.get(start) != Some(&91) {
        return Ok(None);
    }
    let Some(end) = valid_end(input, start + 1, end) else {
        return Ok(None);
    };
    parse_validated(input, start, end).map(Some)
}

fn parse_validated(input: &[u16], start: usize, end: usize) -> Result<ParsedAddress, ParseError> {
    // The native canonicalizer receives the complete string rather than the
    // validator's end. With unusual offsets its legacy IPv4 scan can even move
    // that end into the prefix, so it cannot bound the subsequent parse.
    let body_end = input[start..]
        .iter()
        .position(|&unit| unit == 93)
        .map_or(input.len(), |offset| start + offset);
    let mut words = [0_u16; 8];
    let mut count = 0;
    let mut number = 0_u16;
    let mut number_valid = true;
    let mut compressor = None;
    let mut scope_id = None;
    let mut index = start + 1;
    while index < body_end {
        match input[index] {
            37 => {
                if number_valid {
                    *words.get_mut(count).ok_or(ParseError::IndexOutOfRange)? = number;
                    count += 1;
                    number_valid = false;
                }
                let scope_end = input[index + 1..body_end]
                    .iter()
                    .position(|&unit| unit == 47)
                    .map_or(body_end, |offset| index + 1 + offset);
                scope_id = Some(ClrString::from_utf16(&input[index..scope_end]));
                break;
            }
            58 => {
                *words.get_mut(count).ok_or(ParseError::IndexOutOfRange)? = number;
                count += 1;
                number = 0;
                index += 1;
                if *input.get(index).ok_or(ParseError::IndexOutOfRange)? == 58 {
                    compressor = Some(count);
                    index += 1;
                } else if compressor.is_none() && count < 6 {
                    continue;
                }
                let mut lookahead = index;
                while lookahead < body_end
                    && lookahead < index + 4
                    && !matches!(input[lookahead], 93 | 58 | 37 | 47)
                {
                    if input[lookahead] == 46 {
                        let ipv4_end = input[lookahead..body_end]
                            .iter()
                            .position(|&unit| matches!(unit, 47 | 37))
                            .map_or(body_end, |offset| lookahead + offset);
                        let mut octets = [0_u8; 4];
                        let mut current = index;
                        for octet in &mut octets {
                            let mut decimal = 0_i32;
                            while current < ipv4_end && !matches!(input[current], 46 | 58) {
                                decimal = decimal
                                    .wrapping_mul(10)
                                    .wrapping_add(i32::from(input[current]) - 48);
                                current += 1;
                            }
                            *octet = decimal as u8;
                            current += 1;
                        }
                        *words.get_mut(count).ok_or(ParseError::IndexOutOfRange)? =
                            u16::from_be_bytes([octets[0], octets[1]]);
                        *words
                            .get_mut(count + 1)
                            .ok_or(ParseError::IndexOutOfRange)? =
                            u16::from_be_bytes([octets[2], octets[3]]);
                        count += 2;
                        index = ipv4_end;
                        number_valid = false;
                        break;
                    }
                    lookahead += 1;
                }
            }
            47 => {
                if number_valid {
                    *words.get_mut(count).ok_or(ParseError::IndexOutOfRange)? = number;
                    count += 1;
                    number_valid = false;
                }
                if body_end == input.len() {
                    return Err(ParseError::IndexOutOfRange);
                }
                break;
            }
            unit => {
                number = number
                    .wrapping_mul(16)
                    .wrapping_add(hex_digit(unit).ok_or(ParseError::Argument)?);
                index += 1;
            }
        }
    }
    if number_valid {
        *words.get_mut(count).ok_or(ParseError::IndexOutOfRange)? = number;
        count += 1;
    }
    if let Some(compressor) = compressor.filter(|_| count < 8) {
        for offset in 0..count - compressor {
            let from = count - 1 - offset;
            words[7 - offset] = words[from];
            words[from] = 0;
        }
    }
    Ok(ParsedAddress {
        words,
        scope_id,
        end,
    })
}

fn is_digit(unit: u16) -> bool {
    (48..=57).contains(&unit)
}

fn hex_digit(unit: u16) -> Option<u16> {
    match unit {
        48..=57 => Some(unit - 48),
        65..=70 => Some(unit - 65 + 10),
        97..=102 => Some(unit - 97 + 10),
        _ => None,
    }
}

pub fn canonical_name(words: &[u16; 8]) -> String {
    let compression = compression_range(words);
    let embedded = has_embedded_ipv4(words);
    let mut result = String::with_capacity(48);
    result.push('[');
    for index in 0..8 {
        if embedded && index == 6 {
            result.push(':');
            for (index, byte) in [words[6] >> 8, words[6] & 255, words[7] >> 8, words[7] & 255]
                .into_iter()
                .enumerate()
            {
                if index != 0 {
                    result.push('.');
                }
                decimal(&mut result, byte as u8);
            }
            break;
        }
        if let Some(range) = &compression {
            if range.start == index {
                result.push(':');
            }
            if range.start <= index && range.end == 8 {
                result.push(':');
                break;
            }
            if range.contains(&index) {
                continue;
            }
        }
        if index != 0 {
            result.push(':');
        }
        hex(&mut result, words[index]);
    }
    result.push(']');
    result
}

pub fn is_loopback(words: &[u16; 8]) -> bool {
    words[..5].iter().all(|&word| word == 0)
        && ((words[5] == 0 && words[6] == 0 && words[7] == 1)
            || (words[6] == 0x7f00 && words[7] == 1 && matches!(words[5], 0 | 0xffff)))
}

fn compression_range(words: &[u16; 8]) -> Option<Range<usize>> {
    let mut length = 0;
    let mut best = 0..0;
    for (index, &word) in words.iter().enumerate() {
        if word == 0 {
            length += 1;
            if length > best.len() {
                best = index + 1 - length..index + 1;
            }
        } else {
            length = 0;
        }
    }
    (best.len() > 1).then_some(best)
}

fn has_embedded_ipv4(words: &[u16; 8]) -> bool {
    (words[..4].iter().all(|&word| word == 0)
        && words[6] != 0
        && ((words[4] == 0 && matches!(words[5], 0 | 0xffff))
            || (words[4] == 0xffff && words[5] == 0)))
        || (words[4] == 0 && words[5] == 0x5efe)
}

fn hex(output: &mut String, word: u16) {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut started = false;
    for shift in (0..4).rev() {
        let digit = usize::from((word >> (shift * 4)) & 15);
        if digit != 0 || started || shift == 0 {
            output.push(char::from(DIGITS[digit]));
            started = true;
        }
    }
}

fn decimal(output: &mut String, byte: u8) {
    if byte >= 100 {
        output.push(char::from(b'0' + byte / 100));
    }
    if byte >= 10 {
        output.push(char::from(b'0' + (byte / 10) % 10));
    }
    output.push(char::from(b'0' + byte % 10));
}
