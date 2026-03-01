//! Unicode 15 NFC and URI bidi stripping for the pinned .NET 9 / ICU 72 data.

use unicode_normalization::{UnicodeNormalization, is_nfc};

use super::ClrString;

#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
#[error("text contains an invalid normalization code unit")]
pub struct NormalizationError;

impl NormalizationError {
    pub fn clr_exception_name(self) -> &'static str {
        "ArgumentException"
    }
    pub fn clr_parameter_name(self) -> &'static str {
        "strInput"
    }
}

/// String.Normalize(FormC) retains the original reference when unchanged.
/// The native ICU boundary rejects unpaired surrogates and BMP U+FFFE, while
/// other noncharacters, including supplementary FFFE/FFFF, remain valid.
pub fn form_c(input: &ClrString) -> Result<ClrString, NormalizationError> {
    let text = input.as_str().ok_or(NormalizationError)?;
    if text.contains('\u{fffe}') {
        return Err(NormalizationError);
    }
    if is_nfc(text) {
        Ok(input.clone())
    } else {
        Ok(text.nfc().collect::<String>().into())
    }
}

/// The backing-string overload keeps identity when nothing is removed.
pub fn strip_bidi(input: &ClrString) -> ClrString {
    if input.utf16_units().any(is_bidi) {
        strip_bidi_fresh(input.utf16_units())
    } else {
        input.clone()
    }
}

/// The span-only overload allocates even when no bidi characters occur.
pub fn strip_bidi_fresh(input: impl Iterator<Item = u16>) -> ClrString {
    ClrString::from_utf16(input.filter(|&unit| !is_bidi(unit)).collect::<Vec<_>>())
}

fn is_bidi(unit: u16) -> bool {
    matches!(unit, 0x200e..=0x200f | 0x202a..=0x202e)
}
