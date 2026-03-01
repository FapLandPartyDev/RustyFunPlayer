//! Ordered transformations of the path supplied by a media source.

use std::sync::{Arc, OnceLock};

use serde::{Deserialize, Serialize};

use super::uri::unescape;
use crate::text::{ClrString, ordinal};

mod decode;
mod entities;
mod replacement;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DecodeType {
    #[default]
    UriUnescapeDataString,
    HttpUtilityHtmlDecode,
    HttpUtilityUrlDecode,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MediaPathModifier {
    FindReplace {
        find: String,
        replace: String,
        match_case: bool,
        use_regular_expressions: bool,
        /// The regular expression compiled on first use and shared by clones.
        #[serde(skip)]
        compiled: CompiledFind,
    },
    Decode {
        decode_type: DecodeType,
    },
}

impl MediaPathModifier {
    pub fn find_replace(find: String, replace: String) -> Self {
        Self::find_replace_with(find, replace, true, false)
    }

    pub fn find_replace_with(
        find: String,
        replace: String,
        match_case: bool,
        use_regular_expressions: bool,
    ) -> Self {
        Self::FindReplace {
            find,
            replace,
            match_case,
            use_regular_expressions,
            compiled: CompiledFind::default(),
        }
    }

    pub fn apply(&self, path: ClrString) -> ClrString {
        match self {
            Self::Decode { decode_type } => match decode_type {
                DecodeType::UriUnescapeDataString => unescape::data_string(&path),
                DecodeType::HttpUtilityHtmlDecode => decode::html(path),
                DecodeType::HttpUtilityUrlDecode => decode::http_url(path),
            },
            Self::FindReplace {
                find,
                replace,
                match_case,
                use_regular_expressions,
                compiled,
            } => {
                if *use_regular_expressions {
                    let Some(input) = path.as_str() else {
                        return path;
                    };
                    compiled
                        .replace_all(find, replace, *match_case, input)
                        .map(ClrString::from)
                        .unwrap_or(path)
                } else {
                    replace_literal(path, find, replace, *match_case)
                }
            }
        }
    }
}

fn replace_literal(path: ClrString, find: &str, replace: &str, match_case: bool) -> ClrString {
    if find.is_empty() {
        return path;
    }
    let find: Vec<_> = find.encode_utf16().collect();
    let units: Vec<_> = path.utf16_units().collect();
    let locate = |input: &[u16]| {
        input.windows(find.len()).position(|part| {
            if match_case {
                part == find
            } else {
                ordinal::equals_utf16(part.iter().copied(), find.iter().copied())
            }
        })
    };
    let Some(first) = locate(&units) else {
        return path;
    };
    let mut output = Vec::with_capacity(units.len());
    let mut remaining = units.as_slice();
    let mut next = Some(first);
    while let Some(start) = next {
        output.extend_from_slice(&remaining[..start]);
        output.extend(replace.encode_utf16());
        remaining = &remaining[start + find.len()..];
        next = locate(remaining);
    }
    output.extend_from_slice(remaining);
    ClrString::from_utf16(output)
}

/// Lazily compiled regular expression state for a find/replace modifier.
///
/// Configuration equality, serialization and debugging ignore this cache. A
/// cache compiled for different field values is bypassed, so editing the public
/// fields in place never applies a stale pattern.
#[derive(Clone, Default)]
pub struct CompiledFind(Arc<OnceLock<replacement::Compiled>>);

impl CompiledFind {
    fn replace_all(
        &self,
        find: &str,
        replace: &str,
        match_case: bool,
        input: &str,
    ) -> Option<String> {
        let compiled = self
            .0
            .get_or_init(|| replacement::Compiled::new(find, replace, match_case));
        if compiled.is_for(find, replace, match_case) {
            compiled.replace_all(input)
        } else {
            replacement::Compiled::new(find, replace, match_case).replace_all(input)
        }
    }
}

impl std::fmt::Debug for CompiledFind {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("CompiledFind")
    }
}

impl PartialEq for CompiledFind {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Eq for CompiledFind {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn regular_expressions_compile_once_and_ignore_a_stale_program() {
        let modifier =
            MediaPathModifier::find_replace_with("(a)(?<n>b)".into(), "$2$1".into(), true, true);
        let MediaPathModifier::FindReplace { compiled, .. } = &modifier else {
            unreachable!("constructed a find/replace modifier");
        };
        assert!(compiled.0.get().is_none());
        assert_eq!(modifier.apply("xab".into()).as_str(), Some("xba"));
        let program = compiled.0.get().map(std::ptr::from_ref);
        assert!(program.is_some());
        assert_eq!(modifier.apply("abab".into()).as_str(), Some("baba"));
        assert_eq!(compiled.0.get().map(std::ptr::from_ref), program);

        let mut edited = modifier.clone();
        if let MediaPathModifier::FindReplace { find, .. } = &mut edited {
            *find = "b".into();
        }
        assert_eq!(edited.apply("ab".into()).as_str(), Some("a$2$1"));
        assert_eq!(modifier.apply("ab".into()).as_str(), Some("ba"));
    }
}
