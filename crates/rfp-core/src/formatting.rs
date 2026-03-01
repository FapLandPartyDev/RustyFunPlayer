//! Invariant .NET general-number text used by the original script writers.

use std::fmt::{self, Write};

#[derive(Debug)]
pub(crate) struct StackBuffer<const CAPACITY: usize> {
    bytes: [u8; CAPACITY],
    length: usize,
}

pub(crate) type NumberBuffer = StackBuffer<32>;

impl<const CAPACITY: usize> StackBuffer<CAPACITY> {
    pub fn new() -> Self {
        Self {
            bytes: [0; CAPACITY],
            length: 0,
        }
    }
    pub fn as_str(&self) -> Result<&str, fmt::Error> {
        std::str::from_utf8(&self.bytes[..self.length]).map_err(|_| fmt::Error)
    }
}

impl<const CAPACITY: usize> Write for StackBuffer<CAPACITY> {
    fn write_str(&mut self, value: &str) -> fmt::Result {
        let end = self.length + value.len();
        self.bytes
            .get_mut(self.length..end)
            .ok_or(fmt::Error)?
            .copy_from_slice(value.as_bytes());
        self.length = end;
        Ok(())
    }
}

#[derive(Debug)]
pub(crate) struct General(pub f64);
impl fmt::Display for General {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        let value = self.0;
        if value.is_nan() {
            return output.write_str("NaN");
        }
        if value.is_infinite() {
            return output.write_str(if value.is_sign_negative() {
                "-Infinity"
            } else {
                "Infinity"
            });
        }
        if value.is_sign_negative() {
            output.write_char('-')?;
        }
        if value == 0.0 {
            return output.write_char('0');
        }
        // .NET 9 tries Grisu3, then Dragon4. Its Dragon4 margin test uses
        // `1U << 52` (a 32-bit shift), producing shorter, non-roundtripping
        // text for these two magnitudes. Preserve that original writer bug.
        match value.to_bits() & 0x7fff_ffff_ffff_ffff {
            0x0410_0000_0000_0000 => return output.write_str("4.104536801298376E-289"),
            0x3e60_0000_0000_0000 => return output.write_str("2.980232238769531E-08"),
            _ => {}
        }
        // Ryū supplies nearest-even shortest digits; Rust's standard
        // formatter instead breaks shortest-decimal midpoint ties away.
        let mut buffer = ryu::Buffer::new();
        let text = buffer.format_finite(value.abs());
        let (mantissa, exponent) = text.split_once('e').unwrap_or((text, "0"));
        let integer_length = mantissa.find('.').unwrap_or(mantissa.len()) as i32;
        let mut digits = [b'0'; 24];
        let mut length = 0;
        for byte in mantissa.bytes().filter(|byte| *byte != b'.') {
            *digits.get_mut(length).ok_or(fmt::Error)? = byte;
            length += 1;
        }
        let first = digits[..length]
            .iter()
            .position(|digit| *digit != b'0')
            .ok_or(fmt::Error)?;
        let last = digits[..length]
            .iter()
            .rposition(|digit| *digit != b'0')
            .ok_or(fmt::Error)?;
        let exponent =
            exponent.parse::<i32>().map_err(|_| fmt::Error)? + integer_length - 1 - first as i32;
        let digits = &digits[first..=last];
        let length = digits.len();
        if !(-4..17).contains(&exponent) {
            output.write_char(char::from(digits[0]))?;
            if length > 1 {
                output.write_char('.')?;
                for digit in &digits[1..] {
                    output.write_char(char::from(*digit))?;
                }
            }
            return write!(output, "E{exponent:+03}");
        }
        if exponent < 0 {
            output.write_str("0.")?;
            for _ in 0..-exponent - 1 {
                output.write_char('0')?;
            }
            for digit in &digits[..length] {
                output.write_char(char::from(*digit))?;
            }
        } else {
            let point = exponent as usize + 1;
            for index in 0..length.max(point) {
                if index == point {
                    output.write_char('.')?;
                }
                output.write_char(char::from(*digits.get(index).unwrap_or(&b'0')))?;
            }
        }
        Ok(())
    }
}
