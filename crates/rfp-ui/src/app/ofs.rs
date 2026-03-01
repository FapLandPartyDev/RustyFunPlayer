//! Desktop owner for the OFS source. Share the project bridge with the native
//! PTY integration test and keep transport and script parsing off the UI thread.

use std::{ops::ControlFlow, sync::Arc, time::Duration};

use gpui::{
    App, AppContext, AsyncWindowContext, BackgroundExecutor, Context, Entity, SharedString,
    WeakEntity, Window,
};
use gpui_component::input::InputState;
use rfp_adapters::{
    playback::{MediaUpdate, PlaybackAction},
    sources::{
        media::{MediaEvent, PlaybackState},
        ofs::{
            OfsError, OfsEvent, OfsPlayback, OfsSession, native::NativePeer, normalize_endpoint,
        },
    },
};
use tokio::sync::{mpsc, watch};

mod fapland;
#[cfg(any(target_os = "linux", target_os = "macos"))]
pub(super) use fapland::output_key;

use super::{
    Connection, Player, SourceSession,
    media_path::resolve_latest_resource,
    settings::{OfsSettings, SourceId, SourceKind},
    task_result,
};

#[derive(Debug)]
pub(super) struct OfsPanel {
    pub settings: OfsSettings,
    pub scheme: SharedString,
    pub host: Entity<InputState>,
    pub port: Entity<InputState>,
    pub path: SharedString,
    /// The FapLand peer that answered the native hello on this connection.
    pub peer: Option<NativePeer>,
    /// Where the IVE bridge says the loaded script came from, such as its URL.
    pub script_source: Option<SharedString>,
    /// The endpoint of the open connection; editing the settings does not
    /// change it.
    pub connected: Option<String>,
}

impl OfsPanel {
    pub fn new(mut settings: OfsSettings, window: &mut Window, cx: &mut Context<Player>) -> Self {
        settings.endpoint = normalize_endpoint(&settings.endpoint)
            .unwrap_or_else(|_| rfp_adapters::sources::ofs::DEFAULT_ENDPOINT.into());
        let (scheme, host, port, path) = endpoint_parts(&settings.endpoint);
        Self {
            scheme: scheme.to_owned().into(),
            host: cx.new(|cx| InputState::new(window, cx).default_value(host.to_owned())),
            port: cx.new(|cx| InputState::new(window, cx).default_value(port.to_owned())),
            path: path.to_owned().into(),
            peer: None,
            script_source: None,
            connected: None,
            settings,
        }
    }

    pub fn set_endpoint(&mut self, uri: &str, window: &mut Window, cx: &mut Context<Player>) {
        let Some((scheme, address)) = uri.trim().split_once("://") else {
            return;
        };
        let scheme = scheme.to_ascii_lowercase();
        let Ok(endpoint) = normalize_endpoint(&format!("{scheme}://{address}")) else {
            return;
        };
        let (scheme, host, port, path) = endpoint_parts(&endpoint);
        self.scheme = scheme.to_owned().into();
        self.path = path.to_owned().into();
        self.host
            .update(cx, |field, cx| field.set_value(host, window, cx));
        self.port
            .update(cx, |field, cx| field.set_value(port, window, cx));
        self.settings.endpoint = endpoint;
        cx.notify();
    }

    pub fn endpoint(&self, cx: &App) -> Result<String, OfsError> {
        let host = self.host.read(cx).value();
        let host = host.trim();
        let port = self.port.read(cx).value();
        let port = port.trim();
        if host.contains(['/', '?', '#', '@']) || (!port.is_empty() && port.parse::<u16>().is_err())
        {
            return Err(OfsError::InvalidEndpoint);
        }
        let separator = if port.is_empty() { "" } else { ":" };
        normalize_endpoint(&format!(
            "{}://{host}{separator}{port}{}",
            self.scheme, self.path
        ))
    }

    pub fn saved_settings(&self, cx: &App) -> OfsSettings {
        let mut settings = self.settings.clone();
        if let Ok(endpoint) = self.endpoint(cx) {
            settings.endpoint = endpoint;
        }
        settings
    }
}

fn endpoint_parts(endpoint: &str) -> (&str, &str, &str, &str) {
    let (scheme, address) = endpoint.split_once("://").unwrap_or(("ws", endpoint));
    let (authority, path) = address.split_at(address.find('/').unwrap_or(address.len()));
    let (host, port) = authority
        .rsplit_once(':')
        .filter(|(_, port)| !port.contains(']'))
        .unwrap_or((authority, ""));
    (scheme, host, port, path)
}

impl Player {
    pub(super) fn start_source_scan(&self, window: &Window, cx: &mut Context<Self>) {
        let timer = cx.background_executor().clone();
        let delay = self.source_scan.settings(cx).delay_ms;
        let admission = self.source_admission.clone();
        cx.spawn_in(window, async move |this, cx| {
            timer.timer(Duration::from_millis(delay.into())).await;
            while let Some((sources, mut generation)) =
                Self::update_desktop(&this, cx, |player, _, _| {
                    (player.source_tabs.clone(), player.generation)
                })
            {
                for source in sources {
                    // Release between candidates so an already queued manual
                    // shortcut can take ownership before the next scan attempt.
                    let _admitted = admission.lock().await;
                    let Some(step) = Self::update_desktop(&this, cx, |player, window, cx| {
                        if player.connection != Connection::Disconnected
                            || player.generation != generation
                        {
                            return ControlFlow::Break(());
                        }
                        if !player.source_can_auto_connect(source, cx) {
                            return ControlFlow::Continue(None);
                        }
                        player.connect_source(source, true, window, cx);
                        let finished = player.connection.busy().then(|| {
                            Self::observe_source_state(|player| !player.connection.busy(), cx)
                        });
                        ControlFlow::Continue(Some((player.generation, finished)))
                    }) else {
                        return;
                    };
                    match step {
                        ControlFlow::Break(()) => break,
                        ControlFlow::Continue(Some((started, finished))) => {
                            generation = started;
                            if let Some((_observation, finished)) = finished
                                && finished.await.is_err()
                            {
                                return;
                            }
                        }
                        ControlFlow::Continue(None) => {}
                    }
                }
                if Self::wait_after_source_scan(&this, cx, &timer)
                    .await
                    .is_none()
                {
                    return;
                }
            }
        })
        .detach();
    }

    fn source_can_auto_connect(&self, id: SourceId, cx: &App) -> bool {
        self.source_is_visible(id)
            && match id.kind {
                SourceKind::Mpv => self.mpv_source.auto_connect,
                SourceKind::Internal => self.internal.settings.auto_connect,
                SourceKind::Ofs | SourceKind::FapLand | SourceKind::Ive => self
                    .ofs
                    .get(&id)
                    .is_some_and(|panel| panel.settings.auto_connect),
                SourceKind::Vlc => {
                    self.vlc
                        .get(&id.index)
                        .is_some_and(|panel| panel.settings.auto_connect)
                        && self.vlc_connect_available(id.index, cx)
                }
                SourceKind::Mpc
                | SourceKind::Whirligig
                | SourceKind::DeoVr
                | SourceKind::HereSphere => self.tcp_panel(id).is_some_and(|panel| {
                    panel.settings.auto_connect && panel.endpoint(cx).is_some()
                }),
                SourceKind::Emby | SourceKind::Jellyfin | SourceKind::Plex => self
                    .servers
                    .get(&id)
                    .is_some_and(|panel| panel.auto_available(cx)),
                #[cfg(unix)]
                SourceKind::Web => false,
                SourceKind::IntifaceRelay
                | SourceKind::VirtualSerial
                | SourceKind::TcodeNetwork => false,
                SourceKind::Edi => {
                    self.edi.settings.auto_connect && self.edi.active_game().is_some()
                }
            }
    }

    async fn wait_after_source_scan(
        desktop: &WeakEntity<Self>,
        cx: &mut AsyncWindowContext,
        timer: &BackgroundExecutor,
    ) -> Option<()> {
        loop {
            let (disconnected, interval, (_observation, changed)) =
                Self::update_desktop(desktop, cx, |player, _, cx| {
                    let disconnected = player.connection == Connection::Disconnected;
                    let interval = player.source_scan.settings(cx).interval_ms;
                    let generation = player.generation;
                    let changed = Self::observe_source_state(
                        move |player| {
                            if disconnected {
                                player.generation != generation
                            } else {
                                player.connection == Connection::Disconnected
                            }
                        },
                        cx,
                    );
                    (disconnected, interval, changed)
                })?;
            if disconnected {
                // Restart the interval if a manual action acquires the source.
                // A zero interval must still yield between complete scans.
                tokio::select! {
                    biased;
                    result = changed => result.ok()?,
                    () = timer.timer(Duration::from_millis(u64::from(interval).max(10))) => {
                        return Some(());
                    }
                }
            } else {
                changed.await.ok()?;
            }
        }
    }

    pub(super) fn connect_ofs(
        &mut self,
        id: SourceId,
        generation: u64,
        automatic: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let endpoint = match self.ofs.get(&id).map(|panel| panel.endpoint(cx)) {
            Some(Ok(endpoint)) => endpoint,
            None => {
                self.connection = Connection::Disconnected;
                self.current_source = None;
                return;
            }
            Some(Err(error)) => {
                self.connection = Connection::Disconnected;
                self.current_source = None;
                if !automatic {
                    self.errors.report(error.to_string().into());
                }
                return;
            }
        };
        let bridge = Arc::new(OfsPlayback::new(
            &endpoint,
            self.playback.axes().iter().map(|(id, axis)| (*id, axis)),
        ));
        let task = self.runtime.spawn(async move {
            let (session, events) = if automatic {
                tokio::time::timeout(Duration::from_millis(500), OfsSession::connect(&endpoint))
                    .await
                    .map_err(|error| error.to_string())?
            } else {
                OfsSession::connect(&endpoint).await
            }
            .map_err(|error| error.to_string())?;
            Ok::<_, String>((endpoint, session, events))
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = task_result(task.await);
            let _ = Self::update_desktop(&this, cx, |this, window, cx| {
                if this.generation != generation {
                    return;
                }
                match result {
                    Ok((endpoint, session, events)) => {
                        if let Some(panel) = this.ofs.get_mut(&id) {
                            if panel.endpoint(cx).is_ok_and(|current| current == endpoint) {
                                panel.settings.endpoint.clone_from(&endpoint);
                            }
                            panel.connected = Some(endpoint);
                            // FapLand answers the hello below with its own;
                            // other peers ignore it and stay plain OFS.
                            panel.peer = None;
                            panel.script_source = None;
                        }
                        this.invalidate_script_loads();
                        this.pending_media = None;
                        this.playback.set_source(Some(generation));
                        this.plugin_media.send_replace(Some((
                            generation,
                            super::plugins::MediaSource::Ofs(session.client()),
                        )));
                        // A closed socket also ends the event reader below.
                        let _ = session.client().queue_hello(env!("CARGO_PKG_VERSION"));
                        this.session = Some(SourceSession::Ofs(session));
                        this.connection = Connection::Connected;
                        this.media = PlaybackState {
                            connected: true,
                            ..PlaybackState::default()
                        };
                        this.playback_command(PlaybackAction::Media(MediaUpdate::Reset), cx);
                        this.watch_ofs(id, events, bridge, generation, window, cx);
                    }
                    Err(error) => {
                        this.connection = Connection::Disconnected;
                        this.current_source = None;
                        if !automatic {
                            this.errors.report(error.into());
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn watch_ofs(
        &self,
        id: SourceId,
        mut events: mpsc::Receiver<OfsEvent>,
        bridge: Arc<OfsPlayback>,
        generation: u64,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let runtime = self.runtime.clone();
        let mut modifiers = self.media_path_modifiers.subscribe();
        cx.spawn_in(window, async move |this, cx| {
            let mut last_path: Option<String> = None;
            loop {
                let (event, rules_changed) = tokio::select! {
                    biased;
                    event = events.recv() => (event, false),
                    changed = modifiers.changed() => {
                        if changed.is_err() {
                            return;
                        }
                        let Some(path) = last_path.clone() else {
                            continue;
                        };
                        (Some(OfsEvent::Path(path)), true)
                    }
                };
                let event = match event {
                    None => break,
                    Some(OfsEvent::Peer(peer)) => {
                        let current = Self::update_desktop(&this, cx, |this, window, cx| {
                            let current = this.generation == generation;
                            if current {
                                this.begin_fapland_session(peer, generation, window, cx);
                            }
                            current
                        });
                        if current != Some(true) {
                            return;
                        }
                        continue;
                    }
                    Some(OfsEvent::ScriptSource(url)) => {
                        let current = this.update(cx, |this, cx| {
                            let current = this.generation == generation;
                            if current && let Some(panel) = this.ofs.get_mut(&id) {
                                panel.script_source = Some(url.into());
                                cx.notify();
                            }
                            current
                        });
                        if current.ok() != Some(true) {
                            return;
                        }
                        continue;
                    }
                    Some(OfsEvent::SetRange(request)) => {
                        let current = Self::update_desktop(&this, cx, |this, window, cx| {
                            let current = this.generation == generation;
                            if current
                                && this.ofs.get(&id).is_some_and(|panel| panel.peer.is_some())
                            {
                                this.apply_fapland_range(request, window, cx);
                            }
                            current
                        });
                        if current != Some(true) {
                            return;
                        }
                        continue;
                    }
                    Some(event) => event,
                };
                match &event {
                    OfsEvent::Path(path) => last_path = Some(path.clone()),
                    OfsEvent::Reset => last_path = None,
                    _ => {}
                }
                let path_barrier = (!rules_changed && matches!(event, OfsEvent::Path(_)))
                    .then(|| watch::channel(()));
                let writes_scripts = matches!(
                    event,
                    OfsEvent::Script { .. }
                        | OfsEvent::RemoveScript { .. }
                        | OfsEvent::AppendScript { .. }
                );
                let prepared = this.update(cx, |this, cx| {
                    if this.generation != generation {
                        return None;
                    }
                    if (path_barrier.is_some() || matches!(event, OfsEvent::Reset))
                        && let Some(panel) = this.ofs.get_mut(&id)
                        && panel.script_source.take().is_some()
                    {
                        cx.notify();
                    }
                    if path_barrier.is_some() || matches!(event, OfsEvent::Reset) {
                        this.media_epoch = this.media_epoch.wrapping_add(1);
                        this.media_navigation.cancel_skip();
                        this.invalidate_script_loads();
                    }
                    if let Some((_, receiver)) = &path_barrier {
                        this.pending_media = Some(receiver.clone());
                    }
                    let revisions = writes_scripts.then(|| {
                        this.axes
                            .iter()
                            .map(|axis| (axis.id, axis.revision))
                            .collect::<Vec<_>>()
                    });
                    let force_seek = this
                        .ofs
                        .get(&id)
                        .is_some_and(|panel| panel.settings.force_seek);
                    Some((force_seek, revisions))
                });
                let Ok(Some((force_seek, revisions))) = prepared else {
                    return;
                };
                let state = presentation_event(&event, force_seek);
                let action = if let OfsEvent::Path(path) = event {
                    resolve_latest_resource(path.into(), false, &runtime, &mut modifiers)
                        .await
                        .map(|resource| {
                            Some(PlaybackAction::Media(MediaUpdate::Resource {
                                resource,
                                reload_scripts: false,
                                item_revision: None,
                            }))
                        })
                } else if writes_scripts {
                    let bridge = bridge.clone();
                    task_result(
                        runtime
                            .spawn_blocking(move || {
                                bridge
                                    .action(event, force_seek)
                                    .map_err(|error| error.to_string())
                            })
                            .await,
                    )
                } else {
                    bridge
                        .action(event, force_seek)
                        .map_err(|error| error.to_string())
                };
                let active = this.update(cx, |this, cx| {
                    if this.generation != generation {
                        return false;
                    }
                    // The motion snapshot drives the scrubbers.
                    let mut redraw = !matches!(state, Some(MediaEvent::Position { .. }));
                    match action {
                        Ok(Some(PlaybackAction::Media(MediaUpdate::Resource {
                            resource, ..
                        }))) if rules_changed => {
                            if this.repository_media == resource {
                                return true;
                            }
                            this.media_navigation.cancel_skip();
                            this.invalidate_script_reads();
                            this.playback_command(
                                PlaybackAction::Media(MediaUpdate::Resource {
                                    resource: resource.clone(),
                                    reload_scripts: false,
                                    item_revision: None,
                                }),
                                cx,
                            );
                            if let Some(resource) = resource {
                                let axes = this.axes.iter().map(|axis| axis.id).collect();
                                this.find_scripts(resource, axes, this.script_revision, cx);
                            }
                        }
                        Ok(Some(PlaybackAction::ChangeScripts(mut assignments))) => {
                            // A manual file operation admitted while a script
                            // was parsed wins on its own axis only.
                            this.admit_ofs_scripts(&mut assignments, revisions.as_deref());
                            if !assignments.is_empty() {
                                this.playback_command(
                                    PlaybackAction::ChangeScripts(assignments),
                                    cx,
                                );
                            }
                        }
                        Ok(Some(PlaybackAction::ExtendScripts(mut assignments))) => {
                            // Appends to a live script follow the same rule.
                            this.admit_ofs_scripts(&mut assignments, revisions.as_deref());
                            if !assignments.is_empty() {
                                this.playback_command(
                                    PlaybackAction::ExtendScripts(assignments),
                                    cx,
                                );
                            }
                        }
                        Ok(Some(action)) => this.playback_command(action, cx),
                        Ok(None) => {}
                        Err(error) => {
                            this.errors.report(error.into());
                            redraw = true;
                        }
                    }
                    if let Some(state) = state {
                        let auto_skip = !rules_changed
                            && matches!(state, MediaEvent::Path(_) | MediaEvent::Duration(_));
                        this.media.apply(state);
                        if auto_skip {
                            this.schedule_auto_skip(generation, cx);
                        }
                    }
                    if let Some((sender, _)) = path_barrier {
                        this.pending_media = None;
                        sender.send_replace(());
                    }
                    if redraw {
                        cx.notify();
                    }
                    true
                });
                if !matches!(active, Ok(true)) {
                    return;
                }
            }
            let _ = Self::update_desktop(&this, cx, |player, window, cx| {
                if player.generation == generation {
                    player.disconnect_source(None, window, cx);
                }
            });
        })
        .detach();
    }

    /// Keeps the script writes whose axis no manual file operation changed
    /// while the OFS script was parsed: those win on their own axis only.
    fn admit_ofs_scripts<T>(
        &mut self,
        assignments: &mut Vec<(rfp_core::axis::AxisId, T)>,
        revisions: Option<&[(rfp_core::axis::AxisId, u64)]>,
    ) {
        self.script_revision = self.script_revision.wrapping_add(1);
        let newest = self.script_revision;
        assignments.retain(|(id, _)| {
            let Some(axis) = self.axes.iter_mut().find(|axis| axis.id == *id) else {
                return false;
            };
            if revisions.is_some_and(|before| before.contains(&(*id, axis.revision))) {
                axis.revision = newest;
                true
            } else {
                false
            }
        });
    }
}

fn presentation_event(event: &OfsEvent, force_seek: bool) -> Option<MediaEvent> {
    Some(match event {
        OfsEvent::Reset => MediaEvent::Reset,
        OfsEvent::Path(path) => MediaEvent::Path(Arc::from(path.as_str())),
        OfsEvent::Playing(playing) => MediaEvent::Playing(*playing),
        OfsEvent::Duration(time) => MediaEvent::Duration(*time),
        OfsEvent::Position(time) => MediaEvent::Position {
            time: *time,
            force_seek,
        },
        OfsEvent::Speed(speed) => MediaEvent::Speed(*speed),
        OfsEvent::Script { .. }
        | OfsEvent::RemoveScript { .. }
        | OfsEvent::AppendScript { .. }
        | OfsEvent::Peer(_)
        | OfsEvent::SetRange(_)
        | OfsEvent::ScriptSource(_) => return None,
    })
}

impl Player {
    /// Where the script of the connected IVE source came from: the site that
    /// served it, or its file name.
    pub(in crate::app) fn ive_script_source(&self, source: SourceId) -> Option<SharedString> {
        if source.kind != SourceKind::Ive
            || self.current_source != Some(source)
            || self.connection != Connection::Connected
        {
            return None;
        }
        let url = self.ofs.get(&source)?.script_source.as_ref()?;
        Some(script_site(url).into())
    }
}

/// The host of a web script without `www.`, or else the last part of its
/// address.
fn script_site(url: &str) -> String {
    let web = ["https://", "http://"].into_iter().find_map(|scheme| {
        url.get(..scheme.len())
            .filter(|prefix| prefix.eq_ignore_ascii_case(scheme))
            .map(|_| &url[scheme.len()..])
    });
    if let Some(rest) = web {
        let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
        let host = authority.rsplit('@').next().unwrap_or_default();
        let host = if host.starts_with('[') {
            host.split_inclusive(']').next().unwrap_or(host)
        } else {
            host.split(':').next().unwrap_or(host)
        };
        let host = host.strip_prefix("www.").unwrap_or(host);
        if !host.is_empty() {
            return host.to_owned();
        }
    }
    url.split(['?', '#'])
        .next()
        .unwrap_or(url)
        .rsplit(['/', '\\'])
        .find(|part| !part.is_empty())
        .unwrap_or(url)
        .to_owned()
}

#[cfg(test)]
mod script_site_tests {
    use super::script_site;

    #[test]
    fn script_sources_show_their_site_or_file() {
        assert_eq!(
            script_site("https://www.discuss.eroscripts.com/uploads/a.funscript"),
            "discuss.eroscripts.com"
        );
        assert_eq!(
            script_site("http://127.0.0.1:8080/a.funscript"),
            "127.0.0.1"
        );
        assert_eq!(
            script_site("file:///home/me/Video.funscript"),
            "Video.funscript"
        );
        assert_eq!(
            script_site("C:\\Scripts\\Video.funscript"),
            "Video.funscript"
        );
        assert_eq!(script_site("HTTPS://user@[::1]:9/a"), "[::1]");
    }
}
