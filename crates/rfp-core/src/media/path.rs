//! Native path operations used by the original media-resource builder.
//!
//! Path rules follow dotnet/runtime v9.0.0 System.IO.Path (MIT). Keep URI
//! interpretation separate: Windows separators are ordinary filename text on Unix.

use crate::text::ClrString;

const SLASH: u16 = b'/' as u16;
const BACKSLASH: u16 = b'\\' as u16;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PathFlavor {
    Unix,
    Windows,
}

impl PathFlavor {
    pub const fn native() -> Self {
        if cfg!(windows) {
            Self::Windows
        } else {
            Self::Unix
        }
    }

    pub fn is_separator(self, unit: u16) -> bool {
        unit == SLASH || (self == Self::Windows && unit == BACKSLASH)
    }

    pub fn root_len(self, path: &[u16]) -> usize {
        if self == Self::Unix {
            return usize::from(path.first() == Some(&SLASH));
        }
        let device = self.is_device(path);
        let device_unc = device
            && path.len() >= 8
            && path[4..7] == [b'U' as u16, b'N' as u16, b'C' as u16]
            && self.is_separator(path[7]);
        if (!device || device_unc) && path.first().is_some_and(|&unit| self.is_separator(unit)) {
            if device_unc || path.get(1).is_some_and(|&unit| self.is_separator(unit)) {
                let mut index = if device_unc { 8 } else { 2 };
                let mut remaining = 2;
                while index < path.len() {
                    if self.is_separator(path[index]) {
                        remaining -= 1;
                        if remaining == 0 {
                            break;
                        }
                    }
                    index += 1;
                }
                return index;
            }
            return 1;
        }
        if device {
            let mut index = 4;
            while index < path.len() && !self.is_separator(path[index]) {
                index += 1;
            }
            return index + usize::from(index < path.len() && index > 4);
        }
        if path.len() >= 2 && path[1] == b':' as u16 && is_drive(path[0]) {
            return 2 + usize::from(path.get(2).is_some_and(|&unit| self.is_separator(unit)));
        }
        0
    }

    pub fn file_name(self, path: &[u16]) -> &[u16] {
        let root = self.root_len(path);
        let after_separator = path
            .iter()
            .rposition(|&unit| self.is_separator(unit))
            .map_or(0, |index| index + 1);
        &path[root.max(after_separator)..]
    }

    /// Path.GetDirectoryName(span): trim separators before the final component
    /// without normalizing separators inside the returned directory span.
    pub fn directory_name(self, path: &[u16]) -> &[u16] {
        let root = self.root_len(path);
        if path.len() <= root {
            return &path[..0];
        }
        let mut end = path.len();
        while end > root {
            end -= 1;
            if self.is_separator(path[end]) {
                break;
            }
        }
        while end > root && self.is_separator(path[end - 1]) {
            end -= 1;
        }
        &path[..end]
    }

    pub fn is_fully_qualified(self, path: &[u16]) -> bool {
        if self == Self::Unix {
            return path.first() == Some(&SLASH);
        }
        if path.len() < 2 {
            return false;
        }
        if self.is_separator(path[0]) {
            return path[1] == b'?' as u16 || self.is_separator(path[1]);
        }
        path.len() >= 3 && path[1] == b':' as u16 && is_drive(path[0]) && self.is_separator(path[2])
    }

    pub fn join(self, left: &[u16], right: &[u16]) -> Vec<u16> {
        let needs_separator = !left.is_empty()
            && !right.is_empty()
            && !self.is_separator(left[left.len() - 1])
            && !self.is_separator(right[0]);
        let mut result =
            Vec::with_capacity(left.len() + right.len() + usize::from(needs_separator));
        result.extend_from_slice(left);
        if needs_separator {
            result.push(if self == Self::Windows {
                BACKSLASH
            } else {
                SLASH
            });
        }
        result.extend_from_slice(right);
        result
    }

    fn is_device(self, path: &[u16]) -> bool {
        path.len() >= 4
            && ((path[0] == BACKSLASH
                && matches!(path[1], BACKSLASH | 63)
                && path[2] == 63
                && path[3] == BACKSLASH)
                || (self.is_separator(path[0])
                    && self.is_separator(path[1])
                    && matches!(path[2], 46 | 63)
                    && self.is_separator(path[3])))
    }
}

fn is_drive(unit: u16) -> bool {
    (b'a' as u16..=b'z' as u16).contains(&(unit | 0x20))
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FileLocation {
    pub source: ClrString,
    pub name: ClrString,
}

/// Original TryParsePath, after URI handling has either failed or supplied a
/// LocalPath. The caller supplies File.Exists; this core never performs I/O.
pub fn parse_file_path(
    path: &ClrString,
    flavor: PathFlavor,
    current_directory: &ClrString,
    file_exists: impl FnMut(&ClrString) -> bool,
) -> Option<FileLocation> {
    parse_file_path_with_directory(
        path,
        flavor,
        || Ok::<_, std::convert::Infallible>(current_directory.clone()),
        file_exists,
    )
    .unwrap_or_else(|never| match never {})
}

/// Environment.CurrentDirectory is read only after a valid relative filename
/// reaches the native branch. An inaccessible CWD cannot break absolute input.
pub fn parse_file_path_with_directory<E>(
    path: &ClrString,
    flavor: PathFlavor,
    mut current_directory: impl FnMut() -> Result<ClrString, E>,
    mut file_exists: impl FnMut(&ClrString) -> bool,
) -> Result<Option<FileLocation>, E> {
    let input = path;
    let mut path: Vec<_> = path.utf16_units().collect();
    let name = flavor.file_name(&path);
    if is_blank(name) {
        return Ok(None);
    }
    let name_len = name.len();
    let name = if name_len == path.len() {
        input.clone()
    } else {
        ClrString::from_utf16(name)
    };
    if !flavor.is_fully_qualified(&path) {
        let directory: Vec<_> = current_directory()?.utf16_units().collect();
        let absolute = flavor.join(&directory, &path);
        if file_exists(&ClrString::from_utf16(absolute.as_slice())) {
            path = absolute;
        }
    }
    path.truncate(path.len() - name_len);
    // GetPathRoot(string) normalizes '/' to '\\' on Windows before the original
    // equality check; GetPathRoot(span), used in GetFileName, does not.
    let equals_root = flavor.root_len(&path) == path.len()
        && (flavor == PathFlavor::Unix
            || !path.iter().enumerate().any(|(index, &unit)| {
                unit == SLASH
                    || (index > 0 && unit == BACKSLASH && path.get(index + 1) == Some(&BACKSLASH))
            }));
    if path.last().is_some_and(|&unit| flavor.is_separator(unit)) && !equals_root {
        while path
            .last()
            .is_some_and(|&unit| matches!(unit, SLASH | BACKSLASH))
        {
            path.pop();
        }
    }
    Ok(Some(FileLocation {
        source: ClrString::from_utf16(path),
        name,
    }))
}

pub(super) fn is_blank(text: &[u16]) -> bool {
    text.iter()
        .all(|&unit| char::from_u32(u32::from(unit)).is_some_and(char::is_whitespace))
}
