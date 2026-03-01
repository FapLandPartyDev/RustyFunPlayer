//! Credential-store access that cannot hold up the desktop.
//!
//! A native vault can wait on an OS unlock prompt. Every load and save runs on
//! a detached OS thread, so it never blocks GPUI or the async runtime, never
//! keeps the process alive after shutdown and never delays stopping motion.
//! Callers wait for the result with their own deadline and error texts.

use std::{
    fmt::{self, Write},
    io,
    path::Path,
    thread,
    time::{Duration, Instant},
};

use rfp_adapters::storage::credentials::CredentialSlot;
use sha2::{Digest, Sha256};
use tokio::{runtime::Runtime, sync::oneshot};

/// Deadline for one credential-store operation.
pub(super) const CREDENTIAL_TIMEOUT: Duration = Duration::from_secs(10);

/// Why a detached operation produced no result.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Interrupted {
    /// The thread ended without sending a result.
    Stopped,
    /// The deadline passed first.
    TimedOut,
}

/// The pending result of an operation on a detached thread.
pub(super) struct Detached<T> {
    result: oneshot::Receiver<T>,
    started: Instant,
}

impl<T: Send + 'static> Detached<T> {
    /// Starts `operation` on a new thread named `name`.
    pub(super) fn spawn(
        name: &str,
        operation: impl FnOnce() -> T + Send + 'static,
    ) -> io::Result<Self> {
        let (sender, result) = oneshot::channel();
        thread::Builder::new().name(name.into()).spawn(move || {
            let _ = sender.send(operation());
        })?;
        Ok(Self {
            result,
            started: Instant::now(),
        })
    }

    /// Waits without a deadline on any executor.
    pub(super) async fn finish(self) -> Result<T, Interrupted> {
        self.result.await.map_err(|_| Interrupted::Stopped)
    }

    /// Waits until `timeout` after the operation started. Requires a Tokio
    /// runtime.
    pub(super) async fn within(self, timeout: Duration) -> Result<T, Interrupted> {
        let deadline = tokio::time::Instant::from_std(self.started + timeout);
        tokio::time::timeout_at(deadline, self.result)
            .await
            .map_err(|_| Interrupted::TimedOut)?
            .map_err(|_| Interrupted::Stopped)
    }

    /// Blocks the calling thread until `timeout` after the operation started.
    /// The caller must not be running inside `runtime`.
    fn wait(self, runtime: &Runtime, timeout: Duration) -> Result<T, Interrupted> {
        runtime.block_on(self.within(timeout))
    }
}

/// A credential that is saved, or deleted when empty, at shutdown.
pub(super) struct PasswordUpdate {
    slot: CredentialSlot,
    password: String,
}

/// A started [`PasswordUpdate`]. Concurrent writes share their deadlines.
pub(super) struct PendingPassword(Result<Detached<Result<bool, String>>, String>);

impl PendingPassword {
    /// Whether a non-empty credential was stored.
    pub(super) fn finish(self, runtime: &Runtime) -> Result<bool, String> {
        self.0?
            .wait(runtime, CREDENTIAL_TIMEOUT)
            .map_err(|error| match error {
                // The texts of the earlier standard-channel implementation.
                Interrupted::TimedOut => "timed out waiting on channel".to_owned(),
                Interrupted::Stopped => "channel is empty and sending half is closed".to_owned(),
            })?
    }
}

impl fmt::Debug for PasswordUpdate {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("PasswordUpdate")
            .field("slot", &self.slot)
            .finish_non_exhaustive()
    }
}

impl PasswordUpdate {
    pub(super) fn new(slot: CredentialSlot, password: String) -> Self {
        Self { slot, password }
    }

    pub(super) fn start(self) -> PendingPassword {
        PendingPassword(
            Detached::spawn("media-credential-save", move || {
                self.slot
                    .save(&self.password)
                    .map(|()| !self.password.is_empty())
                    .map_err(|error| error.to_string())
            })
            .map_err(|error| error.to_string()),
        )
    }
}

/// The vault entry of a credential owned by `profile` for `endpoint`.
pub(super) fn credential_slot(kind: &str, profile: &Path, endpoint: &str) -> CredentialSlot {
    let mut account = Sha256::new();
    account.update(profile.as_os_str().as_encoded_bytes());
    account.update([0]);
    account.update(endpoint.as_bytes());
    let mut name = format!("{kind}:");
    for byte in account.finalize() {
        let _ = write!(name, "{byte:02x}");
    }
    CredentialSlot::new(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detached_results_and_failures_are_distinguished() -> io::Result<()> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()?;
        let done = Detached::spawn("credential-test", || 7)?;
        assert_eq!(done.wait(&runtime, CREDENTIAL_TIMEOUT), Ok(7));
        let stopped = Detached::<()>::spawn("credential-test", || panic!("stopped"))?;
        assert_eq!(
            stopped.wait(&runtime, CREDENTIAL_TIMEOUT),
            Err(Interrupted::Stopped)
        );
        let (release, blocked) = std::sync::mpsc::channel::<()>();
        let slow = Detached::spawn("credential-test", move || blocked.recv().is_ok())?;
        assert_eq!(
            slow.wait(&runtime, Duration::from_millis(20)),
            Err(Interrupted::TimedOut)
        );
        drop(release);
        Ok(())
    }

    #[test]
    fn concurrent_waits_share_one_deadline() -> io::Result<()> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()?;
        let (release, blocked) = std::sync::mpsc::channel::<()>();
        let blocked = std::sync::Arc::new(std::sync::Mutex::new(blocked));
        let slow = || {
            let blocked = blocked.clone();
            Detached::spawn("credential-test", move || {
                blocked.lock().map(|blocked| blocked.recv().is_ok()).ok()
            })
        };
        let pending = [slow()?, slow()?, slow()?];
        let timeout = Duration::from_millis(200);
        let started = Instant::now();
        for write in pending {
            assert_eq!(write.wait(&runtime, timeout), Err(Interrupted::TimedOut));
        }
        // Sequential waits would take three timeouts.
        assert!(started.elapsed() < timeout * 2, "{:?}", started.elapsed());
        drop(release);
        Ok(())
    }
}
