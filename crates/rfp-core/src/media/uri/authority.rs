//! CheckAuthorityHelper from dotnet/runtime v9.0.0 Uri.cs (MIT).
//!
//! This stage preserves parsing errors, flag mutations, rewritten host text and
//! return offsets. Scheme dispatch and subsequent URI component creation remain
//! separate stages. Input bounds and the initial no-error state are explicit.

use std::ops::ControlFlow;

use crate::text::{ClrString, normalization};

use super::{dns, ipv4, ipv6, iri, syntax, unc};

pub const HOST_TYPE_MASK: u64 = 0x70000;
pub const IPV6_HOST: u64 = 0x10000;
pub const IPV4_HOST: u64 = 0x20000;
pub const DNS_HOST: u64 = 0x30000;
pub const UNC_HOST: u64 = 0x40000;
pub const BASIC_HOST: u64 = 0x50000;
pub const UNKNOWN_HOST: u64 = 0x70000;
pub const HAS_USER_INFO: u64 = 0x200000;
pub const CANONICAL_DNS_HOST: u64 = 0x2000000;
pub const UNC_PATH: u64 = 0x10000000;
pub const IMPLICIT_FILE: u64 = 0x20000000;
pub const HAS_UNICODE: u64 = 0x200000000;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AuthorityError {
    BadHostName,
    BadPort,
    BadFormat,
    SizeLimit,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AuthorityException {
    ArgumentOutOfRange,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Authority {
    pub end: Option<usize>,
    pub flags: u64,
    pub new_host: Option<ClrString>,
    pub error: Option<AuthorityError>,
    pub exception: Option<AuthorityException>,
}

/// The runtime caller supplies a clean error value and its original Unicode
/// string as backing text. Invalid Rust slice bounds return None without access.
pub fn parse(
    input: &ClrString,
    start: usize,
    length: usize,
    flags: u64,
    syntax_flags: u32,
) -> Option<Authority> {
    let units: Vec<_> = input.utf16_units().collect();
    if start > length || length > units.len() {
        return None;
    }
    let mut check = Check {
        output: Authority {
            end: None,
            flags,
            new_host: if flags & HAS_UNICODE != 0 {
                Some(input.substring_utf16(0..start)?)
            } else {
                None
            },
            error: None,
            exception: None,
        },
        units,
        syntax: syntax_flags,
    };
    match check.run(start, length) {
        Ok(end) => check.output.end = Some(end),
        Err(error) => check.output.exception = Some(error),
    }
    Some(check.output)
}

struct Check {
    output: Authority,
    units: Vec<u16>,
    syntax: u32,
}

impl Check {
    fn allows(&self, mask: u32) -> bool {
        self.syntax & mask != 0
    }
    fn unicode(&self) -> bool {
        self.output.flags & HAS_UNICODE != 0
    }
    fn not_implicit(&self) -> bool {
        self.output.flags & IMPLICIT_FILE == 0
    }

    fn append(&mut self, text: ClrString) {
        self.output.new_host = Some(
            self.output
                .new_host
                .take()
                .unwrap_or_else(ClrString::empty)
                .concat(&text),
        );
    }

    fn raw(&self, start: usize, end: usize) -> Result<&[u16], AuthorityException> {
        self.units
            .get(start..end)
            .ok_or(AuthorityException::ArgumentOutOfRange)
    }

    fn append_raw(&mut self, start: usize, end: usize) -> Result<(), AuthorityException> {
        let text = ClrString::from_utf16(self.raw(start, end)?);
        self.append(text);
        Ok(())
    }

    fn normalize_append(
        &mut self,
        start: usize,
        end: usize,
        strip_bidi: bool,
        error: AuthorityError,
    ) -> Result<bool, AuthorityException> {
        let text = if strip_bidi {
            normalization::strip_bidi_fresh(self.raw(start, end)?.iter().copied())
        } else {
            ClrString::from_utf16(self.raw(start, end)?)
        };
        match normalization::form_c(&text) {
            Ok(text) => {
                self.append(text);
                Ok(true)
            }
            Err(_) => {
                self.output.error = Some(error);
                Ok(false)
            }
        }
    }

    fn run(&mut self, index: usize, length: usize) -> Result<usize, AuthorityException> {
        let input_start = index;
        if index == length
            || matches!(self.units[index], 47 | 35 | 63)
            || (self.units[index] == 92 && self.allows(syntax::FILE_LIKE_URI))
        {
            self.empty_host();
            return Ok(index);
        }
        let ControlFlow::Continue((host_start, first)) = self.user_info(index, length) else {
            return Ok(index);
        };
        let end = self.host(host_start, first, length)?;
        let index = match self.port(index, end, length)? {
            ControlFlow::Continue(index) => index,
            ControlFlow::Break(offset) => return Ok(offset),
        };
        self.other_host(input_start, index, end, length)
    }

    fn empty_host(&mut self) {
        if self.allows(syntax::ALLOW_EMPTY_HOST) {
            self.output.flags &= !UNC_PATH;
            if self.not_implicit() {
                self.output.flags |= BASIC_HOST;
            } else {
                self.output.error = Some(AuthorityError::BadHostName);
            }
        } else {
            self.output.error = Some(AuthorityError::BadHostName);
        }
    }

    /// Skips user information before `@`, returning the host start and its first unit.
    fn user_info(&mut self, index: usize, end: usize) -> ControlFlow<(), (usize, u16)> {
        let input_start = index;
        let mut host_start = index;
        let mut first = self.units[index];
        if self.allows(syntax::MAY_HAVE_USER_INFO) {
            while host_start < end {
                if host_start == end - 1 || matches!(self.units[host_start], 63 | 35 | 92 | 47) {
                    host_start = index;
                    break;
                }
                if self.units[host_start] == 64 {
                    self.output.flags |= HAS_USER_INFO;
                    if self.unicode() {
                        let user = iri::transform(
                            self.units[input_start..host_start + 1].iter().copied(),
                            false,
                        );
                        self.append(user);
                        if self
                            .output
                            .new_host
                            .as_ref()
                            .is_some_and(|host| host.utf16_len() > 65535)
                        {
                            self.output.error = Some(AuthorityError::SizeLimit);
                            return ControlFlow::Break(());
                        }
                    }
                    host_start += 1;
                    first = self.units[host_start];
                    break;
                }
                host_start += 1;
            }
        }
        ControlFlow::Continue((host_start, first))
    }

    /// Classifies the host as IPv6, IPv4, DNS or UNC and returns its end.
    fn host(
        &mut self,
        host_start: usize,
        first: u16,
        mut end: usize,
    ) -> Result<usize, AuthorityException> {
        let mut matched = false;
        if first == 91
            && self.allows(syntax::ALLOW_IPV6_HOST)
            && let Some(ip_end) = ipv6::valid_end(&self.units, host_start + 1, end)
        {
            end = ip_end;
            self.output.flags |= IPV6_HOST;
            if self.unicode() {
                self.append_raw(host_start, end)?;
            }
            matched = true;
        }
        if !matched && (48..=57).contains(&first) && self.allows(syntax::ALLOW_IPV4_HOST) {
            let host = self.raw(host_start, end)?;
            let valid = if self.allows(syntax::V1_UNKNOWN_URI) {
                match ipv4::canonical_end(host, false, self.not_implicit()) {
                    Some(offset) => {
                        end = host_start + offset;
                        true
                    }
                    None => false,
                }
            } else {
                let scan = ipv4::noncanonical(host, self.not_implicit());
                end = host_start + scan.end;
                scan.value.is_some()
            };
            if valid {
                self.output.flags |= IPV4_HOST;
                if self.unicode() {
                    self.append_raw(host_start, end)?;
                }
                matched = true;
            }
        }
        if !matched
            && self.allows(syntax::ALLOW_DNS_HOST)
            && !self.allows(syntax::ALLOW_IRI_PARSING)
        {
            let scan = dns::validate(self.raw(host_start, end)?, false, self.not_implicit());
            if scan.valid {
                end = host_start + scan.length;
                self.output.flags |= DNS_HOST;
                if !self
                    .raw(host_start, end)?
                    .iter()
                    .any(|&unit| (65..=90).contains(&unit))
                {
                    self.output.flags |= CANONICAL_DNS_HOST;
                }
                matched = true;
            }
        }
        if !matched
            && self.allows(syntax::ALLOW_DNS_HOST)
            && (self.unicode() || self.allows(syntax::ALLOW_IDN))
        {
            let scan = dns::validate(self.raw(host_start, end)?, true, self.not_implicit());
            if scan.valid {
                end = host_start + scan.length;
                self.output.flags |= DNS_HOST;
                if self.unicode() {
                    self.normalize_append(host_start, end, true, AuthorityError::BadHostName)?;
                }
                matched = true;
            }
        }
        if !matched
            && self.allows(syntax::ALLOW_UNC_HOST)
            && let Some(offset) = unc::valid_end(self.raw(host_start, end)?, self.not_implicit())
        {
            end = host_start + offset;
            if offset <= unc::MAX_INTERNET_NAME_LENGTH {
                self.output.flags |= UNC_HOST;
                if self.unicode() {
                    self.append_raw(host_start, end)?;
                }
            }
        }
        Ok(end)
    }

    /// Validates a port or backslash after the host. `Break` ends the run at its offset.
    fn port(
        &mut self,
        mut index: usize,
        end: usize,
        length: usize,
    ) -> Result<ControlFlow<usize, usize>, AuthorityException> {
        if end < length
            && self.units[end] == 92
            && self.output.flags & HOST_TYPE_MASK != 0
            && !self.allows(syntax::FILE_LIKE_URI)
        {
            if self.allows(syntax::V1_UNKNOWN_URI) {
                self.output.error = Some(AuthorityError::BadHostName);
                self.output.flags |= UNKNOWN_HOST;
                return Ok(ControlFlow::Break(end));
            }
            self.output.flags &= !HOST_TYPE_MASK;
        } else if end < length && self.units[end] == 58 {
            if self.allows(syntax::MAY_HAVE_PORT) {
                let mut port = 0_u32;
                let port_start = end;
                index = end + 1;
                while index < length {
                    match self.units[index] {
                        48..=57 => {
                            port = port * 10 + u32::from(self.units[index] - 48);
                            if port > 65535 {
                                break;
                            }
                        }
                        47 | 63 | 35 => break,
                        _ => {
                            if self.allows(syntax::ALLOW_ANY_OTHER_HOST)
                                && !self.allows(syntax::V1_UNKNOWN_URI)
                            {
                                self.output.flags &= !HOST_TYPE_MASK;
                                break;
                            }
                            self.output.error = Some(AuthorityError::BadPort);
                            return Ok(ControlFlow::Break(index));
                        }
                    }
                    index += 1;
                }
                if port > 65535 {
                    if self.allows(syntax::ALLOW_ANY_OTHER_HOST) {
                        self.output.flags &= !HOST_TYPE_MASK;
                    } else {
                        self.output.error = Some(AuthorityError::BadPort);
                        return Ok(ControlFlow::Break(index));
                    }
                }
                if self.unicode() {
                    self.append_raw(port_start, index)?;
                }
            } else {
                self.output.flags &= !HOST_TYPE_MASK;
            }
        }
        Ok(ControlFlow::Continue(index))
    }

    /// Accepts an unrecognized host where the syntax allows one.
    fn other_host(
        &mut self,
        input_start: usize,
        index: usize,
        mut end: usize,
        length: usize,
    ) -> Result<usize, AuthorityException> {
        if self.output.flags & HOST_TYPE_MASK == 0 {
            self.output.flags &= !HAS_USER_INFO;
            if self.allows(syntax::ALLOW_ANY_OTHER_HOST) {
                end = index;
                while end < length && !matches!(self.units[end], 47 | 63 | 35) {
                    end += 1;
                }
                self.output.flags |= BASIC_HOST;
                if self.unicode() {
                    self.normalize_append(input_start, end, false, AuthorityError::BadHostName)?;
                }
            } else if self.allows(syntax::V1_UNKNOWN_URI) {
                let mut dot_found = false;
                let other_start = index;
                end = index;
                while end < length {
                    if dot_found && matches!(self.units[end], 47 | 63 | 35) {
                        break;
                    }
                    if end < index + 2 && self.units[end] == 46 {
                        dot_found = true;
                    } else {
                        self.output.error = Some(AuthorityError::BadHostName);
                        self.output.flags |= UNKNOWN_HOST;
                        return Ok(index);
                    }
                    end += 1;
                }
                self.output.flags |= BASIC_HOST;
                if self.unicode()
                    && !self.normalize_append(other_start, end, false, AuthorityError::BadFormat)?
                {
                    return Ok(index);
                }
            } else if self.allows(syntax::MUST_HAVE_AUTHORITY | syntax::MAIL_TO_LIKE_URI) {
                self.output.error = Some(AuthorityError::BadHostName);
                self.output.flags |= UNKNOWN_HOST;
                return Ok(index);
            }
        }
        Ok(end)
    }
}
