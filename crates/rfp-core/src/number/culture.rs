//! Culture-dependent symbols used by .NET standard fixed-point formatting.

use crate::text::ClrString;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NumberSymbols {
    pub negative_sign: ClrString,
    pub decimal_separator: ClrString,
    pub nan: ClrString,
    pub positive_infinity: ClrString,
    pub negative_infinity: ClrString,
}

impl Default for NumberSymbols {
    fn default() -> Self {
        Self {
            negative_sign: "-".into(),
            decimal_separator: ".".into(),
            nan: "NaN".into(),
            positive_infinity: "Infinity".into(),
            negative_infinity: "-Infinity".into(),
        }
    }
}

impl NumberSymbols {
    /// General metadata formatting observes both exponent signs and the decimal
    /// separator. It is separate from invariant numeric token acquisition.
    pub fn append_general(&self, output: &mut Vec<u16>, value: f64, positive_sign: &ClrString) {
        let special = if value.is_nan() {
            Some(&self.nan)
        } else if value == f64::INFINITY {
            Some(&self.positive_infinity)
        } else if value == f64::NEG_INFINITY {
            Some(&self.negative_infinity)
        } else {
            None
        };
        if let Some(special) = special {
            output.extend(special.utf16_units());
            return;
        }
        for byte in super::display_float(value).to_string().bytes() {
            match byte {
                b'-' => output.extend(self.negative_sign.utf16_units()),
                b'+' => output.extend(positive_sign.utf16_units()),
                b'.' => output.extend(self.decimal_separator.utf16_units()),
                byte => output.push(u16::from(byte)),
            }
        }
    }

    /// Append F-precision text without Unicode replacement. Standard F uses
    /// Latin digits and the negative sign, not the NumberNegativePattern.
    pub fn append_fixed(&self, output: &mut Vec<u16>, value: f64, precision: usize) {
        let symbol = if value.is_nan() {
            Some(&self.nan)
        } else if value == f64::INFINITY {
            Some(&self.positive_infinity)
        } else if value == f64::NEG_INFINITY {
            Some(&self.negative_infinity)
        } else {
            None
        };
        if let Some(symbol) = symbol {
            output.extend(symbol.utf16_units());
            return;
        }
        if value.is_sign_negative() {
            output.extend(self.negative_sign.utf16_units());
        }
        let digits = super::display_fixed(value.abs(), precision).to_string();
        for byte in digits.bytes() {
            if byte == b'.' {
                output.extend(self.decimal_separator.utf16_units());
            } else {
                output.push(u16::from(byte));
            }
        }
    }
}
