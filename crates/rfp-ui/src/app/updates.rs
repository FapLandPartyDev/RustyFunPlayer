//! The startup check for a newer release and the prompt that offers it.
//!
//! Releases come from the GitHub repository named by `RFP_UPDATE_REPOSITORY`,
//! read when the application starts and otherwise baked in at build time.
//! A build without one never checks.
//!
//! Running as an AppImage, a build with the release signing key baked in
//! from `RFP_UPDATE_PUBLIC_KEY` installs the new release itself: it replaces
//! the AppImage file and starts it again once this process has saved its
//! settings. Other builds open the release page.

use std::{
    path::PathBuf,
    sync::{Mutex, PoisonError},
    time::Duration,
};

use gpui::{Context, Task, Window, div, prelude::*, px};
use gpui_component::{WindowExt, button::Button, dialog::DialogFooter, progress::Progress};
use rfp_adapters::update::{
    AppImagePackage, InstallProgress, Release, UpdateChannel, UpdateSource, install, public_key,
    tag_version,
};
use serde::{Deserialize, Serialize};
use tokio::sync::watch;
use tokio_util::task::AbortOnDropHandle;

use super::{Player, widgets::modal::Modal};
use crate::i18n::tr;

const REPOSITORY_VARIABLE: &str = "RFP_UPDATE_REPOSITORY";
/// Longer release notes are cut; the release page has them in full.
const MAX_NOTES: usize = 2_000;
/// How often the progress dialog redraws while an update downloads.
const PROGRESS_INTERVAL: Duration = Duration::from_millis(100);

/// The AppImage to start once this process has saved its settings and ends.
static RELAUNCH: Mutex<Option<PathBuf>> = Mutex::new(None);

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default)]
pub(super) struct UpdateSettings {
    /// Look for a newer release once when the application starts.
    pub check_on_startup: bool,
    pub channel: UpdateChannel,
    /// A release version the user chose not to be offered again.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skipped_version: Option<String>,
}

impl Default for UpdateSettings {
    fn default() -> Self {
        Self {
            check_on_startup: true,
            channel: UpdateChannel::Stable,
            skipped_version: None,
        }
    }
}

/// An update being installed over the running AppImage.
#[derive(Default)]
pub(super) enum Installation {
    #[default]
    Idle,
    Running {
        version: String,
        progress: InstallProgress,
        _task: Task<()>,
    },
}

impl std::fmt::Debug for Installation {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Idle => formatter.write_str("Idle"),
            Self::Running {
                version, progress, ..
            } => formatter
                .debug_struct("Running")
                .field("version", version)
                .field("progress", progress)
                .finish_non_exhaustive(),
        }
    }
}

/// The repository releases are checked on, if this build has one.
fn source() -> Option<UpdateSource> {
    let repository = std::env::var(REPOSITORY_VARIABLE)
        .ok()
        .or_else(|| option_env!("RFP_UPDATE_REPOSITORY").map(str::to_owned))
        .filter(|repository| !repository.trim().is_empty())?;
    UpdateSource::parse(&repository)
        .inspect_err(|error| log::warn!("Ignoring {REPOSITORY_VARIABLE}={repository:?}: {error}"))
        .ok()
}

/// Whether this build can check for updates at all.
pub(super) fn available() -> bool {
    source().is_some()
}

/// A fresh release check for Doctor, independent of startup and skipped releases.
pub(super) async fn doctor_check(channel: UpdateChannel) -> super::compatibility::Check {
    use super::compatibility::{Check, State, Step};

    let tr = tr();
    let title = tr.msg_compat_update_title();
    let Some(source) = source() else {
        return Check::new(title, tr.msg_compat_update_unavailable(), State::Idle);
    };
    let Some(current) = tag_version(env!("CARGO_PKG_VERSION")) else {
        return Check::new(
            title,
            tr.msg_compat_update_invalid_version(),
            State::Limited,
        );
    };
    match source.newer_release(&current, channel).await {
        Ok(Some(release)) => Check::new(
            title,
            tr.msg_compat_update_newer(current.to_string(), release.version.to_string()),
            State::Limited,
        )
        .steps([
            Step::Text(tr.msg_compat_update_upgrade()),
            Step::Command(release.url),
        ]),
        Ok(None) => Check::new(
            title,
            tr.msg_compat_update_current(current.to_string()),
            State::Ready,
        ),
        Err(error) => {
            log::warn!("Doctor release check failed: {error}");
            Check::new(title, tr.msg_compat_update_failed(), State::Limited)
        }
    }
}

/// The running AppImage file, as its runtime reports it.
fn running_appimage() -> Option<PathBuf> {
    let path = PathBuf::from(std::env::var_os("APPIMAGE")?);
    (path.is_absolute() && path.is_file()).then_some(path)
}

/// What installing `release` here needs, if this build can install it.
fn installable(release: &Release) -> Option<(AppImagePackage, PathBuf)> {
    let key = option_env!("RFP_UPDATE_PUBLIC_KEY").filter(|key| !key.trim().is_empty())?;
    if public_key(key).is_none() {
        log::warn!("Ignoring the invalid RFP_UPDATE_PUBLIC_KEY of this build");
        return None;
    }
    let target = running_appimage()?;
    let package = AppImagePackage::for_release(release, std::env::consts::ARCH);
    if package.is_none() {
        log::info!(
            "Release {} has no signed AppImage for this machine",
            release.version
        );
    }
    Some((package?, target))
}

/// The AppImage an installed update asked to start after this process.
pub fn take_relaunch() -> Option<PathBuf> {
    RELAUNCH
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take()
}

fn megabytes(bytes: u64) -> String {
    let tr = tr();
    tr.msg_unit_megabytes(tr.number(bytes as f64 / 1_000_000.0, 1))
}

/// The progress dialog's line and bar value, out of 100.
fn describe(progress: InstallProgress) -> (String, Option<f32>) {
    let share = |done: u64, total: u64| (total > 0).then(|| 100.0 * done as f32 / total as f32);
    let tr = tr();
    match progress {
        InstallProgress::Starting => (tr.msg_update_checking_release(), None),
        InstallProgress::Reusing { done, total } => (tr.msg_update_reusing(), share(done, total)),
        InstallProgress::Downloading { done, total } if total > 0 => (
            tr.msg_update_downloading_of(megabytes(done), megabytes(total)),
            share(done, total),
        ),
        InstallProgress::Downloading { done, .. } => {
            (tr.msg_update_downloading(megabytes(done)), None)
        }
        InstallProgress::Verifying => (tr.msg_update_verifying(), None),
    }
}

impl Player {
    pub(super) fn check_for_updates(&mut self, window: &Window, cx: &mut Context<Self>) {
        if !self.updates.check_on_startup {
            return;
        }
        let Some(source) = source() else {
            return;
        };
        let Some(current) = tag_version(env!("CARGO_PKG_VERSION")) else {
            return;
        };
        let channel = self.updates.channel;
        log::info!(
            "Checking {} for {} releases newer than {current}",
            source.repository(),
            channel.label().to_lowercase()
        );
        let task = self
            .runtime
            .spawn(async move { source.newer_release(&current, channel).await });
        cx.spawn_in(window, async move |this, cx| {
            let release = match task.await {
                Ok(Ok(Some(release))) => release,
                Ok(Ok(None)) => {
                    log::info!("No newer release is available");
                    return;
                }
                // A failed check is not worth interrupting the user for.
                Ok(Err(error)) => {
                    log::warn!("Update check failed: {error}");
                    return;
                }
                Err(error) => {
                    log::warn!("Update check stopped: {error}");
                    return;
                }
            };
            let _ = Self::update_desktop(&this, cx, |player, window, cx| {
                player.offer_update(release, window, cx);
            });
        })
        .detach();
    }

    fn offer_update(&mut self, release: Release, window: &mut Window, cx: &mut Context<Self>) {
        let version = release.version.to_string();
        if self.updates.skipped_version.as_deref() == Some(version.as_str()) {
            log::info!("Release {version} is available but skipped");
            return;
        }
        log::info!("Release {version} is available at {}", release.url);
        let installable = installable(&release);
        let player = cx.entity().downgrade();
        let prerelease = release.prerelease;
        let published = release.published_at;
        let notes = release.notes.as_deref().map(|notes| {
            let mut notes = notes.trim().replace("\r\n", "\n");
            if let Some((cut, _)) = notes.char_indices().nth(MAX_NOTES) {
                notes.truncate(cut);
                notes.push('…');
            }
            notes
        });
        let heading = match &release.name {
            Some(name) if *name != release.tag => format!("{name}\n"),
            _ => String::new(),
        };
        let current = env!("CARGO_PKG_VERSION");
        let url = release.url;
        window.open_alert_modal(cx, move |dialog, _, _| {
            let tr = tr();
            let title = if prerelease {
                tr.msg_update_available_prerelease(&version)
            } else {
                tr.msg_update_available(&version)
            };
            let running = if installable.is_some() {
                tr.msg_update_running_install(current)
            } else {
                tr.msg_update_running_download(current)
            };
            let published = published.map(|at| tr.msg_update_published(tr.date(at)));
            let player = player.clone();
            let version = version.clone();
            let skip = {
                let player = player.clone();
                let version = version.clone();
                move |_: &gpui::ClickEvent, window: &mut Window, cx: &mut gpui::App| {
                    let _ = player.update(cx, |player, _| {
                        player.updates.skipped_version = Some(version.clone());
                    });
                    window.close_dialog(cx);
                }
            };
            let page = {
                let url = url.clone();
                move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut gpui::App| cx.open_url(&url)
            };
            let dialog = dialog
                .centered()
                .width(px(480.0))
                .title(title)
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(10.0))
                        .child(format!("{heading}{running}"))
                        .when_some(published, |body, published| {
                            body.child(
                                div()
                                    .id("update-published")
                                    .text_size(px(12.0))
                                    .opacity(0.8)
                                    .child(published),
                            )
                        })
                        .when_some(notes.clone(), |body, notes| {
                            body.child(
                                div()
                                    .id("update-release-notes")
                                    .max_h(px(220.0))
                                    .overflow_y_scroll()
                                    .text_size(px(12.0))
                                    .opacity(0.8)
                                    .child(notes),
                            )
                        })
                        .child(
                            div()
                                .flex()
                                .gap(px(8.0))
                                .child(
                                    Button::new("skip-update")
                                        .label(tr.msg_update_skip())
                                        .on_click(skip),
                                )
                                .when(installable.is_some(), |row| {
                                    row.child(
                                        Button::new("update-release-page")
                                            .label(tr.msg_update_release_page())
                                            .on_click(page),
                                    )
                                }),
                        ),
                )
                .confirm()
                .ok_variant(Default::default())
                .cancel_text(tr.msg_update_later());
            match installable.clone() {
                Some((package, target)) => {
                    dialog
                        .ok_text(tr.msg_update_now())
                        .on_ok(move |_, window, cx| {
                            // Returning true would close the topmost dialog, which
                            // is the progress dialog by then; close this one first.
                            window.close_dialog(cx);
                            let (package, target) = (package.clone(), target.clone());
                            let _ = player.update(cx, |player, cx| {
                                player.install_update(package, target, window, cx);
                            });
                            false
                        })
                }
                None => {
                    let url = url.clone();
                    dialog
                        .ok_text(tr.msg_update_open_release_page())
                        .on_ok(move |_, _, cx| {
                            cx.open_url(&url);
                            true
                        })
                }
            }
        });
    }

    /// Installs `package` over `target` while a dialog shows the progress.
    fn install_update(
        &mut self,
        package: AppImagePackage,
        target: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if matches!(self.update_install, Installation::Running { .. }) {
            return;
        }
        let Some(key) = option_env!("RFP_UPDATE_PUBLIC_KEY").and_then(public_key) else {
            return;
        };
        let version = package.version.to_string();
        log::info!("Installing {} over {}", package.name, target.display());
        let (progress, mut watched) = watch::channel(InstallProgress::default());
        let installed = target.clone();
        // Dropping the dialog's task, as Cancel does, stops the download.
        let job = AbortOnDropHandle::new(
            self.runtime
                .spawn(async move { install(&package, &installed, &key, &progress).await }),
        );
        let shown = version.clone();
        let task = cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(PROGRESS_INTERVAL).await;
                if job.is_finished() {
                    break;
                }
                let progress = *watched.borrow_and_update();
                let updated = Self::update_desktop(&this, cx, |player, window, _| {
                    if let Installation::Running {
                        progress: shown, ..
                    } = &mut player.update_install
                    {
                        *shown = progress;
                    }
                    window.refresh();
                });
                if updated.is_none() {
                    return;
                }
            }
            let result = job.await;
            let _ = Self::update_desktop(&this, cx, |player, window, cx| {
                player.update_install = Installation::Idle;
                window.close_dialog(cx);
                match result {
                    Ok(Ok(())) => {
                        log::info!(
                            "Installed RustyFunPlayer {} over {}",
                            version,
                            target.display()
                        );
                        player.offer_restart(version, target, window, cx);
                    }
                    Ok(Err(error)) => {
                        log::warn!("Installing RustyFunPlayer {version} failed: {error}");
                        player.report_install_failure(&version, &error.to_string(), window, cx);
                    }
                    Err(error) => {
                        log::warn!("Installing RustyFunPlayer {version} stopped: {error}");
                        player.report_install_failure(&version, &error.to_string(), window, cx);
                    }
                }
            });
        });
        self.update_install = Installation::Running {
            version: shown,
            progress: InstallProgress::default(),
            _task: task,
        };
        self.open_install_progress(window, cx);
    }

    fn open_install_progress(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let player = cx.entity().downgrade();
        window.open_alert_modal(cx, move |dialog, _, cx| {
            let state = player
                .upgrade()
                .and_then(|player| match &player.read(cx).update_install {
                    Installation::Running {
                        version, progress, ..
                    } => Some((version.clone(), *progress)),
                    Installation::Idle => None,
                });
            let Some((version, progress)) = state else {
                return dialog.title(tr().msg_update_updating());
            };
            let (line, value) = describe(progress);
            let player = player.clone();
            dialog
                .centered()
                .width(px(420.0))
                .keyboard(false)
                .title(tr().msg_update_updating_to(&version))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(10.0))
                        .child(
                            Progress::new("update-progress")
                                .value(value.unwrap_or(0.0))
                                .loading(value.is_none())
                                .accessibility_label(line.clone()),
                        )
                        .child(div().id("update-progress-line").child(line)),
                )
                .footer(
                    DialogFooter::new().child(
                        Button::new("cancel-update")
                            .label(tr().msg_common_cancel())
                            .on_click(move |_, window, cx| {
                                let _ = player.update(cx, |player, _| {
                                    player.update_install = Installation::Idle;
                                });
                                window.close_dialog(cx);
                            }),
                    ),
                )
        });
    }

    fn offer_restart(
        &mut self,
        version: String,
        target: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.open_alert_modal(cx, move |dialog, _, _| {
            let target = target.clone();
            dialog
                .centered()
                .width(px(420.0))
                .title(tr().msg_update_installed(&version))
                .child(tr().msg_update_restart_hint())
                .confirm()
                .ok_text(tr().msg_update_restart_now())
                .ok_variant(Default::default())
                .cancel_text(tr().msg_update_later())
                .on_ok(move |_, window, cx| {
                    *RELAUNCH.lock().unwrap_or_else(PoisonError::into_inner) = Some(target.clone());
                    // Closing every window ends the application, which saves
                    // the settings before starting the new version. The
                    // dialog belongs to the main window, which is being
                    // updated here and so is closed directly.
                    let main_window = window.window_handle().window_id();
                    for other in cx.windows() {
                        if other.window_id() != main_window {
                            let _ = other.update(cx, |_, window, _| window.remove_window());
                        }
                    }
                    window.remove_window();
                    true
                })
        });
    }

    fn report_install_failure(
        &mut self,
        version: &str,
        error: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let version = version.to_owned();
        let error = error.to_owned();
        let url = source().map(|source| {
            format!(
                "https://github.com/{}/releases/tag/v{version}",
                source.repository()
            )
        });
        window.open_alert_modal(cx, move |dialog, _, _| {
            let tr = tr();
            let dialog = dialog
                .centered()
                .width(px(420.0))
                .title(tr.msg_update_not_installed(&version))
                .child(
                    div()
                        .id("update-failure")
                        .child(tr.msg_update_failure(&error)),
                );
            match url.clone() {
                Some(url) => dialog
                    .confirm()
                    .ok_text(tr.msg_update_open_release_page())
                    .ok_variant(Default::default())
                    .cancel_text(tr.msg_common_close())
                    .on_ok(move |_, _, cx| {
                        cx.open_url(&url);
                        true
                    }),
                None => dialog,
            }
        });
    }
}
