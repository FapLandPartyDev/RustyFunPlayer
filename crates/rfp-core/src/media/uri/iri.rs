//! IRI ranges and text transformation from dotnet/runtime v9.0.0 (MIT).

use crate::text::ClrString;

use super::percent;

pub fn unicode_allowed(value: u32, is_query: bool) -> bool {
    if value <= 0xffff {
        matches!(value, 0xa0..=0xd7ff | 0xf900..=0xfdcf | 0xfdf0..=0xffef)
            || (is_query && (0xe000..=0xf8ff).contains(&value))
    } else {
        value & 0xffff < 0xfffe
            && !(0xe0000..=0xe0fff).contains(&value)
            && (is_query || value < 0xf0000)
    }
}

/// Original HasUnicode gate includes escaped unreserved ASCII and complete
/// malformed '%' triples, and skips the two units of other valid escapes.
pub fn needs_transform(mut input: impl Iterator<Item = u16>) -> bool {
    while let Some(unit) = input.next() {
        if unit > 127 {
            return true;
        }
        if unit == 37 {
            let Some(first) = input.next() else {
                return false;
            };
            let Some(second) = input.next() else {
                return first > 127;
            };
            let Some(value) = percent::decode(first, second) else {
                return true;
            };
            if value > 127 || value.is_ascii_alphanumeric() || matches!(value, 45 | 46 | 95 | 126) {
                return true;
            }
        }
    }
    false
}

/// EscapeUnescapeIri returns fresh text. Invalid complete percent triples are
/// consumed verbatim, so a nested '%' is not retried as it is in full unescape.
pub fn transform(input: impl Iterator<Item = u16>, is_query: bool) -> ClrString {
    let mut output = Vec::with_capacity(input.size_hint().0);
    let mut input = percent::Lookahead::new(input);
    let mut pair = [0; 2];
    while let Some(unit) = input.next() {
        if unit == 37
            && let (Some(first), Some(second)) = (input.peek(0), input.peek(1))
        {
            if let Some(value) = percent::decode(first, second) {
                if value <= 127 && !unsafe_to_unescape(value) {
                    output.push(u16::from(value));
                    input.discard(2);
                    continue;
                }
                if let Some((scalar, consumed)) = percent::utf8(value, &mut input)
                    && unicode_allowed(u32::from(scalar), is_query)
                {
                    output.extend_from_slice(scalar.encode_utf16(&mut pair));
                    input.discard(consumed);
                    continue;
                }
            }
            output.extend_from_slice(&[37, first, second]);
            input.discard(2);
            continue;
        }
        if unit <= 127 {
            output.push(unit);
            continue;
        }
        let mut scalar = char::from_u32(u32::from(unit));
        if (0xd800..=0xdbff).contains(&unit)
            && let Some(low @ 0xdc00..=0xdfff) = input.peek(0)
        {
            scalar = char::from_u32(
                0x10000 + (u32::from(unit) - 0xd800) * 0x400 + u32::from(low) - 0xdc00,
            );
            input.discard(1);
        }
        if let Some(value) = scalar
            && unicode_allowed(u32::from(value), is_query)
        {
            output.extend_from_slice(value.encode_utf16(&mut pair));
        } else {
            let mut bytes = [0; 4];
            for &byte in scalar
                .unwrap_or(char::REPLACEMENT_CHARACTER)
                .encode_utf8(&mut bytes)
                .as_bytes()
            {
                percent::encode(byte, &mut output);
            }
        }
    }
    ClrString::from_utf16(output)
}

fn unsafe_to_unescape(value: u8) -> bool {
    value <= 31 || (127..=159).contains(&value) || b";/?:@&=+$,#[]!'()*%\\".contains(&value)
}
