//! .NET 9/ICU 72 ordinal ignore-case comparison with Unicode 15 simple casing.
//! Ordinal casing preserves non-ASCII characters whose uppercase would be ASCII.

use super::ClrString;

#[path = "ordinal_data.rs"]
mod data;

struct CaseRange {
    start: u32,
    end: u32,
    stride: u32,
    delta: i32,
}

impl CaseRange {
    /// Positional so the generated table stays one range per line.
    const fn new(start: u32, end: u32, stride: u32, delta: i32) -> Self {
        Self {
            start,
            end,
            stride,
            delta,
        }
    }
}

fn fold(scalar: u32) -> u32 {
    if scalar < 128 {
        return if (97..=122).contains(&scalar) {
            scalar - 32
        } else {
            scalar
        };
    }
    let index = data::UPPERCASE.partition_point(|range| range.end < scalar);
    match data::UPPERCASE.get(index) {
        Some(range)
            if scalar >= range.start && (scalar - range.start).is_multiple_of(range.stride) =>
        {
            (scalar as i32 + range.delta) as u32
        }
        _ => scalar,
    }
}

/// Preserve unpaired surrogate units and use simple casing for valid pairs.
/// Every mapped scalar retains its UTF-16 width; no locale or normalization runs.
pub fn uppercase(input: impl Iterator<Item = u16>) -> impl Iterator<Item = u16> {
    char::decode_utf16(input).flat_map(|unit| {
        let scalar =
            fold(unit.map_or_else(|error| u32::from(error.unpaired_surrogate()), u32::from));
        let (units, count) = if scalar <= 0xffff {
            ([scalar as u16, 0], 1)
        } else {
            let value = scalar - 0x10000;
            (
                [
                    (0xd800 + (value >> 10)) as u16,
                    (0xdc00 + (value & 0x3ff)) as u16,
                ],
                2,
            )
        };
        units.into_iter().take(count)
    })
}

pub fn equals_utf16(left: impl Iterator<Item = u16>, right: impl Iterator<Item = u16>) -> bool {
    uppercase(left).eq(uppercase(right))
}

pub fn equals(left: &ClrString, right: &ClrString) -> bool {
    left.ptr_eq(right)
        || (left.utf16_len() == right.utf16_len()
            && equals_utf16(left.utf16_units(), right.utf16_units()))
}

pub fn ends_with(input: &ClrString, suffix: &ClrString) -> bool {
    let Some(start) = input.utf16_len().checked_sub(suffix.utf16_len()) else {
        return false;
    };
    equals_utf16(input.utf16_units().skip(start), suffix.utf16_units())
}
