//! Private Unix socket for the desktop process, with a standard MCP stdio client entry point.

use std::{
    fs::{self, DirBuilder, File, OpenOptions},
    io::{self, Write},
    os::unix::{
        fs::{DirBuilderExt, FileTypeExt, MetadataExt, OpenOptionsExt},
        net::{UnixListener as StdListener, UnixStream as StdStream},
    },
    path::{Path, PathBuf},
};

use futures_util::{SinkExt, StreamExt};
use rfp_adapters::storage::SettingsFile;
use sha2::{Digest, Sha256};
use tokio::{
    net::{UnixListener, UnixStream},
    sync::mpsc,
    task::JoinSet,
};
use tokio_util::{
    codec::{Framed, LinesCodec},
    sync::CancellationToken,
    task::AbortOnDropHandle,
};

use super::protocol::{Request, Session};

const MAX_CLIENTS: usize = 8;
const MAX_REQUEST_BYTES: usize = 1024 * 1024;

fn socket_path(profile: &SettingsFile) -> PathBuf {
    if let Some(runtime) = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
    {
        use std::os::unix::ffi::OsStrExt;
        let hash = Sha256::digest(profile.path().as_os_str().as_bytes());
        let profile_id = u64::from_ne_bytes(std::array::from_fn(|i| hash[i]));
        return runtime
            .join("rustyfunplayer")
            .join(format!("{profile_id:016x}.sock"));
    }
    profile.path().with_file_name("mcp").join("control.sock")
}

fn private_directory(path: &Path) -> io::Result<()> {
    let directory = path
        .parent()
        .ok_or_else(|| io::Error::other("Missing socket directory"))?;
    if let Some(parent) = directory.parent() {
        fs::create_dir_all(parent)?;
    }
    match DirBuilder::new().mode(0o700).create(directory) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
        Err(error) => return Err(error),
    }
    let metadata = fs::symlink_metadata(directory)?;
    if !metadata.is_dir()
        || metadata.uid() != rustix::process::geteuid().as_raw()
        || metadata.mode() & 0o077 != 0
    {
        return Err(io::Error::other(format!(
            "MCP directory must be private and owned by this user: {}",
            directory.display()
        )));
    }
    Ok(())
}

pub(super) struct Server {
    socket: PathBuf,
    _lock: File,
    _task: AbortOnDropHandle<()>,
    cancel: CancellationToken,
}

impl Server {
    pub fn start(
        profile: &SettingsFile,
        runtime: &tokio::runtime::Handle,
        requests: mpsc::Sender<Request>,
    ) -> io::Result<Self> {
        let socket = socket_path(profile);
        private_directory(&socket)?;
        let lock = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .custom_flags(rustix::fs::OFlags::NOFOLLOW.bits() as i32)
            .open(socket.with_extension("lock"))?;
        lock.try_lock()
            .map_err(|error| io::Error::other(format!("MCP socket lock: {error}")))?;
        match fs::symlink_metadata(&socket) {
            Ok(metadata) if metadata.file_type().is_socket() => fs::remove_file(&socket)?,
            Ok(_) => {
                return Err(io::Error::other(
                    "MCP socket path is occupied by another file",
                ));
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        let listener = StdListener::bind(&socket)?;
        let listener = (|| {
            listener.set_nonblocking(true)?;
            let _runtime = runtime.enter();
            UnixListener::from_std(listener)
        })();
        let listener = listener.inspect_err(|_| {
            let _ = fs::remove_file(&socket);
        })?;
        let cancel = CancellationToken::new();
        let task = runtime.spawn(serve(listener, requests, cancel.clone()));
        Ok(Self {
            socket,
            _lock: lock,
            _task: AbortOnDropHandle::new(task),
            cancel,
        })
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.cancel.cancel();
        if let Err(error) = fs::remove_file(&self.socket)
            && error.kind() != io::ErrorKind::NotFound
        {
            log::warn!(
                "Cannot remove MCP socket {}: {error}",
                self.socket.display()
            );
        }
    }
}

async fn serve(listener: UnixListener, requests: mpsc::Sender<Request>, cancel: CancellationToken) {
    let mut clients = JoinSet::new();
    loop {
        tokio::select! {
            _ = cancel.cancelled() => return,
            Some(_) = clients.join_next() => {},
            stream = listener.accept(), if clients.len() < MAX_CLIENTS => {
                let (stream, _) = match stream {
                    Ok(stream) => stream,
                    Err(error) => {
                        log::warn!("Cannot accept MCP client: {error}");
                        tokio::time::sleep(std::time::Duration::from_millis(250)).await;
                        continue;
                    }
                };
                let uid = rustix::process::geteuid().as_raw();
                if stream.peer_cred().is_ok_and(|peer| peer.uid() == uid) {
                    clients.spawn(client(stream, requests.clone(), cancel.clone()));
                }
            }
        }
    }
}

async fn client(stream: UnixStream, requests: mpsc::Sender<Request>, cancel: CancellationToken) {
    let mut io = Framed::new(stream, LinesCodec::new_with_max_length(MAX_REQUEST_BYTES));
    let mut session = Session::default();
    while let Some(Ok(line)) = io.next().await {
        let response = session.handle(&line, &requests, &cancel).await;
        if let Some(response) = response
            && io.send(response.to_string()).await.is_err()
        {
            break;
        }
    }
}

#[cfg(target_os = "linux")]
fn peer_uid(stream: &StdStream) -> io::Result<u32> {
    Ok(rustix::net::sockopt::socket_peercred(stream)?.uid.as_raw())
}

#[cfg(target_os = "macos")]
#[allow(unsafe_code, reason = "getpeereid is a C function")]
fn peer_uid(stream: &StdStream) -> io::Result<u32> {
    use std::os::fd::AsRawFd;
    let (mut uid, mut gid) = (0, 0);
    // SAFETY: the descriptor is the open socket; both out-pointers are valid.
    if unsafe { libc::getpeereid(stream.as_raw_fd(), &raw mut uid, &raw mut gid) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(uid)
}

pub(crate) fn bridge(profile: &SettingsFile) -> io::Result<()> {
    let socket = socket_path(profile);
    let mut stream = StdStream::connect(&socket).map_err(|error| {
        io::Error::new(error.kind(), format!(
            "Cannot connect to RustyFunPlayer MCP at {}. Start RustyFunPlayer and enable MCP in Settings. {error}",
            socket.display()
        ))
    })?;
    if peer_uid(&stream)? != rustix::process::geteuid().as_raw() {
        return Err(io::Error::other("MCP server is owned by another user"));
    }
    let mut input = stream.try_clone()?;
    // The main thread exits as soon as the desktop disconnects, even with stdin still open.
    std::thread::Builder::new()
        .name("mcp-stdin".into())
        .spawn(move || {
            let _ = io::copy(&mut io::stdin().lock(), &mut input);
            let _ = input.shutdown(std::net::Shutdown::Write);
        })?;
    let mut output = io::stdout().lock();
    // Flush each chunk. A client normally waits for a reply before sending more input.
    let mut bytes = [0; 8192];
    loop {
        use io::Read as _;
        let count = stream.read(&mut bytes)?;
        if count == 0 {
            return Ok(());
        }
        output.write_all(&bytes[..count])?;
        output.flush()?;
    }
}
