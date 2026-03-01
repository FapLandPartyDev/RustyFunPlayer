//! URI properties consumed by MFP's media resource builder. Algorithms follow
//! dotnet/runtime v9.0.0 Uri.GetLocalPath / GetCanonicalPath (MIT).

use crate::{
    media::{builder::UriLocation, path::PathFlavor},
    text::ClrString,
};

use super::{
    ImplicitFile, authority,
    components::{Components, FIRST_SLASH_ABSENT, PATH_NOT_CANONICAL, SHOULD_COMPRESS},
    compression, dns, ipv4, ipv6, minimal, percent, syntax, unescape,
};

const HOST_NOT_CANONICAL: u64 = 4;
const ESCAPED_HOST_NOT_CANONICAL: u64 = 0x100;
const BACKSLASH_IN_PATH: u64 = 0x8000;
const LOOPBACK_HOST: u64 = 0x400000;
const NOT_DEFAULT_PORT: u64 = 0x800000;

/// Resolve the built-in RelativeOrAbsolute form used by the original builder.
/// Relative inputs and failed URI parses belong to the native-path fallback.
pub fn resolve(input: &ClrString, flavor: PathFlavor) -> Option<UriLocation> {
    let minimal = minimal::parse(input, flavor).ok()?;
    if matches!(minimal.scheme.implicit_file, Some(ImplicitFile::Unix))
        || (minimal.scheme.implicit_file == Some(ImplicitFile::Unc)
            && !input.utf16_units().take(2).eq([92, 92]))
    {
        return None;
    }
    let components = Components::parse(input, minimal).ok()?;
    let mut uri = ResourceUri {
        components,
        host: None,
    };
    let local_path = uri.local_path()?;
    if uri.components.minimal.parser_name() == "file" {
        Some(UriLocation::File(local_path))
    } else {
        Some(UriLocation::Url {
            scheme: uri.components.minimal.parser_name().into(),
            host: uri.host()?,
            port: uri.port(),
            local_path,
        })
    }
}

struct ResourceUri {
    components: Components,
    host: Option<ClrString>,
}

impl ResourceUri {
    fn has(&self, mask: u64) -> bool {
        self.components.minimal.flags & mask != 0
    }
    fn allows(&self, mask: u32) -> bool {
        self.components.minimal.syntax_flags & mask != 0
    }
    fn port(&self) -> i32 {
        if self.has(NOT_DEFAULT_PORT) {
            self.components.offsets.port
        } else {
            self.components.minimal.default_port()
        }
    }

    fn host(&mut self) -> Option<ClrString> {
        if let Some(host) = &self.host {
            return Some(host.clone());
        }
        let working = &self.components.minimal.working;
        let text: Vec<_> = working.utf16_units().collect();
        let offsets = self.components.offsets;
        let host_type = self.components.minimal.flags & authority::HOST_TYPE_MASK;
        let mut loopback = false;
        let mut scope_id = None;
        let host = match host_type {
            authority::DNS_HOST | authority::UNC_HOST => {
                dns::canonical_name(working, offsets.host..offsets.path, &mut loopback)?
            }
            authority::IPV4_HOST => {
                // ParseCanonicalName casts even the Invalid(-1) result to four
                // bytes. Canonical validation can admit a final invalid octal.
                let value = ipv4::noncanonical(&text[offsets.host..offsets.path], true)
                    .value
                    .unwrap_or(u32::MAX);
                let bytes = value.to_be_bytes();
                loopback = bytes[0] == 127;
                format!("{}.{}.{}.{}", bytes[0], bytes[1], bytes[2], bytes[3]).into()
            }
            authority::IPV6_HOST => {
                let address = ipv6::parse(&text, offsets.host, text.len()).ok()??;
                loopback = ipv6::is_loopback(&address.words);
                scope_id = address.scope_id;
                ipv6::canonical_name(&address.words).into()
            }
            authority::BASIC_HOST => {
                let host = if self.has(minimal::DOS_PATH) {
                    ClrString::empty()
                } else {
                    working.substring_utf16(offsets.host..offsets.path)?
                };
                loopback = host.utf16_len() == 0;
                host
            }
            authority::UNKNOWN_HOST => ClrString::empty(),
            _ => return None,
        };
        if loopback {
            self.components.minimal.flags |= LOOPBACK_HOST;
        }
        if host.utf16_len() != 0
            && host_type != authority::BASIC_HOST
            && !self.has(authority::CANONICAL_DNS_HOST)
            && (scope_id.is_some()
                || host.utf16_units().enumerate().any(|(index, unit)| {
                    offsets.host + index >= offsets.end || text[offsets.host + index] != unit
                }))
        {
            self.components.minimal.flags |= HOST_NOT_CANONICAL | ESCAPED_HOST_NOT_CANONICAL;
        }
        // With the built-in catalog, basic hosts are only empty, "." or "..";
        // arbitrary registry hosts require a registered custom parser policy.
        self.host = Some(host.clone());
        Some(host)
    }

    fn local_path(&mut self) -> Option<ClrString> {
        if self.has(authority::UNC_PATH | minimal::DOS_PATH) {
            return self.windows_local_path();
        }
        let offsets = self.components.offsets;
        if !self.has(PATH_NOT_CANONICAL | SHOULD_COMPRESS | FIRST_SLASH_ABSENT | BACKSLASH_IN_PATH)
        {
            return self
                .components
                .minimal
                .working
                .substring_utf16(offsets.path..offsets.query);
        }
        // RecreateParts creates the host even for a path-only request. Preserve
        // its failures, including offsets left by FileLike parser substitution.
        self.host()?;
        let working = &self.components.minimal.working;
        let text: Vec<_> = working.utf16_units().collect();
        let mut result = Vec::with_capacity(offsets.query - offsets.path + 1);
        if self.has(FIRST_SLASH_ABSENT) {
            result.push(47);
        }
        if offsets.path == offsets.query {
            return Some(ClrString::from_utf16(result));
        }
        let start = result.len();
        result.extend_from_slice(&text[offsets.path..offsets.query]);
        if self.has(SHOULD_COMPRESS) {
            if self.allows(syntax::UNESCAPE_DOTS_AND_SLASHES)
                && self.has(PATH_NOT_CANONICAL)
                && !self.has(authority::IMPLICIT_FILE)
            {
                unescape_separators(
                    &mut result,
                    start,
                    self.allows(syntax::CONVERT_PATH_SLASHES),
                );
            }
            let length =
                compression::compress(&mut result[start..], self.components.minimal.syntax_flags);
            result.truncate(start + length);
            if result[start] == 92 {
                result[start] = 47;
            }
        }
        if self.has(PATH_NOT_CANONICAL) && !self.has(authority::IMPLICIT_FILE) {
            let mut decoded = Vec::with_capacity(result.len());
            decoded.extend_from_slice(&result[..start]);
            unescape::all_into(result[start..].iter().copied(), &mut decoded);
            result = decoded;
        }
        Some(ClrString::from_utf16(result))
    }

    fn windows_local_path(&mut self) -> Option<ClrString> {
        let host = self.host()?;
        let offsets = self.components.offsets;
        let working = &self.components.minimal.working;
        let text: Vec<_> = working.utf16_units().collect();
        let dos = self.has(minimal::DOS_PATH);
        if !self.has(HOST_NOT_CANONICAL | PATH_NOT_CANONICAL | SHOULD_COMPRESS) {
            let start = if self.has(authority::UNC_PATH) {
                offsets.host.checked_sub(2)?
            } else {
                offsets.path
            };
            let value = if self.has(authority::IMPLICIT_FILE)
                && offsets.host == if dos { 0 } else { 2 }
                && offsets.query == offsets.end
            {
                working.clone()
            } else {
                let start = if dos && matches!(text.get(start), Some(47 | 92)) {
                    start + 1
                } else {
                    start
                };
                working.substring_utf16(start..offsets.query)?
            };
            let mut units: Vec<_> = value.utf16_units().collect();
            let mut changed = false;
            if dos && units.get(1) == Some(&124) {
                units[1] = 58;
                changed = true;
            }
            for unit in &mut units {
                if *unit == 47 {
                    *unit = 92;
                    changed = true;
                }
            }
            return Some(if changed {
                ClrString::from_utf16(units)
            } else {
                value
            });
        }
        let mut result = Vec::with_capacity(host.utf16_len() + 3 + offsets.fragment - offsets.path);
        let mut start = offsets.path;
        if self.has(authority::UNC_PATH) {
            result.extend([92, 92]);
            result.extend(host.utf16_units());
        } else if matches!(text.get(start), Some(47 | 92)) {
            start += 1;
        }
        let path_start = result.len();
        if self.has(PATH_NOT_CANONICAL) && !self.has(authority::IMPLICIT_FILE) {
            unescape::all_into(text[start..offsets.query].iter().copied(), &mut result);
        } else {
            result.extend_from_slice(&text[start..offsets.query]);
        }
        if result.get(1) == Some(&124) {
            result[1] = 58;
        }
        if self.has(SHOULD_COMPRESS) {
            let start = path_start + if dos { 2 } else { 0 };
            let length =
                compression::compress(&mut result[start..], self.components.minimal.syntax_flags);
            result.truncate(start + length);
        }
        for unit in &mut result {
            if *unit == 47 {
                *unit = 92;
            }
        }
        Some(ClrString::from_utf16(result))
    }
}

/// The original selectively decodes these ASCII bytes before path compression;
/// decoding every escape first would change whether encoded dots are removed.
fn unescape_separators(text: &mut Vec<u16>, start: usize, backslash: bool) {
    let mut read = start;
    let mut write = start;
    while read < text.len() {
        let decoded = (text[read] == 37 && read + 2 < text.len())
            .then(|| percent::decode(text[read + 1], text[read + 2]).map_or(0xffff, u16::from));
        // UnescapeOnly passes U+FFFF as its third requested character when
        // backslashes are preserved. DecodeHexChars also returns U+FFFF for an
        // invalid pair, so the original consumes that malformed triplet too.
        if let Some(value) = decoded {
            if matches!(value, 46 | 47) || value == if backslash { 92 } else { 0xffff } {
                text[write] = value;
                write += 1;
            } else {
                text.copy_within(read..read + 3, write);
                write += 3;
            }
            read += 3;
        } else {
            text[write] = text[read];
            read += 1;
            write += 1;
        }
    }
    text.truncate(write);
}
