//! Constructor-time URI parsing from dotnet/runtime v9.0.0 Uri.cs (MIT).
//!
//! This is the absolute-constructor minimal stage. RelativeOrAbsolute promotion,
//! component offsets, remaining IRI text and property getters are separate work.

use crate::{media::path::PathFlavor, text::ClrString};

use super::{ImplicitFile, SchemeError, SchemeStart, authority, iri, parse_scheme, syntax};

pub const INDEX_MASK: u64 = 0xffff;
pub const AUTHORITY_FOUND: u64 = 0x100000;
pub const DOS_PATH: u64 = 0x8000000;
pub const UNIX_PATH: u64 = 0x100000000000;
const USER_DRIVEN_PARSING: u64 = 0x1000000;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MinimalError {
    BadAuthority,
    MustRootedPath,
    BadAuthorityTerminator,
    BadHostName,
    BadPort,
    BadFormat,
    SizeLimit,
}

impl From<authority::AuthorityError> for MinimalError {
    fn from(error: authority::AuthorityError) -> Self {
        match error {
            authority::AuthorityError::BadHostName => Self::BadHostName,
            authority::AuthorityError::BadPort => Self::BadPort,
            authority::AuthorityError::BadFormat => Self::BadFormat,
            authority::AuthorityError::SizeLimit => Self::SizeLimit,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Minimal {
    pub scheme: SchemeStart,
    pub syntax_flags: u32,
    pub unix_file_parser: bool,
    pub flags: u64,
    pub working: ClrString,
    pub error: Option<MinimalError>,
    pub exception: Option<authority::AuthorityException>,
}

pub fn parse(input: &ClrString, flavor: PathFlavor) -> Result<Minimal, SchemeError> {
    let scheme = parse_scheme(input, flavor)?;
    let units: Vec<_> = input.utf16_units().collect();
    let mut flags = scheme.position as u64;
    if let Some(kind) = scheme.implicit_file {
        flags |= authority::IMPLICIT_FILE
            | AUTHORITY_FOUND
            | match kind {
                ImplicitFile::Dos => DOS_PATH,
                ImplicitFile::Unc => authority::UNC_PATH,
                ImplicitFile::Unix => UNIX_PATH,
            };
    }
    if scheme.syntax_flags & syntax::ALLOW_IRI_PARSING != 0
        && iri::needs_transform(units.iter().copied())
    {
        flags |= authority::HAS_UNICODE;
    }
    let mut result = Minimal {
        syntax_flags: scheme.syntax_flags,
        unix_file_parser: scheme.implicit_file == Some(ImplicitFile::Unix),
        scheme,
        flags,
        working: input.clone(),
        error: None,
        exception: None,
    };
    result.run(input, &units, flavor);
    Ok(result)
}

impl Minimal {
    /// Unix-file substitution also replaces a FileLike parser's scheme/port.
    pub fn parser_name(&self) -> &str {
        if self.unix_file_parser {
            "file"
        } else {
            &self.scheme.name
        }
    }

    pub fn default_port(&self) -> i32 {
        if self.unix_file_parser {
            -1
        } else {
            self.scheme.default_port
        }
    }

    fn allows(&self, mask: u32) -> bool {
        self.syntax_flags & mask != 0
    }
    fn has(&self, mask: u64) -> bool {
        self.flags & mask != 0
    }
    fn unix_file(&mut self) {
        self.unix_file_parser = true;
        self.syntax_flags = syntax::catalog("file", true).1;
    }

    fn no_authority(&mut self, original: &ClrString, index: usize) {
        if self.has(authority::HAS_UNICODE)
            && let Some(prefix) = original.substring_utf16(0..index)
        {
            self.working = prefix;
        }
        self.flags |= index as u64 | authority::UNKNOWN_HOST;
    }

    fn run(&mut self, original: &ClrString, units: &[u16], flavor: PathFlavor) {
        let mut index = (self.flags & INDEX_MASK) as usize;
        let mut length = units.len();
        self.flags &= !(INDEX_MASK | USER_DRIVEN_PARSING);
        if length > index && lws(units[length - 1]) {
            length -= 1;
            while length != index {
                length -= 1;
                if !lws(units[length]) {
                    break;
                }
            }
            length += 1;
        }
        if flavor == PathFlavor::Unix && self.has(UNIX_PATH) {
            self.flags |= authority::BASIC_HOST | index as u64;
            return;
        }
        let dos_syntax = syntax::ALLOW_EMPTY_HOST | syntax::ALLOW_DOS_PATH;
        if self.syntax_flags & dos_syntax == dos_syntax
            && !self.has(authority::IMPLICIT_FILE)
            && index + 1 < length
        {
            let mut after = index;
            while after < length && slash(units[after]) {
                after += 1;
            }
            if self.allows(syntax::FILE_LIKE_URI) || after - index <= 3 {
                if after - index >= 2 {
                    self.flags |= AUTHORITY_FOUND;
                }
                if after + 1 < length
                    && matches!(units[after + 1], 58 | 124)
                    && letter(units[after])
                {
                    if after + 2 >= length || !slash(units[after + 2]) {
                        if self.allows(syntax::FILE_LIKE_URI) {
                            self.error = Some(MinimalError::MustRootedPath);
                            return;
                        }
                    } else {
                        self.flags |= DOS_PATH;
                        if self.allows(syntax::MUST_HAVE_AUTHORITY) {
                            self.flags |= AUTHORITY_FOUND;
                        }
                        index = if after != index && after - index != 2 {
                            after - 1
                        } else {
                            after
                        };
                    }
                } else if self.allows(syntax::FILE_LIKE_URI)
                    && after - index >= 2
                    && after - index != 3
                    && after < length
                    && !matches!(units[after], 63 | 35)
                {
                    self.flags |= authority::UNC_PATH;
                    index = after;
                } else if flavor == PathFlavor::Unix
                    && self.allows(syntax::FILE_LIKE_URI)
                    && units[after - 1] == 47
                    && after - index == 3
                {
                    self.unix_file();
                    self.flags |= UNIX_PATH | AUTHORITY_FOUND;
                    index += 2;
                }
            }
        }
        if !self.has(authority::UNC_PATH | DOS_PATH | UNIX_PATH) {
            if index + 2 <= length {
                if self.allows(syntax::MUST_HAVE_AUTHORITY) {
                    if slash(units[index]) && slash(units[index + 1]) {
                        self.flags |= AUTHORITY_FOUND;
                        index += 2;
                    } else {
                        self.error = Some(MinimalError::BadAuthority);
                        return;
                    }
                } else if self.allows(syntax::OPTIONAL_AUTHORITY)
                    && (self.has(AUTHORITY_FOUND) || (units[index] == 47 && units[index + 1] == 47))
                {
                    self.flags |= AUTHORITY_FOUND;
                    index += 2;
                } else if !self.allows(syntax::MAIL_TO_LIKE_URI) {
                    self.no_authority(original, index);
                    return;
                }
            } else if self.allows(syntax::MUST_HAVE_AUTHORITY) {
                self.error = Some(MinimalError::BadAuthority);
                return;
            } else if !self.allows(syntax::MAIL_TO_LIKE_URI) {
                self.no_authority(original, index);
                return;
            }
        }
        if self.has(DOS_PATH) {
            self.flags |= if self.has(AUTHORITY_FOUND) {
                authority::BASIC_HOST
            } else {
                authority::UNKNOWN_HOST
            };
            self.flags |= index as u64;
            return;
        }
        let Some(host) = authority::parse(original, index, length, self.flags, self.syntax_flags)
        else {
            self.exception = Some(authority::AuthorityException::ArgumentOutOfRange);
            return;
        };
        self.flags = host.flags;
        if let Some(exception) = host.exception {
            self.exception = Some(exception);
            return;
        }
        if let Some(error) = host.error {
            self.error = Some(error.into());
            return;
        }
        let Some(end) = host.end else {
            self.exception = Some(authority::AuthorityException::ArgumentOutOfRange);
            return;
        };
        index = end;
        if index < length {
            let terminator = units[index];
            if terminator == 92
                && !self.has(authority::IMPLICIT_FILE)
                && !self.allows(syntax::ALLOW_DOS_PATH)
            {
                self.error = Some(MinimalError::BadAuthorityTerminator);
                return;
            }
            if flavor == PathFlavor::Unix
                && terminator == 47
                && !self.has(authority::IMPLICIT_FILE)
                && self.has(authority::UNC_PATH)
                && self.scheme.name == "file"
                && !self.unix_file_parser
            {
                self.unix_file();
            }
        }
        if let Some(host) = host.new_host {
            self.working = host;
        }
        self.flags |= index as u64;
    }
}

fn lws(unit: u16) -> bool {
    matches!(unit, 9 | 10 | 13 | 32)
}
fn slash(unit: u16) -> bool {
    matches!(unit, 47 | 92)
}
fn letter(unit: u16) -> bool {
    (65..=90).contains(&unit) || (97..=122).contains(&unit)
}
