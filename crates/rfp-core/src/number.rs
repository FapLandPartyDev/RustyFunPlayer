//! Invariant .NET floating-point grammar, including NumberStyles.Any for CSV.
//! Grammar derived from dotnet/runtime v9.0.0 Number.Parsing.Common.cs (MIT).

pub mod culture;

use std::{borrow::Cow, fmt};

use serde::{Deserialize, Deserializer, de};

pub(crate) const NAN: f64 = f64::from_bits(0xfff8_0000_0000_0000);

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Number(pub f64);

impl<'de> Deserialize<'de> for Number {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Visitor;
        impl de::Visitor<'_> for Visitor {
            type Value = Number;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a number or invariant floating-point string")
            }
            fn visit_f64<E: de::Error>(self, value: f64) -> Result<Number, E> {
                Ok(Number(value))
            }
            fn visit_i64<E: de::Error>(self, value: i64) -> Result<Number, E> {
                Ok(Number(value as f64))
            }
            fn visit_u64<E: de::Error>(self, value: u64) -> Result<Number, E> {
                Ok(Number(value as f64))
            }
            fn visit_str<E: de::Error>(self, value: &str) -> Result<Number, E> {
                parse(value, Style::JsonString)
                    .map(Number)
                    .ok_or_else(|| E::custom("invalid invariant number"))
            }
        }
        deserializer.deserialize_any(Visitor)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Style {
    JsonString,
    JsonLiteral,
    Csv,
}

/// Parse the invariant .NET Float | AllowThousands grammar used by JSON.NET strings.
pub fn parse_float(text: &str) -> Option<f64> {
    parse(text, Style::JsonString)
}

/// Original invariant general-number text, including its two recorded formatting quirks.
pub fn display_float(value: f64) -> impl fmt::Display {
    crate::formatting::General(value)
}

/// Invariant .NET fixed-point text. Special values use the original symbols.
pub fn display_fixed(value: f64, precision: usize) -> impl fmt::Display {
    Fixed { value, precision }
}

#[derive(Debug)]
struct Fixed {
    value: f64,
    precision: usize,
}

impl fmt::Display for Fixed {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.value.is_nan() {
            output.write_str("NaN")
        } else if self.value.is_infinite() {
            output.write_str(if self.value.is_sign_negative() {
                "-Infinity"
            } else {
                "Infinity"
            })
        } else {
            write!(output, "{:.*}", self.precision, self.value)
        }
    }
}

pub(crate) fn parse(text: &str, style: Style) -> Option<f64> {
    // The CSV reader replaces commas before passing the string to NumberStyles.Any.
    let normalized = if style == Style::Csv && text.contains(',') {
        Cow::Owned(text.replace(',', "."))
    } else {
        Cow::Borrowed(text)
    };
    parse_finite(&normalized, style).or_else(|| special(&normalized))
}

fn white(c: char) -> bool {
    c == ' ' || ('\t'..='\r').contains(&c)
}

fn parse_finite(mut text: &str, style: Style) -> Option<f64> {
    let csv = style == Style::Csv;
    let mut signed = false;
    let mut negative = false;
    let mut parentheses = false;
    let mut currency = false;
    loop {
        match text.chars().next()? {
            c if white(c) && (!signed || currency) => text = &text[c.len_utf8()..],
            c @ ('+' | '-') if !signed => {
                signed = true;
                negative = c == '-';
                text = &text[1..];
            }
            '(' if csv && !signed => {
                signed = true;
                negative = true;
                parentheses = true;
                text = &text[1..];
            }
            '¤' if csv && !currency => {
                currency = true;
                text = &text['¤'.len_utf8()..];
            }
            _ => break,
        }
    }
    let bytes = text.as_bytes();
    let mut index = 0;
    let mut digits = false;
    let mut decimal = false;
    let mut grouped = false;
    while let Some(byte) = bytes.get(index) {
        match byte {
            b'0'..=b'9' => digits = true,
            b'.' if !decimal => decimal = true,
            b',' if style != Style::JsonLiteral && digits && !decimal => grouped = true,
            _ => break,
        }
        index += 1;
    }
    if !digits {
        return None;
    }
    if matches!(bytes.get(index), Some(b'e' | b'E')) {
        index += 1;
        if matches!(bytes.get(index), Some(b'+' | b'-')) {
            index += 1;
        }
        let start = index;
        while bytes.get(index).is_some_and(u8::is_ascii_digit) {
            index += 1;
        }
        if index == start {
            return None;
        }
    }
    let number = &text[..index];
    let mut trailing = &text[index..];
    while let Some(c) = trailing.chars().next() {
        match c {
            c if white(c) => {}
            '+' | '-' if csv && !signed => {
                signed = true;
                negative = c == '-';
            }
            ')' if parentheses => parentheses = false,
            '¤' if csv && !currency => currency = true,
            '\0' if trailing.bytes().all(|b| b == 0) => break,
            _ => return None,
        }
        trailing = &trailing[c.len_utf8()..];
    }
    if parentheses {
        return None;
    }
    let number = if grouped {
        Cow::Owned(number.replace(',', ""))
    } else {
        Cow::Borrowed(number)
    };
    let value: f64 = number.parse().ok()?;
    Some(if negative { -value } else { value })
}

fn special(text: &str) -> Option<f64> {
    // .NET's fallback for special symbols uses Unicode trimming, unlike its numeric grammar.
    let text = text.trim();
    if text.eq_ignore_ascii_case("infinity") || text.eq_ignore_ascii_case("+infinity") {
        Some(f64::INFINITY)
    } else if text.eq_ignore_ascii_case("-infinity") {
        Some(f64::NEG_INFINITY)
    } else if ["nan", "+nan", "-nan"]
        .iter()
        .any(|symbol| text.eq_ignore_ascii_case(symbol))
    {
        Some(NAN)
    } else {
        None
    }
}
