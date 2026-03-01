//! Invariant simple lowercase for the pinned .NET 9 / ICU 72 compatibility data.
//!
//! Rust 1.100 and unicode-general-category 0.6 are jointly pinned: their filtered
//! mapping matches all Unicode 15 scalars, including .NET's U+0130 exception.

use unicode_general_category::{GeneralCategory, get_general_category};

use super::ClrString;

/// UriHelper.SpanToLowerInvariantString allocates fresh text even when unchanged.
/// Empty text uses String.Empty; isolated surrogates are preserved verbatim.
pub fn lowercase_fresh(input: impl Iterator<Item = u16>) -> ClrString {
    let mut result = Vec::with_capacity(input.size_hint().0);
    let mut pair = [0; 2];
    for decoded in char::decode_utf16(input) {
        match decoded {
            Ok(value) => {
                let value = if value == '\u{130}'
                    || get_general_category(value) == GeneralCategory::Unassigned
                {
                    value
                } else {
                    // Full lowercase has only one expansion in this data, U+0130,
                    // handled above. The remaining simple mapping has one scalar.
                    value.to_lowercase().next().unwrap_or(value)
                };
                result.extend_from_slice(value.encode_utf16(&mut pair));
            }
            Err(error) => result.push(error.unpaired_surrogate()),
        }
    }
    ClrString::from_utf16(result)
}
