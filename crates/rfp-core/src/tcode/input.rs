//! Incoming TCode gestures, including the original unanchored matching and delta mapping.

use std::collections::HashMap;

use crate::{
    math,
    text::{ClrString, is_regex_decimal},
};

/// Original NumberStyles.Integer conversion for this parser's bounded tokens:
/// at most five BMP digit units and an optional ASCII minus. Numeric signs can
/// themselves contain digits, so signs precede digit parsing. This is not the
/// general CLR whitespace/NUL/overflow-classification API.
/// Source: dotnet/runtime v9.0.0 Number.Parsing.cs and NumberFormatInfo.cs (MIT).
pub fn parse_integer(
    text: &str,
    positive_sign: &ClrString,
    negative_sign: &ClrString,
) -> Option<i32> {
    // The runtime's seven lenient minus signs accept ASCII hyphen before
    // testing even a conflicting positive sign.
    let hyphen = matches!(
        negative_sign.as_str(),
        Some(
            "\u{2012}"
                | "\u{207b}"
                | "\u{208b}"
                | "\u{2212}"
                | "\u{2796}"
                | "\u{fe63}"
                | "\u{ff0d}"
        )
    );
    let (digits, negative) = if hyphen && let Some(digits) = text.strip_prefix('-') {
        (digits, true)
    } else if let Some(digits) = strip_sign(text, positive_sign) {
        (digits, false)
    } else if let Some(digits) = strip_sign(text, negative_sign) {
        (digits, true)
    } else {
        (text, false)
    };
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let value = digits.parse::<i32>().ok()?;
    Some(if negative { -value } else { value })
}

fn strip_sign<'a>(text: &'a str, sign: &ClrString) -> Option<&'a str> {
    // A malformed UTF-16 sign cannot prefix a well-formed numeric token.
    let sign = sign.as_str().filter(|sign| !sign.is_empty())?;
    text.strip_prefix(sign)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Gesture<'a> {
    Button {
        name: &'a str,
        pressed: bool,
    },
    Axis {
        name: &'a str,
        value: f64,
        delta: f64,
        elapsed: f64,
    },
}

#[derive(Debug, thiserror::Error)]
pub enum InputError<E> {
    #[error("TCode value matched Unicode digits but is not an invariant integer")]
    InvalidInteger,
    #[error("input integer conversion failed: {0}")]
    Conversion(E),
    #[error("input observer failed: {0}")]
    Observer(E),
}

#[derive(Debug, Default)]
pub struct InputProcessor {
    buffer: String,
    unsigned: HashMap<String, i32>,
    signed: HashMap<String, i32>,
    number_format: InputNumberFormat,
}

/// `int.Parse` uses the original application's current culture. The regex can
/// match only a literal ASCII minus sign; some cultures reject that sign.
#[derive(Clone, Copy, Debug)]
pub struct InputNumberFormat {
    pub allow_ascii_minus: bool,
}

impl Default for InputNumberFormat {
    fn default() -> Self {
        // Explicit invariant default; the application owner supplies its active locale.
        Self {
            allow_ascii_minus: true,
        }
    }
}

impl InputProcessor {
    pub fn with_number_format(number_format: InputNumberFormat) -> Self {
        Self {
            number_format,
            ..Self::default()
        }
    }

    /// A failed command retains the complete input buffer, including previously
    /// published lines. This deliberately preserves upstream's iterator behavior.
    /// Axis state changes only after the synchronous observer returns successfully.
    pub fn parse<E>(
        &mut self,
        input: &str,
        publish: impl FnMut(Gesture<'_>) -> Result<(), E>,
    ) -> Result<(), InputError<E>> {
        let format = self.number_format;
        self.parse_using(
            input,
            |value| {
                if value.starts_with('-') && !format.allow_ascii_minus {
                    return Err(InputError::InvalidInteger);
                }
                value.parse::<i32>().map_err(|_| InputError::InvalidInteger)
            },
            publish,
        )
    }

    /// Original int.Parse observes ambient culture for each matched token,
    /// including button states. Earlier synchronous observers can change it
    /// within the same batch. The application supplies that live conversion;
    /// a connection-time or once-per-batch culture snapshot is insufficient.
    pub fn parse_with_integer<E>(
        &mut self,
        input: &str,
        mut integer: impl FnMut(&str) -> Result<i32, E>,
        publish: impl FnMut(Gesture<'_>) -> Result<(), E>,
    ) -> Result<(), InputError<E>> {
        self.parse_using(
            input,
            |value| integer(value).map_err(InputError::Conversion),
            publish,
        )
    }

    fn parse_using<E>(
        &mut self,
        input: &str,
        mut integer: impl FnMut(&str) -> Result<i32, InputError<E>>,
        mut publish: impl FnMut(Gesture<'_>) -> Result<(), E>,
    ) -> Result<(), InputError<E>> {
        self.buffer.push_str(input);
        let Some(end) = self.buffer.rfind('\n').map(|index| index + 1) else {
            return Ok(());
        };
        for command in self.buffer[..end].split_terminator('\n') {
            for (name, value) in Matches::new(command, Kind::Button) {
                publish(Gesture::Button {
                    name,
                    pressed: integer(value)? == 1,
                })
                .map_err(InputError::Observer)?;
            }
            for (kind, states, minimum, maximum) in [
                (
                    Kind::Unsigned,
                    &mut self.unsigned,
                    f64::from(u16::MIN),
                    f64::from(u16::MAX),
                ),
                (
                    Kind::Signed,
                    &mut self.signed,
                    f64::from(i16::MIN),
                    f64::from(i16::MAX),
                ),
            ] {
                for (name, value) in Matches::new(command, kind) {
                    let value = integer(value)?;
                    let previous = match states.get_mut(name) {
                        Some(previous) => previous,
                        None => states.entry(name.to_owned()).or_insert(0),
                    };
                    let delta = value - *previous;
                    if delta == 0 {
                        continue;
                    }
                    publish(Gesture::Axis {
                        name,
                        value: math::unlerp(minimum, maximum, f64::from(value)),
                        // Signed deltas retain the original midpoint bias.
                        delta: math::unlerp(minimum, maximum, f64::from(delta)),
                        elapsed: 0.0,
                    })
                    .map_err(InputError::Observer)?;
                    *previous = value;
                }
            }
        }
        self.buffer.drain(..end);
        Ok(())
    }
}

#[derive(Clone, Copy)]
enum Kind {
    Button,
    Unsigned,
    Signed,
}
impl Kind {
    fn marker(self) -> char {
        match self {
            Self::Button => '#',
            Self::Unsigned => '@',
            Self::Signed => '$',
        }
    }
    fn value_length(self, value: &str) -> usize {
        if let Self::Button = self {
            return usize::from(value.starts_with(['0', '1']));
        }
        let sign = usize::from(matches!(self, Self::Signed) && value.starts_with('-'));
        let digits = value[sign..]
            .chars()
            .take(5)
            .take_while(|character| is_regex_decimal(*character))
            .map(char::len_utf8)
            .sum::<usize>();
        if digits == 0 { 0 } else { sign + digits }
    }
}

/// Each original expression uses a non-greedy, unrestricted name. Once its first
/// marker is found, later markers can be part of that name. Scanning colons once
/// avoids a regex engine or repeated searches for every embedded marker.
struct Matches<'a> {
    remaining: &'a str,
    kind: Kind,
}
impl<'a> Matches<'a> {
    fn new(remaining: &'a str, kind: Kind) -> Self {
        Self { remaining, kind }
    }
}
impl<'a> Iterator for Matches<'a> {
    type Item = (&'a str, &'a str);
    fn next(&mut self) -> Option<Self::Item> {
        let start = self.remaining.find(self.kind.marker())? + 1;
        let candidate = &self.remaining[start..];
        for (colon, _) in candidate.match_indices(':') {
            if colon == 0 {
                continue;
            }
            let value_start = colon + 1;
            let value_length = self.kind.value_length(&candidate[value_start..]);
            if value_length == 0 {
                continue;
            }
            let end = value_start + value_length;
            self.remaining = &candidate[end..];
            return Some((&candidate[..colon], &candidate[value_start..end]));
        }
        self.remaining = "";
        None
    }
}
