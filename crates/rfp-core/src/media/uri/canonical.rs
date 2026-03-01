//! Canonical-form scan from dotnet/runtime v9.0.0 Uri.CheckCanonical (MIT).

use super::{iri, percent, syntax};

pub const ESCAPED: u8 = 1;
pub const DISPLAY: u8 = 2;
pub const DOT_SLASH: u8 = 4;
pub const NON_ASCII: u8 = 8;
pub const BACKSLASH: u8 = 0x10;
pub const RESERVED: u8 = 0x20;
pub const NOT_IRI: u8 = 0x40;
pub const ESCAPED_DOT_SLASH: u8 = 0x80;
pub const DUMMY: u16 = 0xffff;
pub const EOL: u16 = 0xfffe;

/// `start..end` must be within the original, complete UTF-16 string. The source
/// scan can inspect the character immediately after `end` for dot segments.
pub fn scan(
    text: &[u16],
    start: usize,
    end: usize,
    delimiter: u16,
    syntax_flags: u32,
    implicit_file: bool,
    has_unicode: bool,
) -> (usize, u8) {
    assert!(start <= end && end <= text.len());
    let mut result = 0;
    let mut needs_escaping = false;
    let mut found_escaping = false;
    let mut index = start;
    while index < end {
        let unit = text[index];
        if unit <= 0x1f || (0x7f..=0x9f).contains(&unit) {
            needs_escaping = true;
            found_escaping = true;
            result |= RESERVED;
        } else if unit > 0x7e {
            if syntax_flags & syntax::ALLOW_IRI_PARSING != 0 {
                result |= NON_ASCII;
                let scalar = if (0xd800..=0xdbff).contains(&unit) {
                    text.get(index + 1)
                        .filter(|&&low| index + 1 < end && (0xdc00..=0xdfff).contains(&low))
                        .map(|&low| {
                            0x10000 + ((u32::from(unit) - 0xd800) << 10) + u32::from(low) - 0xdc00
                        })
                } else {
                    Some(u32::from(unit))
                };
                if !scalar.is_some_and(|scalar| iri::unicode_allowed(scalar, true)) {
                    result |= NOT_IRI;
                }
            }
            needs_escaping = true;
        } else if unit == delimiter
            || (delimiter == 63 && unit == 35 && syntax_flags & syntax::MAY_HAVE_FRAGMENT != 0)
        {
            break;
        } else if unit == 63 {
            if implicit_file || (syntax_flags & syntax::MAY_HAVE_QUERY == 0 && delimiter != EOL) {
                result |= RESERVED;
                found_escaping = true;
                needs_escaping = true;
            }
        } else if unit == 35 {
            needs_escaping = true;
            if implicit_file || syntax_flags & syntax::MAY_HAVE_FRAGMENT == 0 {
                result |= RESERVED;
                found_escaping = true;
            }
        } else if matches!(unit, 47 | 92) {
            if unit == 92 {
                result |= BACKSLASH;
            }
            if index + 1 != end && matches!(text[index + 1], 47 | 92) {
                result |= DOT_SLASH;
            }
        } else if unit == 46 {
            // Keep the original expression's precedence and lookahead beyond
            // a caller-specified end, including the string's NUL terminator.
            if (result & DOT_SLASH == 0 && index + 1 == end)
                || matches!(
                    text.get(index + 1).copied().unwrap_or(0),
                    46 | 47 | 92 | 63 | 35
                )
            {
                result |= DOT_SLASH;
            }
        } else if (unit <= 34 && unit != 33)
            || (91..=94).contains(&unit)
            || matches!(unit, 60 | 62 | 96)
        {
            needs_escaping = true;
            if has_unicode {
                result |= NOT_IRI;
            }
        } else if (123..=125).contains(&unit) {
            needs_escaping = true;
        } else if unit == 37 {
            found_escaping = true;
            if index + 2 < end
                && let Some(decoded) = percent::decode(text[index + 1], text[index + 2])
            {
                if matches!(decoded, 46 | 47 | 92) {
                    result |= ESCAPED_DOT_SLASH;
                }
                index += 3;
                continue;
            }
            needs_escaping = true;
        }
        index += 1;
    }
    if !found_escaping {
        result |= DISPLAY;
    }
    if !needs_escaping {
        result |= ESCAPED;
    }
    (index, result)
}
