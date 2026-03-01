//! Stages of the .NET 9 System.Uri component parser (dotnet/runtime, MIT).
//!
//! Scheme recognition is only the first stage. It does not validate authority,
//! dispatch RelativeOrAbsolute, or construct a LocalPath.

use super::path::PathFlavor;
use crate::text::ClrString;

crate::oracle_modules! {
    authority,
    canonical,
    components,
    compression,
    dns,
    ipv4,
    ipv6,
    minimal,
    syntax,
    unc,
}
pub mod iri;
mod percent;
pub mod resource;
pub mod unescape;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ImplicitFile {
    Dos,
    Unc,
    Unix,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SchemeStart {
    pub name: String,
    pub default_port: i32,
    pub syntax_flags: u32,
    /// UTF-16 offset used by the next parsing stage.
    pub position: usize,
    pub implicit_file: Option<ImplicitFile>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
#[error("URI scheme recognition failed: {self:?}")]
pub enum SchemeError {
    EmptyUriString,
    SizeLimit,
    BadFormat,
    BadScheme,
    MustRootedPath,
    SchemeLimit,
}

/// Port of Uri.ParseScheme / ParseSchemeCheckImplicitFile with zero initial
/// flags and the default built-in parser registry. Offsets count UTF-16 units.
pub fn parse_scheme(path: &ClrString, flavor: PathFlavor) -> Result<SchemeStart, SchemeError> {
    let units: Vec<_> = path.utf16_units().collect();
    if units.is_empty() {
        return Err(SchemeError::EmptyUriString);
    }
    if units.len() >= 0xfff0 {
        return Err(SchemeError::SizeLimit);
    }
    let make = |name: &str, position, implicit_file| {
        let (default_port, syntax_flags) =
            syntax::catalog(name, implicit_file == Some(ImplicitFile::Unix));
        SchemeStart {
            name: name.to_owned(),
            default_port,
            syntax_flags,
            position,
            implicit_file,
        }
    };
    for scheme in ["https:", "http:"] {
        if units.len() >= scheme.len()
            && units[..scheme.len()]
                .iter()
                .zip(scheme.bytes())
                .all(|(&unit, expected)| {
                    unit <= 0x7f && (unit as u8).eq_ignore_ascii_case(&expected)
                })
        {
            return Ok(make(&scheme[..scheme.len() - 1], scheme.len(), None));
        }
    }
    let mut start = 0;
    while units
        .get(start)
        .is_some_and(|&unit| matches!(unit, 9 | 10 | 13 | 32))
    {
        start += 1;
    }
    let remaining = &units[start..];
    if flavor == PathFlavor::Unix
        && remaining.first() == Some(&(b'/' as u16))
        && !remaining.get(1).is_some_and(|&unit| is_slash(unit))
    {
        return Ok(make("file", start, Some(ImplicitFile::Unix)));
    }
    let colon = remaining.iter().position(|&unit| unit == b':' as u16);
    if remaining.len() < 3 || colon == Some(0) {
        return Err(SchemeError::BadFormat);
    }
    if matches!(remaining[1], 58 | 124) {
        if is_letter(remaining[0]) {
            if is_slash(remaining[2]) {
                return Ok(make("file", start, Some(ImplicitFile::Dos)));
            }
            return Err(SchemeError::MustRootedPath);
        }
        return Err(if remaining[1] == b':' as u16 {
            SchemeError::BadScheme
        } else {
            SchemeError::BadFormat
        });
    }
    if is_slash(remaining[0]) {
        if !is_slash(remaining[1]) {
            return Err(SchemeError::BadFormat);
        }
        start += 2;
        while units.get(start).is_some_and(|&unit| is_slash(unit)) {
            start += 1;
        }
        return Ok(make("file", start, Some(ImplicitFile::Unc)));
    }
    let colon = colon.ok_or(SchemeError::BadFormat)?;
    let scheme = &remaining[..colon];
    if !is_letter(scheme[0])
        || scheme.iter().any(|&unit| {
            !is_letter(unit)
                && !(b'0' as u16..=b'9' as u16).contains(&unit)
                && !matches!(unit, 43 | 45 | 46)
        })
    {
        return Err(SchemeError::BadScheme);
    }
    if scheme.len() > 1024 {
        return Err(SchemeError::SchemeLimit);
    }
    let name: String = scheme
        .iter()
        .map(|&unit| char::from((unit as u8).to_ascii_lowercase()))
        .collect();
    let (default_port, syntax_flags) = syntax::catalog(&name, false);
    Ok(SchemeStart {
        default_port,
        syntax_flags,
        name,
        position: start + colon + 1,
        implicit_file: None,
    })
}

fn is_letter(unit: u16) -> bool {
    (b'a' as u16..=b'z' as u16).contains(&(unit | 0x20))
}
fn is_slash(unit: u16) -> bool {
    matches!(unit, 47 | 92)
}
