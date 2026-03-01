//! In-place path compression from dotnet/runtime v9.0.0 Uri.Compress (MIT).

use super::syntax::{CANONICALIZE_AS_FILE_PATH, CONVERT_PATH_SLASHES};

/// Compress only the supplied path region and return its new length. Escaping,
/// secured DOS/share prefixes and URI dispatch belong to the calling stage.
pub fn compress(path: &mut [u16], syntax_flags: u32) -> usize {
    if syntax_flags & CONVERT_PATH_SLASHES != 0 {
        for unit in path.iter_mut() {
            if *unit == 92 {
                *unit = 47;
            }
        }
    }
    let mut length = path.len();
    let mut slashes = 0;
    let mut last_slash = 0;
    let mut dots = 0;
    let mut remove_segments = 0;
    let mut index = length;
    while index != 0 {
        index -= 1;
        let unit = path[index];
        if unit == 47 {
            slashes += 1;
        } else {
            if slashes > 1 {
                last_slash = index + 1;
            }
            slashes = 0;
        }
        if unit == 46 {
            dots += 1;
            continue;
        }
        if dots != 0 {
            if unit == 47
                && dots <= 2
                && (last_slash == index + dots + 1
                    || (last_slash == 0 && index + dots + 1 == length))
            {
                let after = index + 1 + dots + usize::from(last_slash != 0);
                path.copy_within(after..length, index + 1);
                length -= after - index - 1;
                last_slash = index;
                if dots == 2 {
                    remove_segments += 1;
                }
                dots = 0;
                continue;
            }
            dots = 0;
        }
        if unit == 47 {
            if remove_segments != 0 {
                remove_segments -= 1;
                path.copy_within(last_slash + 1..length, index + 1);
                length -= last_slash - index;
            }
            last_slash = index;
        }
    }
    if length != 0 && syntax_flags & CANONICALIZE_AS_FILE_PATH != 0 && slashes <= 1 {
        if remove_segments != 0 && path[0] != 47 {
            last_slash += 1;
            path.copy_within(last_slash..length, 0);
            return length - last_slash;
        }
        if dots != 0 && (last_slash == dots || (last_slash == 0 && dots == length)) {
            dots += usize::from(last_slash != 0);
            path.copy_within(dots..length, 0);
            return length - dots;
        }
    }
    length
}
