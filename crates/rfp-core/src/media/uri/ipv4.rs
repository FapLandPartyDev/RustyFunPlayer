//! IPv4 scans from dotnet/runtime v9.0.0 IPv4AddressHelper.Common.cs (MIT).
//!
//! URI parsing accepts historical integer, octal, hex and short dotted forms.
//! Preserve end-offset mutation even when the final range check fails.

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Scan {
    pub value: Option<u32>,
    pub end: usize,
}

pub fn noncanonical(input: &[u16], not_implicit_file: bool) -> Scan {
    let mut end = input.len();
    let invalid = |end| Scan { value: None, end };
    let mut parts = [0_u64; 4];
    let mut current = 0;
    let mut dots = 0;
    let mut value = 0_u64;
    let mut have_number = false;
    while current < input.len() {
        value = 0;
        let mut base = 10;
        if input[current] == b'0' as u16 {
            base = 8;
            current += 1;
            have_number = true;
            if input
                .get(current)
                .is_some_and(|&unit| matches!(unit, 88 | 120))
            {
                base = 16;
                current += 1;
                have_number = false;
            }
        }
        while let Some(&unit) = input.get(current) {
            let digit = match unit {
                48..=57 if base == 10 || base == 16 => u64::from(unit - 48),
                48..=55 if base == 8 => u64::from(unit - 48),
                97..=102 if base == 16 => u64::from(unit - 97 + 10),
                65..=70 if base == 16 => u64::from(unit - 65 + 10),
                _ => break,
            };
            value = value * base + digit;
            if value > u64::from(u32::MAX) {
                return invalid(end);
            }
            have_number = true;
            current += 1;
        }
        if input.get(current) == Some(&(b'.' as u16)) {
            if dots >= 3 || !have_number || value > 255 {
                return invalid(end);
            }
            parts[dots] = value;
            dots += 1;
            have_number = false;
            current += 1;
            continue;
        }
        break;
    }
    if !have_number {
        return invalid(end);
    }
    if let Some(&unit) = input.get(current) {
        if is_terminator(unit, false, not_implicit_file) {
            end = current;
        } else {
            return invalid(end);
        }
    }
    parts[dots] = value;
    let maximum = [u64::from(u32::MAX), 0xffffff, 0xffff, 0xff][dots];
    if value > maximum {
        return invalid(end);
    }
    let value = match dots {
        0 => parts[0],
        1 => (parts[0] << 24) | parts[1],
        2 => (parts[0] << 24) | (parts[1] << 16) | parts[2],
        _ => (parts[0] << 24) | (parts[1] << 16) | (parts[2] << 8) | parts[3],
    };
    Scan {
        value: Some(value as u32),
        end,
    }
}

/// Return the end of a canonical IPv4 prefix. The original zero-prefix check
/// occurs at dots, not after the final octet; keep that observable distinction.
pub fn canonical_end(input: &[u16], embedded_ipv6: bool, not_implicit_file: bool) -> Option<usize> {
    let mut dots = 0;
    let mut number = 0_u32;
    let mut have_number = false;
    let mut first_zero = false;
    let mut current = 0;
    while let Some(&unit) = input.get(current) {
        if is_terminator(unit, embedded_ipv6, not_implicit_file) {
            break;
        }
        match unit {
            48..=57 => {
                if !have_number && unit == b'0' as u16 {
                    if input.get(current + 1) == Some(&(b'0' as u16)) {
                        return None;
                    }
                    first_zero = true;
                }
                have_number = true;
                number = number * 10 + u32::from(unit - 48);
                if number > 255 {
                    return None;
                }
            }
            46 => {
                if !have_number || (number > 0 && first_zero) {
                    return None;
                }
                dots += 1;
                have_number = false;
                number = 0;
                first_zero = false;
            }
            _ => return None,
        }
        current += 1;
    }
    (dots == 3 && have_number).then_some(current)
}

fn is_terminator(unit: u16, embedded_ipv6: bool, not_implicit_file: bool) -> bool {
    if embedded_ipv6 {
        matches!(unit, 93 | 47 | 37)
    } else {
        matches!(unit, 47 | 92) || (not_implicit_file && matches!(unit, 58 | 63 | 35))
    }
}
