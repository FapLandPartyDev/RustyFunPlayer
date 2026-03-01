//! MPV source launch decisions, using a stand-in executable that never binds IPC.

#![cfg(unix)]

use std::{
    error::Error,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};

use rfp_adapters::sources::mpv::source::{MpvSource, SourceError};

/// A stand-in player that records each launch and then idles without IPC.
fn stand_in(directory: &Path) -> Result<MpvSource, Box<dyn Error>> {
    let executable = directory.join("mpv");
    std::fs::write(
        &executable,
        format!(
            "#!/bin/sh\necho \"$$\" >> '{}'\nexec sleep 30\n",
            launches(directory).display()
        ),
    )?;
    std::fs::set_permissions(&executable, std::fs::Permissions::from_mode(0o755))?;
    let mut source = MpvSource::default();
    source.executable = Some(executable);
    Ok(source)
}

fn launches(directory: &Path) -> PathBuf {
    directory.join("launches")
}

fn launched(directory: &Path) -> Vec<String> {
    std::fs::read_to_string(launches(directory))
        .unwrap_or_default()
        .lines()
        .map(str::to_owned)
        .collect()
}

/// Terminate stand-in players, including when an assertion unwinds.
struct Cleanup<'a>(&'a Path);

impl Drop for Cleanup<'_> {
    fn drop(&mut self) {
        for pid in launched(self.0) {
            let _ = std::process::Command::new("kill").arg(pid).status();
        }
    }
}

#[tokio::test]
async fn a_running_launch_without_ipc_is_not_started_again() -> Result<(), Box<dyn Error>> {
    let directory = tempfile::tempdir()?;
    let _cleanup = Cleanup(directory.path());
    let mut source = stand_in(directory.path())?;
    let endpoint = directory.path().join("mpv.sock");
    let first = source.connect(&endpoint, Default::default()).await;
    assert!(first.is_err());
    assert_eq!(launched(directory.path()).len(), 1);
    // Each scan attempt clones the configured source.
    let mut retry = source.clone();
    let second = retry.connect(&endpoint, Default::default()).await;
    assert!(matches!(second, Err(SourceError::LaunchPending(_))));
    assert_eq!(launched(directory.path()).len(), 1);
    Ok(())
}

#[tokio::test]
async fn a_missing_endpoint_directory_fails_without_launching() -> Result<(), Box<dyn Error>> {
    let directory = tempfile::tempdir()?;
    let _cleanup = Cleanup(directory.path());
    let mut source = stand_in(directory.path())?;
    let endpoint = directory.path().join("missing").join("mpv.sock");
    let result = source.connect(&endpoint, Default::default()).await;
    assert!(
        matches!(&result, Err(SourceError::MissingEndpointDirectory(path)) if *path == endpoint)
    );
    assert!(launched(directory.path()).is_empty());
    Ok(())
}

#[tokio::test]
async fn home_relative_endpoints_resolve_like_mpv() -> Result<(), Box<dyn Error>> {
    let Some(home) = std::env::var_os("HOME").filter(|home| !home.is_empty()) else {
        return Ok(());
    };
    let directory = tempfile::tempdir()?;
    let _cleanup = Cleanup(directory.path());
    let mut source = stand_in(directory.path())?;
    // A directory that does not exist under HOME proves the expansion without
    // creating anything there or starting a player for a literal ~ path.
    let missing = format!(".rfp-missing-{}", std::process::id());
    let endpoint = PathBuf::from(format!("~/{missing}/mpv.sock"));
    let result = source.connect(&endpoint, Default::default()).await;
    let expected = Path::new(&home).join(&missing).join("mpv.sock");
    assert!(
        matches!(&result, Err(SourceError::MissingEndpointDirectory(path)) if *path == expected)
    );
    assert!(matches!(
        source
            .connect(Path::new("~~/mpv.sock"), Default::default())
            .await,
        Err(SourceError::UnsupportedEndpoint(_))
    ));
    assert!(launched(directory.path()).is_empty());
    Ok(())
}
