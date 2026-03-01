//! Component offsets and remaining IRI parsing from dotnet/runtime v9.0.0
//! Uri.CreateUriInfo / ParseRemaining (MIT), for built-in parser policies.

use crate::text::ClrString;

use super::{
    authority, canonical, iri,
    minimal::{self, Minimal},
    syntax,
};

pub const PATH_NOT_CANONICAL: u64 = 0x10;
pub const SHOULD_COMPRESS: u64 = 0x2000;
pub const FIRST_SLASH_ABSENT: u64 = 0x4000;
const SCHEME_NOT_CANONICAL: u64 = 1;
const USER_NOT_CANONICAL: u64 = 2;
const PORT_NOT_CANONICAL: u64 = 8;
const QUERY_NOT_CANONICAL: u64 = 0x20;
const FRAGMENT_NOT_CANONICAL: u64 = 0x40;
const ESCAPED_USER_NOT_CANONICAL: u64 = 0x80;
const ESCAPED_PORT_NOT_CANONICAL: u64 = 0x200;
const ESCAPED_PATH_NOT_CANONICAL: u64 = 0x400;
const ESCAPED_QUERY_NOT_CANONICAL: u64 = 0x800;
const ESCAPED_FRAGMENT_NOT_CANONICAL: u64 = 0x1000;
const BACKSLASH_IN_PATH: u64 = 0x8000;
const NOT_DEFAULT_PORT: u64 = 0x800000;
const MINIMAL_INFO: u64 = 0x40000000;
const ALL_INFO: u64 = 0x80000000;
const USER_IRI_CANONICAL: u64 = 0x8000000000;
const PATH_IRI_CANONICAL: u64 = 0x10000000000;
const QUERY_IRI_CANONICAL: u64 = 0x20000000000;
const FRAGMENT_IRI_CANONICAL: u64 = 0x40000000000;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Offsets {
    pub scheme: usize,
    pub user: usize,
    pub host: usize,
    pub path: usize,
    pub query: usize,
    pub fragment: usize,
    pub end: usize,
    pub port: i32,
}

#[derive(Clone, Debug)]
pub struct Components {
    pub minimal: Minimal,
    pub offsets: Offsets,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ComponentError {
    InvalidMinimal,
    SizeLimit,
    IndexOutOfRange,
}

impl Components {
    /// The minimal stage must have succeeded for this exact original string.
    pub fn parse(original: &ClrString, minimal: Minimal) -> Result<Self, ComponentError> {
        if minimal.error.is_some() || minimal.exception.is_some() {
            return Err(ComponentError::InvalidMinimal);
        }
        let mut parsed = Self {
            minimal,
            offsets: Offsets::default(),
        };
        parsed.create_info(original)?;
        parsed.remaining(original)?;
        Ok(parsed)
    }

    fn has(&self, mask: u64) -> bool {
        self.minimal.flags & mask != 0
    }
    fn allows(&self, mask: u32) -> bool {
        self.minimal.syntax_flags & mask != 0
    }

    fn create_info(&mut self, original: &ClrString) -> Result<(), ComponentError> {
        let text: Vec<_> = self.minimal.working.utf16_units().collect();
        let mut flags = self.minimal.flags;
        let end = (flags & minimal::INDEX_MASK) as usize;
        let mut index;
        let mut not_canonical = false;
        self.offsets.end = text.len();
        if self.has(authority::IMPLICIT_FILE) {
            index = text.iter().take_while(|&&unit| lws(unit)).count();
            self.offsets.scheme = index;
            if self.has(authority::UNC_PATH) {
                index += 2;
                while index < end && slash(unit(&text, index)?) {
                    index += 1;
                }
            }
        } else {
            index = self.minimal.parser_name().len();
            while unit(&text, index)? != 58 {
                index += 1;
                self.offsets.scheme += 1;
            }
            index += 1;
            if self.has(minimal::AUTHORITY_FOUND) {
                not_canonical = unit(&text, index)? == 92 || unit(&text, index + 1)? == 92;
                index += 2;
                if self.has(authority::UNC_PATH | minimal::DOS_PATH) {
                    while index < end && slash(unit(&text, index)?) {
                        not_canonical = true;
                        index += 1;
                    }
                }
            }
        }
        self.offsets.port = self.minimal.default_port().max(0);
        let host_type = flags & authority::HOST_TYPE_MASK;
        if host_type == authority::UNKNOWN_HOST || self.has(minimal::DOS_PATH) {
            self.offsets.user = end;
            self.offsets.host = end;
            self.offsets.path = end;
            flags &= !minimal::INDEX_MASK;
            if not_canonical {
                flags |= SCHEME_NOT_CANONICAL;
            }
        } else {
            self.offsets.user = index;
            if host_type == authority::BASIC_HOST {
                self.offsets.host = index;
                self.offsets.path = end;
                flags &= !minimal::INDEX_MASK;
            } else {
                if self.has(authority::HAS_USER_INFO) {
                    while unit(&text, index)? != 64 {
                        index += 1;
                    }
                    index += 1;
                }
                self.offsets.host = index;
                index = end;
                flags &= !minimal::INDEX_MASK;
                if not_canonical {
                    flags |= SCHEME_NOT_CANONICAL;
                }
                self.offsets.path = index;
                let source: Vec<_> = original.utf16_units().collect();
                if self.has(authority::HAS_UNICODE) {
                    self.offsets.end = source.len();
                }
                if index < self.offsets.end && source[index] == 58 {
                    index += 1;
                    let start = index;
                    let mut port = 0;
                    if source.get(index) == Some(&48) {
                        flags |= PORT_NOT_CANONICAL | ESCAPED_PORT_NOT_CANONICAL;
                    }
                    while index < self.offsets.end && (48..=57).contains(&source[index]) {
                        port = port * 10 + i32::from(source[index] - 48);
                        index += 1;
                    }
                    if index != start && port != self.minimal.default_port() {
                        self.offsets.port = port;
                        flags |= NOT_DEFAULT_PORT;
                    } else {
                        flags |= PORT_NOT_CANONICAL | ESCAPED_PORT_NOT_CANONICAL;
                    }
                    self.offsets.path = index;
                }
            }
        }
        self.minimal.flags = flags | MINIMAL_INFO;
        Ok(())
    }

    fn scan(&self, text: &[u16], start: usize, end: usize, delimiter: u16) -> (usize, u8) {
        canonical::scan(
            text,
            start,
            end,
            delimiter,
            self.minimal.syntax_flags,
            self.has(authority::IMPLICIT_FILE),
            self.has(authority::HAS_UNICODE),
        )
    }

    fn append_iri(
        &mut self,
        original: &[u16],
        start: usize,
        end: usize,
        query: bool,
    ) -> Result<(), ComponentError> {
        let addition = iri::transform(original[start..end].iter().copied(), query);
        self.minimal.working = self.minimal.working.concat(&addition);
        if self.minimal.working.utf16_len() > u16::MAX as usize {
            return Err(ComponentError::SizeLimit);
        }
        Ok(())
    }

    fn remaining(&mut self, original: &ClrString) -> Result<(), ComponentError> {
        let build_iri = self.has(authority::HAS_UNICODE);
        let source: Vec<_> = original.utf16_units().collect();
        let mut text: Vec<_> = self.minimal.working.utf16_units().collect();
        let mut length = trimmed(&text, self.offsets.scheme);
        let mut flags = 0;
        if self.has(authority::IMPLICIT_FILE) {
            flags |= SCHEME_NOT_CANONICAL;
        } else {
            let name = self.minimal.parser_name();
            if !name
                .encode_utf16()
                .eq(text[self.offsets.scheme..].iter().copied().take(name.len()))
            {
                flags |= SCHEME_NOT_CANONICAL;
            }
            let colon = self.offsets.scheme + name.len();
            if self.has(minimal::AUTHORITY_FOUND)
                && (colon + 3 >= length || text[colon + 1] != 47 || text[colon + 2] != 47)
            {
                flags |= SCHEME_NOT_CANONICAL;
            }
            if self.has(authority::HAS_USER_INFO) {
                let (_, result) = self.scan(&text, self.offsets.user, self.offsets.host, 64);
                flags |= component_flags(
                    result,
                    USER_NOT_CANONICAL,
                    ESCAPED_USER_NOT_CANONICAL,
                    USER_IRI_CANONICAL,
                    self.allows(syntax::ALLOW_IRI_PARSING),
                );
            }
        }
        let mut index = self.offsets.path;
        let mut original_index = index;
        if build_iri {
            if self.minimal.parser_name() == "file" && !self.has(authority::UNC_PATH) {
                self.minimal.working = if self.has(authority::IMPLICIT_FILE) {
                    ClrString::empty()
                } else {
                    ClrString::from(format!("{}://", self.minimal.parser_name()))
                };
            }
            self.offsets.path = self.minimal.working.utf16_len();
            index = self.offsets.path;
            let start = original_index;
            original_index = source[start..]
                .iter()
                .position(|&unit| {
                    !self.has(authority::IMPLICIT_FILE)
                        && ((unit == 63 && self.allows(syntax::MAY_HAVE_QUERY))
                            || (unit == 35 && self.allows(syntax::MAY_HAVE_FRAGMENT)))
                })
                .map_or(source.len(), |offset| start + offset);
            self.append_iri(&source, start, original_index, false)?;
            text = self.minimal.working.utf16_units().collect();
            length = text.len();
            if self.minimal.working == *original {
                length = trimmed(&text, index);
            }
        }
        let delimiter = if self.has(authority::IMPLICIT_FILE)
            || !self.allows(syntax::MAY_HAVE_QUERY | syntax::MAY_HAVE_FRAGMENT)
        {
            canonical::DUMMY
        } else if self.allows(syntax::MAY_HAVE_QUERY) {
            63
        } else if self.allows(syntax::MAY_HAVE_FRAGMENT) {
            35
        } else {
            canonical::EOL
        };
        let (next, mut result) = self.scan(&text, index, length, delimiter);
        index = next;
        if self.has(minimal::AUTHORITY_FOUND)
            && self.allows(syntax::PATH_IS_ROOTED)
            && (self.offsets.path == length || !slash(text[self.offsets.path]))
        {
            flags |= FIRST_SLASH_ABSENT;
        }
        let mut non_canonical = false;
        if self.has(minimal::DOS_PATH)
            || (self.has(minimal::AUTHORITY_FOUND)
                && self.allows(
                    syntax::COMPRESS_PATH
                        | syntax::CONVERT_PATH_SLASHES
                        | syntax::UNESCAPE_DOTS_AND_SLASHES,
                ))
        {
            if (result & canonical::ESCAPED_DOT_SLASH != 0
                && self.allows(syntax::UNESCAPE_DOTS_AND_SLASHES))
                || (result & canonical::BACKSLASH != 0 && self.allows(syntax::CONVERT_PATH_SLASHES))
            {
                flags |= PATH_NOT_CANONICAL | ESCAPED_PATH_NOT_CANONICAL;
                non_canonical = true;
            }
            if self.allows(syntax::COMPRESS_PATH)
                && (flags & ESCAPED_PATH_NOT_CANONICAL != 0 || result & canonical::DOT_SLASH != 0)
            {
                flags |= SHOULD_COMPRESS;
            }
            if result & canonical::BACKSLASH != 0 {
                flags |= BACKSLASH_IN_PATH;
            }
        } else if result & canonical::BACKSLASH != 0 {
            flags |= ESCAPED_PATH_NOT_CANONICAL;
            non_canonical = true;
        }
        if result & canonical::DISPLAY == 0
            && (!self.has(authority::IMPLICIT_FILE) || result & canonical::RESERVED != 0)
        {
            flags |= PATH_NOT_CANONICAL;
            non_canonical = true;
        }
        if self.has(authority::IMPLICIT_FILE)
            && result & (canonical::RESERVED | canonical::ESCAPED) != 0
        {
            result &= !canonical::ESCAPED;
        }
        if result & canonical::ESCAPED == 0 {
            flags |= ESCAPED_PATH_NOT_CANONICAL;
        }
        if self.allows(syntax::ALLOW_IRI_PARSING)
            && !non_canonical
            && iri_canonical(result & !canonical::BACKSLASH)
        {
            flags |= PATH_IRI_CANONICAL;
        }
        if build_iri && source.get(original_index) == Some(&63) {
            let start = original_index;
            original_index = if self.allows(syntax::MAY_HAVE_FRAGMENT) {
                source[start + 1..]
                    .iter()
                    .position(|&unit| unit == 35)
                    .map_or(source.len(), |offset| start + 1 + offset)
            } else {
                source.len()
            };
            self.append_iri(&source, start, original_index, true)?;
            text = self.minimal.working.utf16_units().collect();
            length = text.len();
            if self.minimal.working == *original {
                length = trimmed(&text, index);
            }
        }
        self.offsets.query = index;
        if index < length && text[index] == 63 {
            let (next, result) = self.scan(
                &text,
                index + 1,
                length,
                if self.allows(syntax::MAY_HAVE_FRAGMENT) {
                    35
                } else {
                    canonical::EOL
                },
            );
            index = next;
            flags |= component_flags(
                result,
                QUERY_NOT_CANONICAL,
                ESCAPED_QUERY_NOT_CANONICAL,
                QUERY_IRI_CANONICAL,
                self.allows(syntax::ALLOW_IRI_PARSING),
            );
        }
        if build_iri && source.get(original_index) == Some(&35) {
            self.append_iri(&source, original_index, source.len(), false)?;
            text = self.minimal.working.utf16_units().collect();
            length = trimmed(&text, index);
        }
        self.offsets.fragment = index;
        if index < length && text[index] == 35 {
            let (next, result) = self.scan(&text, index + 1, length, canonical::EOL);
            index = next;
            flags |= component_flags(
                result,
                FRAGMENT_NOT_CANONICAL,
                ESCAPED_FRAGMENT_NOT_CANONICAL,
                FRAGMENT_IRI_CANONICAL,
                self.allows(syntax::ALLOW_IRI_PARSING),
            );
        }
        self.offsets.end = index;
        self.minimal.flags |= flags | ALL_INFO;
        Ok(())
    }
}

fn iri_canonical(result: u8) -> bool {
    result
        & (canonical::DISPLAY
            | canonical::ESCAPED
            | canonical::BACKSLASH
            | canonical::NON_ASCII
            | canonical::NOT_IRI)
        == canonical::DISPLAY | canonical::NON_ASCII
}
fn component_flags(result: u8, display: u64, escaped: u64, iri: u64, iri_enabled: bool) -> u64 {
    (if result & canonical::DISPLAY == 0 {
        display
    } else {
        0
    }) | (if result & (canonical::ESCAPED | canonical::BACKSLASH) != canonical::ESCAPED {
        escaped
    } else {
        0
    }) | (if iri_enabled && iri_canonical(result) {
        iri
    } else {
        0
    })
}
fn trimmed(text: &[u16], start: usize) -> usize {
    let mut end = text.len();
    while end > start && lws(text[end - 1]) {
        end -= 1;
    }
    end
}
fn lws(unit: u16) -> bool {
    matches!(unit, 9 | 10 | 13 | 32)
}
fn unit(text: &[u16], index: usize) -> Result<u16, ComponentError> {
    text.get(index)
        .copied()
        .ok_or(ComponentError::IndexOutOfRange)
}
fn slash(unit: u16) -> bool {
    matches!(unit, 47 | 92)
}
