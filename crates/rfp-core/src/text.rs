//! Lossless .NET text at compatibility boundaries.
//!
//! Most values share ordinary UTF-8 storage. Unpaired UTF-16 surrogates remain
//! distinct values; replacement characters belong only in display output.

use std::{
    borrow::Cow,
    fmt,
    ops::Range,
    sync::{Arc, OnceLock},
};

pub mod casing;
pub mod normalization;
pub mod ordinal;

/// .NET regular expressions match `\d` against UTF-16 code units.
pub fn is_regex_decimal(character: char) -> bool {
    use unicode_general_category::{GeneralCategory, get_general_category};

    character <= '\u{ffff}' && get_general_category(character) == GeneralCategory::DecimalNumber
}

/// A .NET string, compared by its UTF-16 code units without normalization.
///
/// Private storage keeps a canonical representation: well-formed strings always
/// use UTF-8, so equality and hashing agree regardless of the input encoding.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct ClrString(Storage);

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
enum Storage {
    Utf8(Arc<str>),
    Unpaired(Arc<[u16]>),
}

impl ClrString {
    /// The shared String.Empty instance returned by ordinary .NET constructors.
    /// From<Arc<str>> can still retain a separately supplied empty allocation.
    pub fn empty() -> Self {
        static EMPTY: OnceLock<Arc<str>> = OnceLock::new();
        Self(Storage::Utf8(EMPTY.get_or_init(|| Arc::from("")).clone()))
    }

    pub fn from_utf16(units: impl Into<Arc<[u16]>>) -> Self {
        let units = units.into();
        match String::from_utf16(&units) {
            Ok(text) => text.into(),
            Err(_) => Self(Storage::Unpaired(units)),
        }
    }

    /// Borrow UTF-8 only when conversion preserves every original code unit.
    pub fn as_str(&self) -> Option<&str> {
        match &self.0 {
            Storage::Utf8(text) => Some(text),
            Storage::Unpaired(_) => None,
        }
    }

    /// Share display bytes without copying well-formed strings. Unpaired text
    /// requires an explicit display conversion and keeps its UTF-16 identity.
    pub fn utf8_arc(&self) -> Option<Arc<str>> {
        match &self.0 {
            Storage::Utf8(text) => Some(text.clone()),
            Storage::Unpaired(_) => None,
        }
    }

    pub fn utf16_units(&self) -> impl Iterator<Item = u16> + Clone + '_ {
        match &self.0 {
            Storage::Utf8(text) => Units::Utf8(text.encode_utf16()),
            Storage::Unpaired(units) => Units::Unpaired(units.iter()),
        }
    }

    pub fn utf16_len(&self) -> usize {
        match &self.0 {
            Storage::Utf8(text) => text.encode_utf16().count(),
            Storage::Unpaired(units) => units.len(),
        }
    }

    /// CLR Substring(start, length): empty precedes whole-input identity, and
    /// splitting a surrogate pair retains the resulting unpaired code unit.
    pub fn substring_utf16(&self, range: Range<usize>) -> Option<Self> {
        let length = self.utf16_len();
        if range.start > range.end || range.end > length {
            return None;
        }
        if range.is_empty() {
            return Some(Self::empty());
        }
        if range.start == 0 && range.end == length {
            return Some(self.clone());
        }
        Some(Self::from_utf16(
            self.utf16_units()
                .skip(range.start)
                .take(range.len())
                .collect::<Vec<_>>(),
        ))
    }

    /// String.Concat(string, string) for non-null operands, including its
    /// empty-input reference rules. Nullable CLR arguments are handled at the
    /// managed boundary before this operation.
    pub fn concat(&self, other: &Self) -> Self {
        let empty = |text: &Self| text.utf16_units().next().is_none();
        if empty(self) {
            return if empty(other) {
                Self::empty()
            } else {
                other.clone()
            };
        }
        if empty(other) {
            return self.clone();
        }
        if let (Some(first), Some(second)) = (self.as_str(), other.as_str()) {
            let mut combined = String::with_capacity(first.len() + second.len());
            combined.push_str(first);
            combined.push_str(second);
            combined.into()
        } else {
            Self::from_utf16(
                self.utf16_units()
                    .chain(other.utf16_units())
                    .collect::<Vec<_>>(),
            )
        }
    }

    /// For presentation only. Never use this conversion for keys or paths.
    pub fn to_utf8_lossy(&self) -> Cow<'_, str> {
        match &self.0 {
            Storage::Utf8(text) => Cow::Borrowed(text),
            Storage::Unpaired(units) => Cow::Owned(String::from_utf16_lossy(units)),
        }
    }

    /// Preserve reference identity where original path modifiers inspect it.
    pub fn ptr_eq(&self, other: &Self) -> bool {
        match (&self.0, &other.0) {
            (Storage::Utf8(left), Storage::Utf8(right)) => Arc::ptr_eq(left, right),
            (Storage::Unpaired(left), Storage::Unpaired(right)) => Arc::ptr_eq(left, right),
            _ => false,
        }
    }
}

impl From<Arc<str>> for ClrString {
    fn from(text: Arc<str>) -> Self {
        Self(Storage::Utf8(text))
    }
}

impl From<String> for ClrString {
    fn from(text: String) -> Self {
        if text.is_empty() {
            Self::empty()
        } else {
            Self::from(Arc::<str>::from(text))
        }
    }
}

impl From<&str> for ClrString {
    fn from(text: &str) -> Self {
        if text.is_empty() {
            Self::empty()
        } else {
            Self::from(Arc::<str>::from(text))
        }
    }
}

impl fmt::Display for ClrString {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.to_utf8_lossy())
    }
}

#[derive(Clone)]
enum Units<'a> {
    Utf8(std::str::EncodeUtf16<'a>),
    Unpaired(std::slice::Iter<'a, u16>),
}

impl Iterator for Units<'_> {
    type Item = u16;

    fn next(&mut self) -> Option<Self::Item> {
        match self {
            Self::Utf8(units) => units.next(),
            Self::Unpaired(units) => units.next().copied(),
        }
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        match self {
            Self::Utf8(units) => units.size_hint(),
            Self::Unpaired(units) => units.size_hint(),
        }
    }
}
