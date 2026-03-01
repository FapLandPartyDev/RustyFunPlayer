//! Full URI percent-unescaping from dotnet/runtime v9.0.0 (MIT).
//!
//! Invalid percent text and invalid UTF-8 bytes retain their original spelling.
//! Valid portions still decode; replacement decoding would lose that distinction.

use crate::text::ClrString;

use super::percent;

/// Uri.UnescapeDataString(string) returns the input reference when no '%' exists.
/// Once unescaping is attempted, even unchanged malformed text is newly allocated.
pub fn data_string(input: &ClrString) -> ClrString {
    if !input.utf16_units().any(|unit| unit == 37) {
        return input.clone();
    }
    let mut output = Vec::with_capacity(input.utf16_len());
    all_into(input.utf16_units(), &mut output);
    ClrString::from_utf16(output)
}

/// Append Unescape | UnescapeAll output. This excludes the safe/IRI-display
/// filtering modes; LocalPath's caller selects compression and secured prefixes.
pub fn all_into(input: impl Iterator<Item = u16>, output: &mut Vec<u16>) {
    let mut input = percent::Lookahead::new(input);
    let mut pair = [0; 2];
    while let Some(unit) = input.next() {
        if unit == 37
            && let Some(first) = percent::byte(&mut input, 0)
        {
            if first < 128 {
                output.push(u16::from(first));
                input.discard(2);
                continue;
            }
            if let Some((scalar, consumed)) = percent::utf8(first, &mut input) {
                output.extend_from_slice(scalar.encode_utf16(&mut pair));
                input.discard(consumed);
                continue;
            }
        }
        output.push(unit);
    }
}
