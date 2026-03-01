use std::borrow::Cow;

/// Decode script files like the original `StreamReader`: detect Unicode BOMs,
/// otherwise use UTF-8, and replace malformed input instead of rejecting a file.
pub fn decode_text(bytes: &[u8]) -> Cow<'_, str> {
    // UTF-32 LE shares its first two bytes with UTF-16 LE.
    if let Some(bytes) = bytes.strip_prefix(&[0xff, 0xfe, 0x00, 0x00]) {
        return utf32(bytes, u32::from_le_bytes).into();
    }
    if let Some(bytes) = bytes.strip_prefix(&[0x00, 0x00, 0xfe, 0xff]) {
        return utf32(bytes, u32::from_be_bytes).into();
    }
    if let Some(bytes) = bytes.strip_prefix(&[0xff, 0xfe]) {
        return utf16(bytes, u16::from_le_bytes).into();
    }
    if let Some(bytes) = bytes.strip_prefix(&[0xfe, 0xff]) {
        return utf16(bytes, u16::from_be_bytes).into();
    }
    String::from_utf8_lossy(bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes))
}

fn utf16(bytes: &[u8], decode: fn([u8; 2]) -> u16) -> String {
    let (units, remainder) = bytes.as_chunks::<2>();
    let mut text: String = char::decode_utf16(units.iter().map(|&unit| decode(unit)))
        .map(|character| character.unwrap_or(char::REPLACEMENT_CHARACTER))
        .collect();
    if !remainder.is_empty() {
        text.push(char::REPLACEMENT_CHARACTER);
    }
    text
}

fn utf32(bytes: &[u8], decode: fn([u8; 4]) -> u32) -> String {
    let (units, remainder) = bytes.as_chunks::<4>();
    let mut text: String = units
        .iter()
        .map(|unit| char::from_u32(decode(*unit)).unwrap_or(char::REPLACEMENT_CHARACTER))
        .collect();
    if !remainder.is_empty() {
        text.push(char::REPLACEMENT_CHARACTER);
    }
    text
}
