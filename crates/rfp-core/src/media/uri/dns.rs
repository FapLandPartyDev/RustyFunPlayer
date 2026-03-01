//! DNS label validation from dotnet/runtime v9.0.0 DomainNameHelper (MIT).
//!
//! This is the URI helper's UTF-16 label heuristic, not IDNA conversion. In IRI
//! mode it accepts raw non-ASCII units and accounts for their encoded lengths.

use std::{ops::Range, sync::OnceLock};

use crate::text::{ClrString, casing::lowercase_fresh};

/// The managed helper returns the same interned literal for both loopback names.
pub fn localhost() -> ClrString {
    static LOCALHOST: OnceLock<ClrString> = OnceLock::new();
    LOCALHOST.get_or_init(|| "localhost".into()).clone()
}

/// Canonicalize a validated host slice with the original ASCII casing trigger.
/// Unicode-only uppercase remains unchanged; lowercasing does not normalize it.
/// Non-aliases leave the supplied loopback flag untouched.
pub fn canonical_name(
    input: &ClrString,
    mut range: Range<usize>,
    loopback: &mut bool,
) -> Option<ClrString> {
    if range.start > range.end || range.end > input.utf16_len() {
        return None;
    }
    let interesting = input
        .utf16_units()
        .skip(range.start)
        .take(range.len())
        .enumerate()
        .filter(|&(_, unit)| upper(unit) || unit == 58)
        .last();
    let lowercase = match interesting {
        Some((offset, 58)) => {
            range.end = range.start + offset;
            input
                .utf16_units()
                .skip(range.start)
                .take(range.len())
                .any(upper)
        }
        Some(_) => true,
        None => false,
    };
    let units = input.utf16_units().skip(range.start).take(range.len());
    let alias = ["localhost", "loopback"].iter().any(|alias| {
        range.len() == alias.len()
            && units.clone().zip(alias.bytes()).all(|(unit, expected)| {
                unit == u16::from(expected)
                    || (lowercase && unit == u16::from(expected.to_ascii_uppercase()))
            })
    });
    if alias {
        *loopback = true;
        Some(localhost())
    } else if lowercase {
        Some(lowercase_fresh(units))
    } else {
        input.substring_utf16(range)
    }
}

fn upper(unit: u16) -> bool {
    matches!(unit, 65..=90)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Validation {
    pub valid: bool,
    /// The original out-length is zero for an invalid character, but retains
    /// the scanned host length when a later label check fails.
    pub length: usize,
}

pub fn validate(input: &[u16], iri: bool, not_implicit_file: bool) -> Validation {
    let mut host = input;
    if let Some(index) = input.iter().position(|&unit| !valid_unit(unit, iri)) {
        let unit = input[index];
        if matches!(unit, 47 | 92) || (not_implicit_file && matches!(unit, 58 | 63 | 35)) {
            host = &input[..index];
        } else {
            return Validation {
                valid: false,
                length: 0,
            };
        }
    }
    let length = host.len();
    let invalid = Validation {
        valid: false,
        length,
    };
    if host.is_empty() {
        return invalid;
    }
    loop {
        let first = host[0];
        if (!iri || first < 0xa0) && !ascii_alphanumeric(first) {
            return invalid;
        }
        let dot = host
            .iter()
            .position(|&unit| unit == 46 || (iri && matches!(unit, 0x3002 | 0xff0e | 0xff61)));
        let label = &host[..dot.unwrap_or(host.len())];
        let mut label_length = label.len();
        if iri && label.iter().any(|&unit| unit > 0x7f) {
            label_length += 4 + label.iter().filter(|&&unit| unit > 0xff).count();
        }
        if !(1..=63).contains(&label_length) {
            return invalid;
        }
        let Some(dot) = dot else {
            return Validation {
                valid: true,
                length,
            };
        };
        host = &host[dot + 1..];
        if host.is_empty() {
            return Validation {
                valid: true,
                length,
            };
        }
    }
}

fn valid_unit(unit: u16, iri: bool) -> bool {
    ascii_alphanumeric(unit) || matches!(unit, 45 | 46 | 95) || (iri && unit >= 0xa0)
}

fn ascii_alphanumeric(unit: u16) -> bool {
    matches!(unit, 48..=57 | 65..=90 | 97..=122)
}
