//! Metadata's CLR Value.ToString boundary. Symbols are supplied for each call
//! so the application can observe live ambient culture rather than reader.Culture.

use super::{
    configured::MetadataFormatter,
    json_reader::{
        Value,
        dates::{DateTime, MAX_TICKS},
    },
};
use crate::{number::culture::NumberSymbols, text::ClrString};

/// Scalar formatting is shared; DateTime uses the selected runtime calendar
/// and patterns and can fail. Null token values remain absent IDs.
pub fn format<E>(
    value: &Value<DateTime>,
    symbols: &NumberSymbols,
    positive_sign: &ClrString,
    date: impl FnOnce(&DateTime) -> Result<ClrString, E>,
) -> Result<Option<ClrString>, E> {
    let text = match value {
        Value::None => return Ok(None),
        Value::Text(text) => text.clone(),
        Value::Boolean(value) => ClrString::from(if *value { "True" } else { "False" }),
        Value::Date(value) => date(value)?,
        Value::Float(value) => {
            let mut output = Vec::new();
            symbols.append_general(&mut output, *value, positive_sign);
            ClrString::from_utf16(output)
        }
        Value::Integer(value) => signed_decimal(&value.to_string(), symbols),
        Value::BigInteger(value) => {
            let mut units = value.utf16_units();
            if units.next() == Some(45) {
                ClrString::from_utf16(
                    symbols
                        .negative_sign
                        .utf16_units()
                        .chain(units)
                        .collect::<Vec<_>>(),
                )
            } else {
                value.clone()
            }
        }
    };
    Ok(Some(text))
}

fn signed_decimal(text: &str, symbols: &NumberSymbols) -> ClrString {
    match text.strip_prefix('-') {
        Some(digits) => ClrString::from_utf16(
            symbols
                .negative_sign
                .utf16_units()
                .chain(digits.encode_utf16())
                .collect::<Vec<_>>(),
        ),
        None => ClrString::from(text),
    }
}

#[derive(Debug)]
pub struct InvariantMetadata {
    symbols: NumberSymbols,
    positive_sign: ClrString,
}

impl Default for InvariantMetadata {
    fn default() -> Self {
        Self {
            symbols: NumberSymbols::default(),
            positive_sign: ClrString::from("+"),
        }
    }
}

impl MetadataFormatter<DateTime> for InvariantMetadata {
    type Error = DateFormatError;
    fn format(&mut self, value: &Value<DateTime>) -> Result<Option<ClrString>, Self::Error> {
        format(value, &self.symbols, &self.positive_sign, invariant_date)
    }
}

#[derive(Debug, thiserror::Error)]
#[error("DateTime ticks are out of range")]
pub struct DateFormatError;

/// InvariantCulture's default Gregorian G pattern. Other calendars and culture
/// patterns require their actual runtime formatter; this is not a host fallback.
pub fn invariant_date(date: &DateTime) -> Result<ClrString, DateFormatError> {
    if !(0..=MAX_TICKS).contains(&date.ticks) {
        return Err(DateFormatError);
    }
    const DAY: i64 = 864_000_000_000;
    let mut days = date.ticks / DAY;
    let centuries400 = days / 146097;
    days %= 146097;
    let centuries100 = (days / 36524).min(3);
    days -= centuries100 * 36524;
    let years4 = days / 1461;
    days %= 1461;
    let years1 = (days / 365).min(3);
    days -= years1 * 365;
    let year = centuries400 * 400 + centuries100 * 100 + years4 * 4 + years1 + 1;
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let months = if leap {
        [0, 31, 60, 91, 121, 152, 182, 213, 244, 274, 305, 335, 366]
    } else {
        [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334, 365]
    };
    let month = months.partition_point(|end| *end <= days);
    let day = days - months[month - 1] + 1;
    let seconds = (date.ticks % DAY) / 10_000_000;
    Ok(ClrString::from(format!(
        "{month:02}/{day:02}/{year:04} {:02}:{:02}:{:02}",
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60
    )))
}
