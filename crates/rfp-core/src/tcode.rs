//! TCode wire formatting, including the original .NET custom-number rounding.
//!
//! Writers append to caller-owned buffers; encoding a motion frame needs no temporary heap allocation.

pub mod command;
pub mod input;

use std::fmt::{self, Write};

use crate::{axis::AxisId, formatting::NumberBuffer, number::culture::NumberSymbols};

#[derive(Clone, Copy, Debug)]
pub struct TCode {
    precision: u8,
    maximum: i32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
#[error("output precision must be between 1 and 10 digits")]
pub struct InvalidPrecision;

impl TCode {
    pub fn new(precision: u8) -> Result<Self, InvalidPrecision> {
        if !(1..=10).contains(&precision) {
            return Err(InvalidPrecision);
        }
        // .NET 9's conversion saturates at i32::MAX for precision 10.
        let maximum = (10_f64.powi(i32::from(precision)) - 1.0) as i32;
        Ok(Self { precision, maximum })
    }

    pub fn is_value_dirty(self, value: f64, last: f64) -> bool {
        // Preserve the upstream unchecked addition, including its precision-10 overflow.
        (last - value).abs() * f64::from(self.maximum.wrapping_add(1)) >= 1.0
            || (value.is_finite() ^ last.is_finite())
    }

    pub fn is_value_dirty_with_epsilon(value: f64, last: f64, epsilon: f64) -> bool {
        (last - value).abs() >= epsilon || (value.is_finite() ^ last.is_finite())
    }

    pub fn write_axis(
        self,
        output: &mut impl Write,
        axis: AxisId,
        value: f64,
        interval: Option<f64>,
    ) -> fmt::Result {
        self.write_axis_using(output, axis, value, interval, Symbols::Invariant)
    }

    fn write_axis_using(
        self,
        output: &mut impl Write,
        axis: AxisId,
        value: f64,
        interval: Option<f64>,
        symbols: Symbols<'_>,
    ) -> fmt::Result {
        write!(output, "{axis}")?;
        write_integer(
            output,
            value * f64::from(self.maximum),
            self.precision,
            symbols,
        )?;
        if let Some(interval) = interval {
            let interval = Self::interval_code(interval);
            output.write_char('I')?;
            if interval < 0 {
                symbols.write(output, Symbol::Negative)?;
            }
            write!(output, "{}", interval.unsigned_abs())?;
        }
        Ok(())
    }

    pub(crate) fn interval_code(milliseconds: f64) -> i32 {
        (milliseconds + 0.75).floor() as i32
    }

    pub(crate) fn position_scale(self) -> f64 {
        f64::from(self.maximum)
    }

    pub(crate) fn tempest_compatible(self) -> Self {
        // Tempest looks for I or S immediately after at most four digits.
        if self.precision > 4 {
            Self {
                precision: 4,
                maximum: 9_999,
            }
        } else {
            self
        }
    }

    pub(crate) fn write_ascii_gradient(
        self,
        output: &mut impl Write,
        axis: AxisId,
        value: f64,
        interval: u32,
        gradient: i32,
        symbols: &NumberSymbols,
    ) -> fmt::Result {
        self.write_axis_using(
            output,
            axis,
            value,
            Some(f64::from(interval)),
            Symbols::Ascii(symbols),
        )?;
        writeln!(output, "G{gradient}")
    }

    /// `<` starts the move at zero speed and `>` ends it at zero speed.
    pub(crate) fn write_ascii_eased(
        self,
        output: &mut impl Write,
        axis: AxisId,
        value: f64,
        interval: u32,
        [ease_in, ease_out]: [bool; 2],
        symbols: &NumberSymbols,
    ) -> fmt::Result {
        self.write_axis_using(
            output,
            axis,
            value,
            Some(f64::from(interval)),
            Symbols::Ascii(symbols),
        )?;
        if ease_in {
            output.write_char('<')?;
        }
        if ease_out {
            output.write_char('>')?;
        }
        output.write_char('\n')
    }

    pub(crate) fn position_code(self, value: f64) -> Result<f64, fmt::Error> {
        let mut decimal = Decimal::from_magnitude(value * self.position_scale())?;
        decimal.round_integer();
        let mut code = 0.0;
        for index in 0..decimal.scale.max(1) as usize {
            let digit = decimal.digits.get(index).copied().unwrap_or(b'0') - b'0';
            code = 10.0 * code + f64::from(digit);
        }
        Ok(code)
    }

    /// Preserve input order. An empty set produces no bytes, matching upstream's TrimStart.
    pub fn write_frame(
        self,
        output: &mut impl Write,
        values: impl IntoIterator<Item = (AxisId, f64)>,
        interval: Option<f64>,
    ) -> fmt::Result {
        self.write_frame_using(output, values, interval, Symbols::Invariant)
    }

    /// SerialPort.Write(string) formats with the current thread's symbols,
    /// then applies default ASCII replacement. Symbols are supplied per call;
    /// this encoder does not freeze ambient culture at connection time.
    pub fn write_ascii_frame(
        self,
        output: &mut impl Write,
        values: impl IntoIterator<Item = (AxisId, f64)>,
        interval: Option<f64>,
        symbols: &NumberSymbols,
    ) -> fmt::Result {
        self.write_frame_using(output, values, interval, Symbols::Ascii(symbols))
    }

    fn write_frame_using(
        self,
        output: &mut impl Write,
        values: impl IntoIterator<Item = (AxisId, f64)>,
        interval: Option<f64>,
        symbols: Symbols<'_>,
    ) -> fmt::Result {
        let mut any = false;
        for (axis, value) in values {
            if any {
                output.write_char(' ')?;
            }
            self.write_axis_using(output, axis, value, interval, symbols)?;
            any = true;
        }
        if any {
            output.write_char('\n')?;
        }
        Ok(())
    }
}

#[derive(Clone, Copy)]
enum Symbols<'a> {
    Invariant,
    Ascii(&'a NumberSymbols),
}

enum Symbol {
    Negative,
    Nan,
    PositiveInfinity,
    NegativeInfinity,
}

impl Symbols<'_> {
    fn write(self, output: &mut impl Write, symbol: Symbol) -> fmt::Result {
        match self {
            Self::Invariant => output.write_str(match symbol {
                Symbol::Negative => "-",
                Symbol::Nan => "NaN",
                Symbol::PositiveInfinity => "Infinity",
                Symbol::NegativeInfinity => "-Infinity",
            }),
            Self::Ascii(symbols) => {
                let symbol = match symbol {
                    Symbol::Negative => &symbols.negative_sign,
                    Symbol::Nan => &symbols.nan,
                    Symbol::PositiveInfinity => &symbols.positive_infinity,
                    Symbol::NegativeInfinity => &symbols.negative_infinity,
                };
                // Default ASCIIEncoding replaces each non-ASCII UTF-16 code
                // unit, including both halves of a valid supplementary pair.
                // Decoding to Unicode scalars first changes the actual wire.
                for unit in symbol.utf16_units() {
                    output.write_char(if unit < 128 {
                        char::from(unit as u8)
                    } else {
                        '?'
                    })?;
                }
                Ok(())
            }
        }
    }
}

/// .NET custom numeric formats first generate 15 significant decimal digits, then round
/// discarded integer-place digits away from zero. Direct f64::round changes near-half values.
fn write_integer(
    output: &mut impl Write,
    value: f64,
    width: u8,
    symbols: Symbols<'_>,
) -> fmt::Result {
    if !value.is_finite() {
        return symbols.write(
            output,
            if value.is_nan() {
                Symbol::Nan
            } else if value.is_sign_negative() {
                Symbol::NegativeInfinity
            } else {
                Symbol::PositiveInfinity
            },
        );
    }
    if value.is_sign_negative() {
        symbols.write(output, Symbol::Negative)?;
    }
    if let Some(integer) = rounded_integer(value.abs()) {
        let mut digits = [0; 20];
        let mut start = digits.len();
        let mut rest = integer;
        loop {
            start -= 1;
            digits[start] = b'0' + (rest % 10) as u8;
            rest /= 10;
            if rest == 0 {
                break;
            }
        }
        for _ in digits.len() - start..usize::from(width) {
            output.write_char('0')?;
        }
        return output.write_str(std::str::from_utf8(&digits[start..]).map_err(|_| fmt::Error)?);
    }
    let mut decimal = Decimal::from_magnitude(value.abs())?;
    decimal.round_integer();
    let length = decimal.scale.max(1) as usize;
    for _ in length..usize::from(width) {
        output.write_char('0')?;
    }
    for index in 0..length {
        output.write_char(char::from(
            decimal.digits.get(index).copied().unwrap_or(b'0'),
        ))?;
    }
    Ok(())
}

/// The integer `write_integer` prints, without generating digits, for
/// magnitudes whose fraction is clear of the rounding half. Rounding to 15
/// significant digits moves the fraction by at most half a unit in the last
/// kept place, and 0.5 itself lies on that grid, so a fraction of at least 0.5
/// always rounds up and one more than a unit below it always rounds down.
fn rounded_integer(magnitude: f64) -> Option<u64> {
    // Fractional units kept by 15 significant digits, by integer digit count.
    const UNITS: [f64; 15] = [
        1e-15, 1e-14, 1e-13, 1e-12, 1e-11, 1e-10, 1e-9, 1e-8, 1e-7, 1e-6, 1e-5, 1e-4, 1e-3, 1e-2,
        1e-1,
    ];
    if magnitude.is_nan() || magnitude >= 1e14 {
        return None;
    }
    let integer = magnitude.trunc();
    // Exact below 2^52, where the integer part keeps every fraction bit.
    let fraction = magnitude - integer;
    let integer = integer as u64;
    if fraction >= 0.5 {
        return Some(integer + 1);
    }
    let places = integer.checked_ilog10().map_or(0, |log| log as usize + 1);
    (fraction < 0.5 - UNITS[places]).then_some(integer)
}

#[derive(Debug)]
struct Decimal {
    digits: [u8; 15],
    scale: i32,
}

impl Decimal {
    fn from_magnitude(value: f64) -> Result<Self, fmt::Error> {
        let mut buffer = NumberBuffer::new();
        write!(buffer, "{value:.14e}")?;
        let text = buffer.as_str()?;
        let (mantissa, exponent) = text.split_once('e').ok_or(fmt::Error)?;
        let scale = exponent.parse::<i32>().map_err(|_| fmt::Error)? + 1;
        let mut digits = [b'0'; 15];
        for (target, byte) in digits
            .iter_mut()
            .zip(mantissa.bytes().filter(|byte| *byte != b'.'))
        {
            *target = byte;
        }
        Ok(Self { digits, scale })
    }

    fn round_integer(&mut self) {
        if self.scale < 0 {
            self.digits.fill(b'0');
            self.scale = 1;
        } else if self.scale == 0 {
            self.digits[0] = if self.digits[0] >= b'5' { b'1' } else { b'0' };
            self.scale = 1;
        } else if (self.scale as usize) < self.digits.len()
            && self.digits[self.scale as usize] >= b'5'
        {
            for index in (0..self.scale as usize).rev() {
                if self.digits[index] < b'9' {
                    self.digits[index] += 1;
                    return;
                }
                self.digits[index] = b'0';
            }
            self.digits.fill(b'0');
            self.digits[0] = b'1';
            self.scale += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn generated(magnitude: f64) -> Option<String> {
        let mut decimal = Decimal::from_magnitude(magnitude).ok()?;
        decimal.round_integer();
        let length = decimal.scale.max(1) as usize;
        Some(
            decimal.digits[..length.min(15)]
                .iter()
                .map(|&digit| char::from(digit))
                .collect(),
        )
    }

    #[test]
    fn rounded_integer_matches_generated_digits_near_every_half() {
        let mut checked = 0;
        let mut check = |magnitude: f64| {
            if let Some(integer) = rounded_integer(magnitude) {
                assert_eq!(
                    Some(integer.to_string()),
                    generated(magnitude),
                    "{magnitude:e} ({:#x})",
                    magnitude.to_bits()
                );
                checked += 1;
            }
        };
        for places in 0..15 {
            let integer = if places == 0 {
                0.0
            } else {
                10_f64.powi(places - 1) * 7.0
            };
            for offset in [0.0, 0.4, 0.45, 0.5] {
                let half = integer + offset;
                let mut below = half;
                let mut above = half;
                for _ in 0..4_096 {
                    check(below);
                    check(above);
                    below = below.next_down();
                    above = above.next_up();
                }
                for step in 1..2_000 {
                    let distance = 10_f64.powi(places - 16) * f64::from(step);
                    check(half - distance);
                    check(half + distance);
                }
            }
        }
        let mut state = 0x9e37_79b9_7f4a_7c15_u64;
        for _ in 0..200_000 {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            let unit = (state >> 11) as f64 / (1_u64 << 53) as f64;
            check(unit * 9_999.0);
            check(unit * 10_f64.powi((state % 15) as i32));
        }
        assert!(checked > 200_000);
        for magnitude in [1e14, f64::MAX] {
            assert_eq!(rounded_integer(magnitude), None);
        }
    }
}
