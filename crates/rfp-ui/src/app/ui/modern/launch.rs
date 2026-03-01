//! Starting a source's app from the Source page: the way each app is usually
//! started, the user's own command in its place, and connecting the source
//! as soon as the app answers.

use std::{
    collections::HashMap,
    sync::{Mutex, OnceLock, PoisonError},
    time::{Duration, Instant},
};

use gpui::{Context, Window};
use rfp_adapters::{
    app_launch,
    sources::{edi::steam::Steam, ofs::state},
};

use crate::app::{
    Connection, Player,
    settings::{SourceId, SourceKind},
};
use crate::i18n::tr;

/// How often a started app is tried, and how long it may take to answer.
const RETRY: Duration = Duration::from_millis(1500);
const TIMEOUT: Duration = Duration::from_secs(60);
/// Whirligig's app on Steam, where it is sold.
const WHIRLIGIG_STEAM_APP: u32 = 451_650;
/// The VLC options that turn on the web interface the VLC source talks to.
const VLC_WEB_INTERFACE: &str = "--extraintf=http --http-host=%host% --http-port=%port%";
const VLC_PASSWORD: &str = " --http-password=%password%";

/// What launching a source does before connecting it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) enum Launch {
    /// Runs a shell command.
    Command(String),
    /// Opens a page, such as a server's web app, with its default handler.
    Page(String),
}

/// A source started from the Source page, until it connects.
#[derive(Debug)]
pub(in crate::app) struct Launching {
    pub source: SourceId,
    id: u64,
    command: String,
    /// The first connection tried whether the app already runs.
    attempted: bool,
    spawned: bool,
    started: Instant,
}

/// Whether a source of `kind` connects to a separate app that a command can
/// start. MPV and the browser source start their own program, EDI games have
/// their own launch settings, and the internal player is built in.
pub(super) const fn has_launch_command(kind: SourceKind) -> bool {
    matches!(
        kind,
        SourceKind::Ofs
            | SourceKind::FapLand
            | SourceKind::Ive
            | SourceKind::Vlc
            | SourceKind::Mpc
            | SourceKind::Whirligig
            | SourceKind::DeoVr
            | SourceKind::HereSphere
            | SourceKind::Emby
            | SourceKind::Jellyfin
            | SourceKind::Plex
    )
}

fn defaults() -> std::sync::MutexGuard<'static, HashMap<SourceKind, Option<Launch>>> {
    static DEFAULTS: OnceLock<Mutex<HashMap<SourceKind, Option<Launch>>>> = OnceLock::new();
    DEFAULTS
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

/// The usual way to start the app of `kind`, with placeholders, found once
/// and again after [`forget_defaults`].
pub(super) fn default_launch(kind: SourceKind) -> Option<Launch> {
    defaults()
        .entry(kind)
        .or_insert_with(|| find_default(kind))
        .clone()
}

/// Looks for the apps again, such as one installed meanwhile.
pub(super) fn forget_defaults() {
    defaults().clear();
}

fn find_default(kind: SourceKind) -> Option<Launch> {
    use app_launch::{desktop_command, find_appimage, flatpak_installed, program_in_path};
    let first_program = |names: &[&str]| {
        names
            .iter()
            .find(|name| program_in_path(name).is_some())
            .map(|name| (*name).to_owned())
    };
    let appimage = |prefixes: &[&str]| {
        find_appimage(prefixes).map(|path| app_launch::shell_word(&path.to_string_lossy()))
    };
    match kind {
        SourceKind::Vlc => {
            let program = first_program(&["vlc"]).or_else(|| {
                flatpak_installed("org.videolan.VLC").then(|| "flatpak run org.videolan.VLC".into())
            })?;
            Some(Launch::Command(format!(
                "{program} {VLC_WEB_INTERFACE}{VLC_PASSWORD}"
            )))
        }
        // OpenFunscripter's AppImage, snap and menu entry all name the
        // program OpenFunscripter; its releases are called OFS-64x_….
        SourceKind::Ofs => first_program(&["OpenFunscripter", "openfunscripter"])
            .or_else(|| desktop_command("OpenFunscripter"))
            .or_else(|| appimage(&["OFS-", "OpenFunscripter"]))
            .map(Launch::Command),
        // FapLand ships as "Fap Land-<version>.AppImage", which appears in
        // the menu as Fap Land once integrated.
        SourceKind::FapLand => desktop_command("Fap Land")
            .or_else(|| appimage(&["Fap Land", "Fap_Land", "FapLand", "f-land"]))
            .or_else(|| first_program(&["fap-land", "fapland", "f-land"]))
            .map(Launch::Command),
        // The IVE Companion; its feed plays once a browser tab syncs through it.
        // The Flatpak closes with the player that started it.
        SourceKind::Ive => first_program(&["ive-companion"])
            .or_else(|| {
                flatpak_installed("io.iveplay.companion")
                    .then(|| "flatpak run --die-with-parent io.iveplay.companion".into())
            })
            .map(Launch::Command),
        SourceKind::Whirligig => Steam::discover()
            .apps()
            .iter()
            .any(|app| app.app_id == WHIRLIGIG_STEAM_APP)
            .then(|| Launch::Page(format!("steam://rungameid/{WHIRLIGIG_STEAM_APP}"))),
        // The servers' own web apps play on any device with a browser.
        SourceKind::Emby => Some(Launch::Page("%url%/web/index.html".into())),
        SourceKind::Jellyfin => Some(Launch::Page("%url%/web/".into())),
        SourceKind::Plex => Some(Launch::Page("%url%/web".into())),
        // MPC-HC runs only on Windows, and the VR players usually run on
        // a standalone headset.
        SourceKind::Mpc | SourceKind::DeoVr | SourceKind::HereSphere => None,
        SourceKind::Mpv
        | SourceKind::Internal
        | SourceKind::Edi
        | SourceKind::IntifaceRelay
        | SourceKind::VirtualSerial
        | SourceKind::TcodeNetwork => None,
        #[cfg(unix)]
        SourceKind::Web => None,
    }
}

/// The host and port of an endpoint such as `ws://127.0.0.1:8080/ofs` or
/// `[::1]:8080`.
/// Turns on OpenFunscripter's WebSocket API on the port of `endpoint`, so
/// the OpenFunscripter about to start answers there.
fn enable_ofs_api(endpoint: &str) {
    let (_, port) = authority(endpoint);
    let (Ok(port), Some(path)) = (port.parse::<u16>(), state::user_path()) else {
        return;
    };
    match state::enable(&path, port) {
        Ok(true) => log::info!("Turned on the OpenFunscripter WebSocket API on port {port}"),
        Ok(false) => {}
        Err(error) => log::warn!(
            "Cannot turn on the OpenFunscripter WebSocket API in {}: {error}",
            path.display()
        ),
    }
}

fn authority(endpoint: &str) -> (String, String) {
    let rest = endpoint
        .split_once("://")
        .map_or(endpoint, |(_, rest)| rest);
    let authority = rest.split(['/', '?']).next().unwrap_or(rest);
    let authority = authority
        .rsplit_once('@')
        .map_or(authority, |(_, host)| host);
    if let Some(bracketed) = authority.strip_prefix('[') {
        let (host, rest) = bracketed.split_once(']').unwrap_or((bracketed, ""));
        let port = rest.strip_prefix(':').unwrap_or_default();
        return (host.to_owned(), port.to_owned());
    }
    match authority.rsplit_once(':') {
        Some((host, port)) => (host.to_owned(), port.to_owned()),
        None => (authority.to_owned(), String::new()),
    }
}

/// Whether `host` is this computer, where a command can start the app.
fn local(host: &str) -> bool {
    host.is_empty()
        || host.eq_ignore_ascii_case("localhost")
        || host == "::1"
        || host.starts_with("127.")
}

impl Player {
    /// The endpoint `source` connects to, as its settings say now.
    fn launch_endpoint(&self, source: SourceId, cx: &gpui::App) -> Option<String> {
        match source.kind {
            SourceKind::Vlc => self.vlc.get(&source.index)?.endpoint(cx).ok(),
            SourceKind::Ofs | SourceKind::FapLand | SourceKind::Ive => {
                self.ofs.get(&source)?.endpoint(cx).ok()
            }
            SourceKind::Mpc
            | SourceKind::Whirligig
            | SourceKind::DeoVr
            | SourceKind::HereSphere => self.tcp_panel(source)?.endpoint(cx),
            SourceKind::Emby | SourceKind::Jellyfin | SourceKind::Plex => {
                self.servers.get(&source)?.address().map(str::to_owned)
            }
            _ => None,
        }
    }

    /// How launching `source` starts its app, if it does: the user's
    /// command, else the app's usual one when it runs on this computer.
    pub(super) fn launch_plan(&self, source: SourceId, cx: &gpui::App) -> Option<Launch> {
        if !has_launch_command(source.kind) {
            return None;
        }
        let setting = self.source_launch.get(&source).cloned().unwrap_or_default();
        if !setting.enabled {
            return None;
        }
        let endpoint = self.launch_endpoint(source, cx).unwrap_or_default();
        let (host, port) = authority(&endpoint);
        let password = match source.kind {
            SourceKind::Vlc => self
                .vlc
                .get(&source.index)
                .map(|panel| panel.password(cx))
                .unwrap_or_default(),
            _ => String::new(),
        };
        let url = endpoint.trim_end_matches('/');
        let values = [
            ("host", host.as_str()),
            ("port", port.as_str()),
            ("password", password.as_str()),
            ("url", url),
        ];
        let command = setting.command.trim();
        if !command.is_empty() {
            return Some(Launch::Command(app_launch::expand(command, &values)));
        }
        match default_launch(source.kind)? {
            Launch::Command(template) => {
                // VLC refuses an empty password option.
                let template = if password.is_empty() {
                    template.replace(VLC_PASSWORD, "")
                } else {
                    template
                };
                local(&host).then(|| Launch::Command(app_launch::expand(&template, &values)))
            }
            Launch::Page(template) => Some(Launch::Page(template.replace("%url%", url))),
        }
    }

    /// Whether `source` is being started from the Source page.
    pub(super) fn launching(&self, source: SourceId) -> bool {
        self.modern
            .launching
            .as_ref()
            .is_some_and(|launching| launching.source == source)
    }

    pub(super) fn cancel_launch(&mut self, cx: &mut Context<Self>) {
        self.modern.launching = None;
        cx.notify();
    }

    /// Starts the app of `source` and connects the source once it answers,
    /// without asking. An app that already runs connects at once.
    pub(super) fn launch_source(
        &mut self,
        source: SourceId,
        launch: Launch,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.connection.busy() || self.current_source == Some(source) {
            return;
        }
        self.selected_source = source;
        let command = match launch {
            Launch::Page(page) => {
                // A page opens beside the source, which connects at once.
                cx.open_url(&page);
                self.toggle_connect(window, cx);
                return;
            }
            Launch::Command(command) => command,
        };
        if self.session.is_some() {
            self.disconnect_source(None, window, cx);
        }
        self.note_launched_source(source);
        self.modern.launches += 1;
        let id = self.modern.launches;
        self.modern.launching = Some(Launching {
            source,
            id,
            command,
            attempted: false,
            spawned: false,
            started: Instant::now(),
        });
        cx.spawn_in(window, async move |this, cx| {
            loop {
                let ended = Self::update_desktop(&this, cx, |this, window, cx| {
                    this.step_launch(id, window, cx)
                })
                .unwrap_or(true);
                if ended {
                    break;
                }
                cx.background_executor().timer(RETRY).await;
            }
        })
        .detach();
        cx.notify();
    }

    /// One step of the launch `id`: connect, start the app if that failed,
    /// then connect until it answers. Returns whether the launch ended.
    fn step_launch(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(source) = self
            .modern
            .launching
            .as_ref()
            .filter(|launching| launching.id == id)
            .map(|launching| launching.source)
        else {
            return true;
        };
        let current = self.current_source == Some(source);
        // Done, or the user connected another source meanwhile.
        if (current && self.connection == Connection::Connected)
            || (!current && self.session.is_some())
        {
            self.cancel_launch(cx);
            return true;
        }
        if self.connection.busy() {
            return false;
        }
        let label = self.source_label(source);
        // OpenFunscripter reads whether its API runs only when it starts.
        let ofs_endpoint = (source.kind == SourceKind::Ofs)
            .then(|| self.launch_endpoint(source, cx))
            .flatten();
        let Some(launching) = self.modern.launching.as_mut() else {
            return true;
        };
        if launching.started.elapsed() > TIMEOUT {
            self.errors
                .report(tr().msg_ui_launch_timeout(&label).into());
            self.cancel_launch(cx);
            return true;
        }
        if launching.attempted && !launching.spawned {
            launching.spawned = true;
            // The command may hold a password, so only the app is named.
            log::info!("Starting the app of {label}");
            if let Some(endpoint) = &ofs_endpoint {
                enable_ofs_api(endpoint);
            }
            if let Err(error) = app_launch::spawn(&launching.command) {
                self.errors
                    .report(tr().msg_ui_launch_failed(&label, error.to_string()).into());
                self.cancel_launch(cx);
                return true;
            }
            return false;
        }
        launching.attempted = true;
        self.selected_source = source;
        self.connect_source(source, true, window, cx);
        cx.notify();
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn endpoints_give_their_host_and_port() {
        let parts = |endpoint| authority(endpoint);
        assert_eq!(
            parts("ws://127.0.0.1:8080/ofs"),
            ("127.0.0.1".into(), "8080".into())
        );
        assert_eq!(parts("127.0.0.1:8080"), ("127.0.0.1".into(), "8080".into()));
        assert_eq!(parts("http://[::1]:8096/"), ("::1".into(), "8096".into()));
        assert_eq!(parts("http://nas"), ("nas".into(), String::new()));
        assert!(local("localhost") && local("127.0.0.2") && local("::1"));
        assert!(!local("192.168.1.20"));
    }
}
