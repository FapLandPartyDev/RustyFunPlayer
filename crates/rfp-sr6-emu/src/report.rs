//! Small JSON writers for the ready line, wire log and report.

use std::{collections::BTreeMap, fmt::Write};

/// A JSON string literal.
pub fn json_string(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if u32::from(c) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// A JSON string literal for bytes that may not be UTF-8.
pub fn json_bytes(bytes: &[u8]) -> String {
    json_string(&String::from_utf8_lossy(bytes))
}

/// `{"key":count,...}` in key order.
pub fn json_counts<K: AsRef<str>>(counts: &BTreeMap<K, u64>) -> String {
    let members: Vec<String> = counts
        .iter()
        .map(|(key, value)| format!("{}:{value}", json_string(key.as_ref())))
        .collect();
    format!("{{{}}}", members.join(","))
}

/// A number or `null`.
pub fn json_optional(value: Option<u64>) -> String {
    value.map_or_else(|| "null".to_owned(), |value| value.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_like_the_wire_log() {
        assert_eq!(
            json_string("a\"b\\c\r\n\u{1}"),
            "\"a\\\"b\\\\c\\r\\n\\u0001\""
        );
    }
}
