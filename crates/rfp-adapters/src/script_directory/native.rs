//! Preserve native directory type information; std hides DT_UNKNOWN on Unix.

use std::{
    ffi::{OsStr, OsString},
    io,
    path::Path,
};

#[cfg(unix)]
pub(super) type Entry = rustix::fs::DirEntry;
#[cfg(not(unix))]
pub(super) type Entry = std::fs::DirEntry;

#[cfg(unix)]
#[derive(Debug)]
pub(super) struct Reader(rustix::fs::Dir);
#[cfg(not(unix))]
pub(super) type Reader = std::fs::ReadDir;

pub(super) fn open(path: &Path) -> io::Result<Reader> {
    #[cfg(unix)]
    {
        use rustix::fs::{Dir, Mode, OFlags, open};
        let fd = open(
            path,
            OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC | OFlags::NONBLOCK,
            Mode::empty(),
        )
        .map_err(unix_error)?;
        Ok(Reader(Dir::new(fd).map_err(unix_error)?))
    }
    #[cfg(not(unix))]
    std::fs::read_dir(path)
}

#[cfg(unix)]
impl Iterator for Reader {
    type Item = io::Result<Entry>;
    fn next(&mut self) -> Option<Self::Item> {
        loop {
            let entry = match self.0.next()? {
                Ok(entry) => entry,
                Err(error) => return Some(Err(unix_error(error))),
            };
            if !matches!(entry.file_name().to_bytes(), b"." | b"..") {
                return Some(Ok(entry));
            }
        }
    }
}

#[cfg(unix)]
fn unix_error(error: rustix::io::Errno) -> io::Error {
    let native: io::Error = error.into();
    // .NET's Unix IsAccessError also classifies EBADF as inaccessible.
    // Preserve its diagnostic while applying the same enumeration policy.
    if error == rustix::io::Errno::BADF {
        io::Error::new(io::ErrorKind::PermissionDenied, native)
    } else {
        native
    }
}

pub(super) fn name(entry: &Entry) -> OsString {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStringExt;
        OsString::from_vec(entry.file_name().to_bytes().to_vec())
    }
    #[cfg(not(unix))]
    entry.file_name()
}

pub(super) fn skipped(entry: &Entry, name: &OsStr) -> io::Result<bool> {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        let _ = name;
        Ok(entry.metadata()?.file_attributes() & 0x6 != 0)
    }
    #[cfg(not(windows))]
    {
        let _ = entry;
        Ok(name.as_encoded_bytes().first() == Some(&b'.'))
    }
}

pub(super) fn is_directory(entry: &Entry, directory: &Path, name: &OsStr) -> io::Result<bool> {
    #[cfg(unix)]
    {
        use rustix::fs::FileType;
        Ok(match entry.file_type() {
            FileType::Directory => true,
            FileType::Symlink | FileType::Unknown => {
                // The original status fallback reencodes its managed path.
                super::native_path(&super::text(&directory.join(name)))
                    .is_some_and(|path| std::fs::metadata(path).is_ok_and(|info| info.is_dir()))
            }
            _ => false,
        })
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        let _ = (directory, name);
        Ok(entry.metadata()?.file_attributes() & 0x10 != 0)
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (directory, name);
        Ok(entry.metadata()?.is_dir())
    }
}

/// A desktop library search never descends through a linked or reparse directory.
pub(super) fn is_link(entry: &Entry, directory: &Path, name: &OsStr) -> io::Result<bool> {
    #[cfg(unix)]
    {
        use rustix::fs::FileType;
        match entry.file_type() {
            FileType::Symlink => Ok(true),
            FileType::Unknown => {
                std::fs::symlink_metadata(directory.join(name)).map(|info| info.is_symlink())
            }
            _ => Ok(false),
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        let _ = (directory, name);
        Ok(entry.metadata()?.file_attributes() & 0x400 != 0)
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (directory, name);
        Ok(entry.file_type()?.is_symlink())
    }
}
