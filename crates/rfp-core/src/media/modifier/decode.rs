//! HTML and form URL decoding for the original media path modifier.

use crate::text::ClrString;

use super::entities::ENTITIES;

fn hex(unit: u16) -> Option<u16> {
    char::from_u32(u32::from(unit))?
        .to_digit(16)
        .map(|digit| digit as u16)
}

fn hex_value(units: &[u16]) -> Option<u16> {
    units
        .iter()
        .try_fold(0, |value, &unit| Some(value * 16 + hex(unit)?))
}

fn flush_utf8(bytes: &mut Vec<u8>, output: &mut Vec<u16>) {
    output.extend(String::from_utf8_lossy(bytes).encode_utf16());
    bytes.clear();
}

pub(super) fn http_url(input: ClrString) -> ClrString {
    let units: Vec<_> = input.utf16_units().collect();
    let mut output = Vec::with_capacity(units.len());
    let mut bytes = Vec::new();
    let mut remaining = units.as_slice();
    while let Some((&unit, tail)) = remaining.split_first() {
        remaining = tail;
        match (unit, tail) {
            (37, [117, first, second, third, fourth, rest @ ..]) => {
                if let Some(decoded) = hex_value(&[*first, *second, *third, *fourth]) {
                    flush_utf8(&mut bytes, &mut output);
                    output.push(decoded);
                    remaining = rest;
                    continue;
                }
            }
            (37, [high, low, rest @ ..]) => {
                if let Some(decoded) = hex_value(&[*high, *low]) {
                    bytes.push(decoded as u8);
                    remaining = rest;
                    continue;
                }
            }
            _ => {}
        }
        match unit {
            43 => bytes.push(b' '),
            0..=127 => bytes.push(unit as u8),
            _ => {
                flush_utf8(&mut bytes, &mut output);
                output.push(unit);
            }
        }
    }
    flush_utf8(&mut bytes, &mut output);
    let validated: Vec<_> = char::decode_utf16(output)
        .flat_map(|decoded| {
            let mut units = [0; 2];
            let count = decoded
                .unwrap_or(char::REPLACEMENT_CHARACTER)
                .encode_utf16(&mut units)
                .len();
            units.into_iter().take(count)
        })
        .collect();
    if validated == units {
        input
    } else {
        ClrString::from_utf16(validated)
    }
}

fn numeric_entity(units: &[u16]) -> Option<char> {
    let (units, radix) = match units {
        [88 | 120, tail @ ..] => (tail, 16),
        tail => {
            let whitespace = |unit: &u16| matches!(unit, 9..=13 | 32);
            let start = tail.iter().position(|unit| !whitespace(unit))?;
            let end = tail.iter().rposition(|unit| !whitespace(unit))? + 1;
            let number = &tail[start..end];
            (number.strip_prefix(&[43]).unwrap_or(number), 10)
        }
    };
    let (first, rest) = units.split_first()?;
    let digit = |unit: u16| char::from_u32(u32::from(unit))?.to_digit(radix);
    let value = rest.iter().try_fold(digit(*first)?, |value, &unit| {
        value.checked_mul(radix)?.checked_add(digit(unit)?)
    })?;
    char::from_u32(value)
}

fn entity(units: &[u16]) -> Option<char> {
    if let Some(number) = units.strip_prefix(&[35]) {
        return numeric_entity(number);
    }
    let mut name = [0; 8];
    let name = name.get_mut(..units.len())?;
    for (byte, &unit) in name.iter_mut().zip(units) {
        *byte = u8::try_from(unit).ok()?;
    }
    let index = ENTITIES
        .binary_search_by(|(key, _)| key.cmp(&&*name))
        .ok()?;
    char::from_u32(u32::from(ENTITIES[index].1))
}

pub(super) fn html(input: ClrString) -> ClrString {
    if !input.utf16_units().any(|unit| unit == 38) {
        return input;
    }
    let units: Vec<_> = input.utf16_units().collect();
    let mut output = Vec::with_capacity(units.len());
    let mut remaining = units.as_slice();
    while let Some((&unit, tail)) = remaining.split_first() {
        remaining = tail;
        if unit == 38
            && let Some(end) = tail.iter().position(|&unit| matches!(unit, 38 | 59))
            && tail[end] == 59
            && let Some(decoded) = entity(&tail[..end])
        {
            output.extend_from_slice(decoded.encode_utf16(&mut [0; 2]));
            remaining = &tail[end + 1..];
        } else {
            output.push(unit);
        }
    }
    ClrString::from_utf16(output)
}
