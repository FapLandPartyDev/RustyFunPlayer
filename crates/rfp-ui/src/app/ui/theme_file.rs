//! `rustyfunplayer/theme.json`: theme values another program supplies, such
//! as the Stylix integration of the NixOS and Home Manager modules. The file
//! overrides the saved theme without being saved itself, and a changed file
//! recolors the running application, so `home-manager switch` applies a new
//! Stylix theme at once.

use std::path::{Path, PathBuf};

use gpui::{App, Global, Task};
use notify::{RecommendedWatcher, RecursiveMode, Watcher};

use super::style::{Interface, ThemeOverlay};

const RELATIVE_PATH: &str = "rustyfunplayer/theme.json";

/// Candidate files, the user's configuration first.
fn candidates() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    // Home Manager writes the theme beside the settings on macOS.
    #[cfg(target_os = "macos")]
    if let Some(home) = std::env::var_os("HOME") {
        paths.push(
            PathBuf::from(home).join("Library/Application Support/RustyFunPlayer/theme.json"),
        );
    }
    let home = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")));
    if let Some(home) = home {
        paths.push(home.join(RELATIVE_PATH));
    }
    let system = std::env::var_os("XDG_CONFIG_DIRS")
        .filter(|dirs| !dirs.is_empty())
        .unwrap_or_else(|| "/etc/xdg".into());
    paths.extend(
        std::env::split_paths(&system)
            .filter(|directory| directory.is_absolute())
            .map(|directory| directory.join(RELATIVE_PATH)),
    );
    paths
}

fn read(path: &Path) -> Option<ThemeOverlay> {
    let text = std::fs::read_to_string(path).ok()?;
    match serde_json::from_str(&text) {
        Ok(overlay) => Some(overlay),
        Err(error) => {
            log::warn!("Ignoring {}: {error}", path.display());
            None
        }
    }
}

/// The first readable theme file.
pub(crate) fn load() -> Option<(PathBuf, ThemeOverlay)> {
    candidates()
        .into_iter()
        .find_map(|path| read(&path).map(|overlay| (path, overlay)))
}

struct ThemeWatcher {
    _watcher: RecommendedWatcher,
    _task: Task<()>,
}

impl Global for ThemeWatcher {}

/// Applies a changed theme file to the interface and every window.
fn reload(cx: &mut App) {
    let overlay = load();
    let interface = Interface::get(cx);
    if interface.overlay == overlay {
        return;
    }
    if let Some((path, _)) = &overlay {
        log::info!("Applying theme from {}", path.display());
    }
    let settings = interface.settings.clone();
    cx.set_global(Interface::new(settings, overlay));
    let classic = super::theme::Palette::get(cx).saved;
    super::theme::apply_theme(classic, cx);
    cx.refresh_windows();
}

/// Watches the theme file's directories for the rest of the run.
pub(crate) fn watch(cx: &mut App) {
    let (send, mut receive) = tokio::sync::mpsc::unbounded_channel();
    let mut watcher =
        match notify::recommended_watcher(move |result: notify::Result<notify::Event>| {
            if result.is_ok() {
                let _ = send.send(());
            }
        }) {
            Ok(watcher) => watcher,
            Err(error) => {
                log::warn!("Cannot watch the theme file: {error}");
                return;
            }
        };
    let mut watched = Vec::new();
    for path in candidates() {
        if let Some(directory) = path.parent()
            && directory.is_dir()
            && !watched.contains(&directory.to_path_buf())
            && watcher
                .watch(directory, RecursiveMode::NonRecursive)
                .is_ok()
        {
            watched.push(directory.to_path_buf());
        }
    }
    let task = cx.spawn(async move |cx| {
        while receive.recv().await.is_some() {
            // One write produces several events.
            while receive.try_recv().is_ok() {}
            cx.update(reload);
        }
    });
    cx.set_global(ThemeWatcher {
        _watcher: watcher,
        _task: task,
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_files_are_ignored() -> std::io::Result<()> {
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("theme.json");
        std::fs::write(&path, r##"{ "seed": "#0061a4" }"##)?;
        let overlay = read(&path);
        assert!(overlay.as_ref().is_some_and(ThemeOverlay::colors_managed));
        std::fs::write(&path, r#"{ "seed": "blue" }"#)?;
        assert_eq!(read(&path), None);
        assert_eq!(read(&directory.path().join("missing.json")), None);
        Ok(())
    }
}
