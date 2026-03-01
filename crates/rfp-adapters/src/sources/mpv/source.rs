//! Native process launch for the MPV media source. Disconnect owns the IPC
//! session, while the launched player retains its independent lifetime.

use std::{
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use rfp_core::{number::culture::NumberSymbols, text::ClrString};
use tokio::{
    process::{Child, Command},
    time::{Instant, timeout},
};

use crate::sources::media::MediaEvents;

use super::{MpvError, MpvSession, REQUEST_TIMEOUT, connect};

mod arguments;

#[derive(Clone, Debug)]
pub struct MpvSource {
    pub executable: Option<PathBuf>,
    pub arguments: ClrString,
    pub auto_connect: bool,
    // Cloned connection attempts read the current UI toggle at timeout, rather
    // than taking a stale launch decision when the attempt starts.
    auto_start: Arc<AtomicBool>,
    // The player this source started that has not yet served its endpoint.
    // Attempts share it so a slow start is never launched a second time.
    launched: Arc<Mutex<Option<Child>>>,
}

impl Default for MpvSource {
    fn default() -> Self {
        Self {
            executable: None,
            arguments: ClrString::from("--keep-open --pause"),
            auto_connect: false,
            auto_start: Arc::new(AtomicBool::new(true)),
            launched: Arc::default(),
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum SourceError {
    #[error("Could not find mpv executable. Set its path in the MPV settings or install mpv.")]
    MissingExecutable,
    #[error("Could not start mpv: {0}")]
    Launch(std::io::Error),
    #[error(
        "The mpv IPC endpoint {0:?} uses an mpv-specific ~~ prefix. Enter an absolute path or one starting with ~/."
    )]
    UnsupportedEndpoint(PathBuf),
    #[error("Could not expand the mpv IPC endpoint {0:?} because HOME is not set.")]
    MissingHome(PathBuf),
    #[error("The directory for the mpv IPC endpoint {0:?} does not exist.")]
    MissingEndpointDirectory(PathBuf),
    #[error("mpv was started but has not created its IPC endpoint {0:?} yet.")]
    LaunchPending(PathBuf),
    #[error(transparent)]
    Ipc(#[from] MpvError),
}

impl MpvSource {
    pub fn auto_start(&self) -> bool {
        self.auto_start.load(Ordering::Acquire)
    }

    pub fn set_auto_start(&self, enabled: bool) {
        self.auto_start.store(enabled, Ordering::Release);
    }

    pub async fn connect(
        &mut self,
        endpoint: &Path,
        symbols: NumberSymbols,
    ) -> Result<(MpvSession, MediaEvents), SourceError> {
        // The original validates the executable even when attaching to an
        // already running player. Preserve that order and the discovered path.
        let configured = self.executable.clone();
        let (executable, exists) = tokio::task::spawn_blocking(move || {
            let configured = configured.and_then(|path| full_executable_path(&path));
            if configured.as_deref().is_some_and(is_file) {
                return (configured, true);
            }
            match discover_executable() {
                Some(path) => (Some(path), true),
                None => (configured, false),
            }
        })
        .await
        .map_err(MpvError::Worker)?;
        self.executable = executable;
        if !exists {
            return Err(SourceError::MissingExecutable);
        }
        let executable = self
            .executable
            .as_ref()
            .ok_or(SourceError::MissingExecutable)?;
        // mpv expands ~/ itself. Connect to the same absolute path it binds,
        // or every attempt misses the socket and starts another player.
        let endpoint = resolve_endpoint(endpoint)?;
        // A socket cannot be bound in a missing directory, so starting mpv
        // would only produce a player that never serves its endpoint.
        #[cfg(unix)]
        if let Some(directory) = endpoint
            .parent()
            .filter(|path| !path.as_os_str().is_empty())
            .map(Path::to_path_buf)
            && !tokio::task::spawn_blocking(move || directory.is_dir())
                .await
                .map_err(MpvError::Worker)?
        {
            return Err(SourceError::MissingEndpointDirectory(endpoint));
        }
        let mut stream = match timeout(Duration::from_millis(500), connect(&endpoint)).await {
            Ok(result) => result.map_err(MpvError::Io)?,
            Err(_) if !self.auto_start() => return Err(MpvError::Timeout.into()),
            Err(_) => {
                let started = self.launch(executable, &endpoint)?;
                match timeout(Duration::from_millis(2000), connect(&endpoint)).await {
                    Ok(result) => result.map_err(MpvError::Io)?,
                    Err(_) if started => return Err(MpvError::Timeout.into()),
                    Err(_) => return Err(SourceError::LaunchPending(endpoint)),
                }
            }
        };
        // The endpoint exists now, so a later attempt may start a new player.
        self.launched
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        MpvSession::from_ordered_stream(&mut stream, Instant::now() + REQUEST_TIMEOUT).await?;
        Ok(MpvSession::ordered_session(stream, symbols))
    }
}

impl MpvSource {
    /// Start mpv unless a player from an earlier attempt is still running
    /// without its endpoint. Returns whether a new process was started.
    fn launch(&self, executable: &Path, endpoint: &Path) -> Result<bool, SourceError> {
        let mut launched = self.launched.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(child) = launched.as_mut()
            && matches!(child.try_wait(), Ok(None))
        {
            return Ok(false);
        }
        let mut command = Command::new(executable);
        // Windows GUI launches select this mode automatically. Unix
        // command-line launches otherwise exit immediately without media.
        #[cfg(unix)]
        command.arg("--player-operation-mode=pseudo-gui");
        command.arg(ipc_argument(endpoint));
        configure_arguments(&mut command, &self.arguments);
        // Tokio reaps the process without terminating it when this handle is
        // dropped. Never tie the player's life to IPC.
        *launched = Some(command.spawn().map_err(SourceError::Launch)?);
        Ok(true)
    }
}

#[cfg(unix)]
fn resolve_endpoint(endpoint: &Path) -> Result<PathBuf, SourceError> {
    expand_endpoint(endpoint, std::env::var_os("HOME").as_deref())
}

#[cfg(windows)]
fn resolve_endpoint(endpoint: &Path) -> Result<PathBuf, SourceError> {
    Ok(endpoint.to_path_buf())
}

/// Apply mpv's own ~/ expansion. Its ~~/ forms name mpv's configuration
/// directories, which this process cannot resolve, so they are rejected.
#[cfg(unix)]
fn expand_endpoint(
    endpoint: &Path,
    home: Option<&std::ffi::OsStr>,
) -> Result<PathBuf, SourceError> {
    use std::os::unix::ffi::OsStrExt;
    let bytes = endpoint.as_os_str().as_bytes();
    if bytes.starts_with(b"~~") && bytes.contains(&b'/') {
        return Err(SourceError::UnsupportedEndpoint(endpoint.to_path_buf()));
    }
    let Some(rest) = bytes.strip_prefix(b"~/") else {
        return Ok(endpoint.to_path_buf());
    };
    let home = home
        .filter(|home| !home.is_empty())
        .ok_or_else(|| SourceError::MissingHome(endpoint.to_path_buf()))?;
    Ok(Path::new(home).join(std::ffi::OsStr::from_bytes(rest)))
}

fn ipc_argument(endpoint: &Path) -> std::ffi::OsString {
    let mut argument = std::ffi::OsString::from("--input-ipc-server=");
    argument.push(endpoint);
    argument
}

#[cfg(unix)]
fn configure_arguments(command: &mut Command, text: &ClrString) {
    command.args(arguments::parse(text).into_iter().map(|argument| {
        // Parse UTF-16 before native argv marshalling: unpaired surrogates
        // become replacement characters, and each C string stops at NUL.
        let mut native = argument.to_utf8_lossy().into_owned();
        if let Some(end) = native.find('\0') {
            native.truncate(end);
        }
        native
    }));
}

#[cfg(windows)]
fn configure_arguments(command: &mut Command, text: &ClrString) {
    use std::os::windows::ffi::OsStringExt;
    command.raw_arg(std::ffi::OsString::from_wide(
        &text
            .utf16_units()
            .take_while(|unit| *unit != 0)
            .collect::<Vec<_>>(),
    ));
}

#[cfg(windows)]
fn is_file(path: &Path) -> bool {
    crate::sources::media::file_exists(&path_text(path))
}

#[cfg(unix)]
fn is_file(path: &Path) -> bool {
    // FileInfo.Refresh trims the final separator for lstat, but uses the
    // original FullName for a symlink target stat. File.Exists differs here.
    use std::os::unix::ffi::OsStrExt;
    let bytes = path.as_os_str().as_bytes();
    let trimmed = if bytes.len() > 1 {
        bytes.strip_suffix(b"/").unwrap_or(bytes)
    } else {
        bytes
    };
    let trimmed = Path::new(std::ffi::OsStr::from_bytes(trimmed));
    std::fs::symlink_metadata(trimmed).is_ok_and(|metadata| {
        if metadata.is_symlink() {
            !std::fs::metadata(path).is_ok_and(|target| target.is_dir())
        } else {
            !metadata.is_dir()
        }
    })
}

fn full_executable_path(path: &Path) -> Option<PathBuf> {
    let full = crate::sources::media::native_path(&path_text(path))?;
    #[cfg(unix)]
    let full = {
        let mut full = full;
        if path_text(path).utf16_units().last() == Some(47) && full != Path::new("/") {
            // Preserve FileInfo.FullName. Validation may accept a trailing slash
            // on a file, while Process.Start must still fail for that same path.
            full.as_mut_os_string().push("/");
        }
        full
    };
    Some(full)
}

#[cfg(unix)]
fn path_text(path: &Path) -> ClrString {
    ClrString::from(path.to_string_lossy().as_ref())
}

#[cfg(windows)]
fn path_text(path: &Path) -> ClrString {
    use std::os::windows::ffi::OsStrExt;
    ClrString::from_utf16(path.as_os_str().encode_wide().collect::<Vec<u16>>())
}

fn discover_executable() -> Option<PathBuf> {
    let name = if cfg!(windows) { "mpv.exe" } else { "mpv" };
    if let Some(directory) = std::env::current_exe()
        .ok()
        .and_then(|path| path.parent().map(Path::to_path_buf))
    {
        for path in [
            directory.join(name),
            directory.join("Bin").join(name),
            directory.join("Bin/mpv").join(name),
        ] {
            if is_file(&path) {
                return full_executable_path(&path);
            }
        }
    }
    // Nix supplies mpv through the application wrapper's PATH. Windows keeps
    // the original local executable search instead of consulting the shell.
    #[cfg(unix)]
    if let Some(path) = std::env::var_os("PATH") {
        for directory in std::env::split_paths(&path) {
            let candidate = directory.join(name);
            if is_file(&candidate) {
                return full_executable_path(&candidate);
            }
        }
    }
    None
}

#[cfg(all(test, unix))]
mod tests {
    use std::ffi::OsStr;

    use super::*;

    #[test]
    fn endpoints_follow_mpv_home_expansion() {
        let home = Some(OsStr::new("/home/user"));
        assert_eq!(
            expand_endpoint(Path::new("~/mpv.sock"), home).ok(),
            Some(PathBuf::from("/home/user/mpv.sock"))
        );
        for literal in ["/run/mpv.sock", "mpv.sock", "~", "~user/mpv.sock", "a/~/b"] {
            assert_eq!(
                expand_endpoint(Path::new(literal), home).ok(),
                Some(PathBuf::from(literal))
            );
        }
        for unsupported in ["~~/mpv.sock", "~~home/mpv.sock", "~~desktop/mpv.sock"] {
            assert!(matches!(
                expand_endpoint(Path::new(unsupported), home),
                Err(SourceError::UnsupportedEndpoint(_))
            ));
        }
        assert!(matches!(
            expand_endpoint(Path::new("~/mpv.sock"), None),
            Err(SourceError::MissingHome(_))
        ));
    }
}
