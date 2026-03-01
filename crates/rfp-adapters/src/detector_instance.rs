//! The one game detector each user runs. The detector holds a per-user lock
//! while it runs, and the app checks for that lock before starting another.
//! Linux holds an abstract socket name, which needs no file; macOS has no
//! abstract sockets and locks a file in the user's private temporary folder.

use std::io;

/// Holds the lock until dropped.
#[derive(Debug)]
pub struct Instance {
    #[cfg(target_os = "linux")]
    _socket: std::os::unix::net::UnixListener,
    #[cfg(not(target_os = "linux"))]
    _file: std::fs::File,
}

/// Takes the lock under `name`, or returns `None` while another process of
/// this user holds it.
pub fn claim(name: &str) -> io::Result<Option<Instance>> {
    match lock(name) {
        Ok(instance) => Ok(Some(instance)),
        Err(error) if error.kind() == io::ErrorKind::AddrInUse => Ok(None),
        Err(error) => Err(error),
    }
}

/// Whether some process of this user holds the lock under `name`.
pub fn held(name: &str) -> bool {
    !matches!(claim(name), Ok(Some(_)))
}

/// The name the game detector locks.
pub fn detector_name() -> String {
    format!(
        "rustyfunplayer-detect-{}",
        rustix::process::getuid().as_raw()
    )
}

/// The user's private temporary folder, which survives until restart. It is
/// asked from the system rather than read from TMPDIR, because launchd starts
/// agents such as the detector without TMPDIR, and they would fall back to
/// the shared /tmp that the app does not use.
#[cfg(target_os = "macos")]
#[allow(unsafe_code, reason = "confstr is a C function")]
pub fn private_temp_dir() -> std::path::PathBuf {
    use std::os::unix::ffi::OsStrExt;
    let mut buffer = [0_u8; 1024];
    // SAFETY: the buffer is valid for its whole length, which is passed.
    let length = unsafe {
        libc::confstr(
            libc::_CS_DARWIN_USER_TEMP_DIR,
            buffer.as_mut_ptr().cast(),
            buffer.len(),
        )
    };
    if length > 1 && length <= buffer.len() {
        let path = std::ffi::OsStr::from_bytes(&buffer[..length - 1]);
        return std::path::PathBuf::from(path);
    }
    std::env::temp_dir()
}

#[cfg(target_os = "linux")]
fn lock(name: &str) -> io::Result<Instance> {
    use std::os::{
        linux::net::SocketAddrExt,
        unix::net::{SocketAddr, UnixListener},
    };
    Ok(Instance {
        _socket: UnixListener::bind_addr(&SocketAddr::from_abstract_name(name)?)?,
    })
}

#[cfg(not(target_os = "linux"))]
fn lock(name: &str) -> io::Result<Instance> {
    use std::os::unix::fs::OpenOptionsExt;
    let path = private_temp_dir().join(format!("{name}.lock"));
    let file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .open(path)?;
    rustix::fs::flock(&file, rustix::fs::FlockOperation::NonBlockingLockExclusive)
        .map_err(|_| io::Error::from(io::ErrorKind::AddrInUse))?;
    Ok(Instance { _file: file })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_claim_waits_for_the_first_to_end() -> io::Result<()> {
        let name = format!("rfp-instance-test-{}", std::process::id());
        let first = claim(&name)?;
        assert!(first.is_some());
        assert!(held(&name));
        assert!(claim(&name)?.is_none());
        drop(first);
        // A child that another test forks at this moment holds a copy of
        // the lock until it executes its program, so allow it a moment.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        while held(&name) && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(!held(&name));
        Ok(())
    }
}
