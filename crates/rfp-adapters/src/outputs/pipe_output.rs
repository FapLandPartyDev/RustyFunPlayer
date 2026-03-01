//! The write-only client end of a local, .NET-compatible named pipe.

use std::{io, io::Write, time::Duration};

#[cfg(windows)]
use std::{fs::File, os::windows::io::AsRawHandle, ptr};
#[cfg(unix)]
use std::{net::Shutdown, os::unix::net::UnixStream, path::PathBuf};
#[cfg(windows)]
use windows_sys::Win32::{
    Foundation::ERROR_PIPE_BUSY,
    System::Pipes::{PIPE_NOWAIT, SetNamedPipeHandleState},
};

const CONNECT_TIMEOUT: Duration = Duration::from_millis(500);
const CONNECT_RETRY_INTERVAL: Duration = Duration::from_millis(20);

#[derive(Debug)]
pub struct PipeOutputConnection {
    #[cfg(unix)]
    stream: UnixStream,
    #[cfg(windows)]
    stream: File,
}

pub fn validate_name(name: &str) -> io::Result<()> {
    if name.trim().is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Pipe name cannot be empty",
        ));
    }
    if name.contains('\0') || name.eq_ignore_ascii_case("anonymous") {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Invalid named pipe",
        ));
    }
    #[cfg(unix)]
    if name.ends_with('/') || (!name.starts_with('/') && name.contains('/')) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Enter a pipe name or an absolute Unix socket path",
        ));
    }
    #[cfg(windows)]
    if name.contains(['/', '\\']) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Enter a local pipe name",
        ));
    }
    Ok(())
}

impl PipeOutputConnection {
    pub async fn connect(name: String) -> io::Result<Self> {
        validate_name(&name)?;
        #[cfg(unix)]
        let path = if name.starts_with('/') {
            PathBuf::from(&name)
        } else {
            // .NET NamedPipeServerStream uses this name under Path.GetTempPath.
            let temporary = std::env::var_os("TMPDIR")
                .filter(|path| !path.is_empty())
                .map_or_else(|| PathBuf::from("/tmp"), PathBuf::from);
            temporary.join(format!("CoreFxPipe_{name}"))
        };
        #[cfg(windows)]
        let path = format!(r"\\.\pipe\{name}");
        let connect = async {
            loop {
                match Self::open(&path).await {
                    Err(error) if retryable(&error) => {
                        tokio::time::sleep(CONNECT_RETRY_INTERVAL).await
                    }
                    result => return result,
                }
            }
        };
        tokio::time::timeout(CONNECT_TIMEOUT, connect)
            .await
            .map_err(|_| {
                io::Error::new(
                    io::ErrorKind::TimedOut,
                    format!("Pipe \"{name}\" did not accept a connection"),
                )
            })?
    }

    #[cfg(unix)]
    async fn open(path: &std::path::Path) -> io::Result<Self> {
        let stream = tokio::net::UnixStream::connect(path).await?.into_std()?;
        stream.shutdown(Shutdown::Read)?;
        Ok(Self { stream })
    }

    #[cfg(windows)]
    async fn open(path: &str) -> io::Result<Self> {
        // Local named pipe open returns immediately for busy or absent servers.
        let stream = std::fs::OpenOptions::new().write(true).open(path)?;
        // Use byte write counts from the kernel so an accepted frame has
        // actually been written. A full pipe returns immediately.
        // SAFETY: stream owns the open pipe handle for this call and the mode pointer is valid.
        #[allow(
            unsafe_code,
            reason = "the Win32 pipe mode has no standard library setter"
        )]
        let changed = unsafe {
            SetNamedPipeHandleState(
                stream.as_raw_handle(),
                &PIPE_NOWAIT,
                ptr::null(),
                ptr::null(),
            )
        };
        if changed == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Self { stream })
    }

    pub(crate) fn check_peer(&self) -> io::Result<()> {
        #[cfg(unix)]
        {
            use rustix::event::{PollFd, PollFlags, Timespec, poll};

            // The server can shut its write half as soon as it accepts the
            // client. Only hangup or a socket error ends this write-only session.
            // macOS reports hangup only for a requested filter; OUT matches
            // Linux, where HUP needs no request. IN would flag a half close.
            let mut fds = [PollFd::new(&self.stream, PollFlags::OUT)];
            let timeout = Timespec {
                tv_sec: 0,
                tv_nsec: 0,
            };
            match poll(&mut fds, Some(&timeout)) {
                Ok(_) if fds[0].revents().intersects(PollFlags::HUP | PollFlags::ERR) => {
                    return Err(io::Error::new(
                        io::ErrorKind::BrokenPipe,
                        "Output pipe peer closed",
                    ));
                }
                Ok(_) | Err(rustix::io::Errno::INTR) => {}
                Err(error) => return Err(error.into()),
            }
        }
        Ok(())
    }

    pub(crate) fn try_write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let written = self.stream.write(bytes)?;
        #[cfg(windows)]
        if written == 0 && !bytes.is_empty() {
            return Err(io::ErrorKind::WouldBlock.into());
        }
        Ok(written)
    }
}

fn retryable(error: &io::Error) -> bool {
    #[cfg(windows)]
    if error.raw_os_error() == Some(ERROR_PIPE_BUSY as i32) {
        return true;
    }
    matches!(
        error.kind(),
        io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused | io::ErrorKind::WouldBlock
    )
}
