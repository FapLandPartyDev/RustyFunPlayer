//! Invariant TimeSpan text is measured in 100 ns ticks before conversion to seconds.
//! Fraction normalization follows dotnet/runtime v9.0.0 TimeSpanParse.cs (MIT).

use std::fmt;

use serde::{Deserialize, Deserializer, de};

pub(super) use crate::time::TimeSpan;

impl<'de> Deserialize<'de> for TimeSpan {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Visitor;
        impl de::Visitor<'_> for Visitor {
            type Value = TimeSpan;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("an invariant TimeSpan string")
            }
            fn visit_str<E: de::Error>(self, value: &str) -> Result<TimeSpan, E> {
                parse(value).ok_or_else(|| E::custom("invalid TimeSpan"))
            }
        }
        deserializer.deserialize_str(Visitor)
    }
}

fn digits(value: &str) -> Option<u64> {
    (!value.is_empty() && value.bytes().all(|c| c.is_ascii_digit()))
        .then(|| value.parse().ok())
        .flatten()
}

fn ticks(days: u64, hours: u64, minutes: u64, seconds: u64, fraction: u64) -> Option<u64> {
    if hours > 23 || minutes > 59 || seconds > 59 {
        return None;
    }
    days.checked_mul(24)?
        .checked_add(hours)?
        .checked_mul(60)?
        .checked_add(minutes)?
        .checked_mul(60)?
        .checked_add(seconds)?
        .checked_mul(10_000_000)?
        .checked_add(fraction)
}

pub(super) fn parse(value: &str) -> Option<TimeSpan> {
    let value = value.trim();
    let (negative, value) = value
        .strip_prefix('-')
        .map_or((false, value), |s| (true, s));
    let mut parts = value.split(':');
    let first = parts.next()?;
    let second = parts.next();
    let third = parts.next();
    let fourth = parts.next();
    if parts.next().is_some() {
        return None;
    }
    let total = match (second, third, fourth) {
        (None, None, None) => ticks(digits(first)?, 0, 0, 0, 0)?,
        (Some(minutes), None, None) => {
            if let Some((days, hours)) = first.split_once('.') {
                ticks(digits(days)?, digits(hours)?, digits(minutes)?, 0, 0)?
            } else {
                ticks(0, digits(first)?, digits(minutes)?, 0, 0)?
            }
        }
        (Some(minutes), Some(seconds), None) => {
            let fractional = seconds.contains('.');
            let (seconds, fraction) = parse_seconds(seconds)?;
            if let Some((days, hours)) = first.split_once('.') {
                ticks(
                    digits(days)?,
                    digits(hours)?,
                    digits(minutes)?,
                    seconds,
                    fraction,
                )?
            } else {
                let first = digits(first)?;
                let middle = digits(minutes)?;
                ticks(0, first, middle, seconds, fraction).or_else(|| {
                    // TimeSpan.Parse tries d:h:m if h:m:s overflows and there is no fraction.
                    (!fractional)
                        .then(|| ticks(first, middle, seconds, 0, 0))
                        .flatten()
                })?
            }
        }
        (Some(hours), Some(minutes), Some(seconds)) => {
            let (seconds, fraction) = parse_seconds(seconds)?;
            ticks(
                digits(first)?,
                digits(hours)?,
                digits(minutes)?,
                seconds,
                fraction,
            )?
        }
        _ => return None,
    };
    let signed = if negative {
        -(i128::from(total))
    } else {
        i128::from(total)
    };
    i64::try_from(signed).ok().map(TimeSpan)
}

fn parse_seconds(value: &str) -> Option<(u64, u64)> {
    match value.split_once('.') {
        Some((whole, fraction)) if !fraction.is_empty() => {
            let seconds = if whole.is_empty() { 0 } else { digits(whole)? };
            Some((seconds, normalize_fraction(fraction)?))
        }
        Some(_) => None,
        None => Some((digits(value)?, 0)),
    }
}

fn normalize_fraction(text: &str) -> Option<u64> {
    let value = digits(text)?;
    // TimeSpanTokenizer rejects tokens above 28 bits, independently of leading zeroes.
    if value > 268_435_455 {
        return None;
    }
    if value == 0 {
        return Some(0);
    }
    let zeroes = text.bytes().take_while(|c| *c == b'0').count();
    if zeroes == 0 && value > 9_999_999 {
        return None;
    }
    if text.len() <= 7 {
        return Some(value * 10_u64.pow((7 - text.len()) as u32));
    }
    if zeroes > 7 {
        return Some(0);
    }
    let exponent = text.len() - 7;
    if exponent > 7 {
        return None;
    }
    let divisor = 10_u64.pow(exponent as u32);
    Some((value + divisor / 2) / divisor)
}
