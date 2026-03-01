//! Source connection lifecycle: generations, connect, disconnect and visibility.

use std::path::PathBuf;

use gpui::{Context, PathPromptOptions, Window};
use rfp_adapters::{
    playback::{MediaUpdate, PlaybackAction},
    sources::media::{MediaEvent, MediaEvents, PlaybackState},
};
use rfp_core::{media::path::PathFlavor, text::ClrString};
use tokio::sync::watch;

use crate::i18n::tr;

use super::{
    Connection, Player, SourceSession, plugins,
    settings::{SourceId, SourceKind},
    task_result,
};

impl Player {
    fn prepare_source_change(&mut self) -> u64 {
        let generation = self.next_source_generation();
        self.invalidate_source_state();
        generation
    }

    fn invalidate_source_state(&mut self) {
        self.media_epoch = self.media_epoch.wrapping_add(1);
        self.media_navigation.cancel_skip();
        self.invalidate_script_loads();
        self.pending_media = None;
        self.playback.set_source(None);
        self.plugin_media.send_replace(None);
    }

    fn next_source_generation(&mut self) -> u64 {
        self.generation = self.generation.wrapping_add(1).max(1);
        self.generation
    }

    pub(super) fn toggle_connect(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        #[cfg(unix)]
        if let Some(browser) = &self.web.pending {
            browser.cancel();
            return;
        }
        if self.connection.busy() {
            return;
        }
        let source = self.selected_source;
        if self.session.is_some() {
            self.disconnect_source(
                (self.current_source != Some(source)).then_some(source),
                window,
                cx,
            );
        } else {
            self.connect_source(source, false, window, cx);
        }
    }

    pub(super) fn disconnect_source(
        &mut self,
        next: Option<SourceId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(session) = self.session.take() else {
            return;
        };
        if let SourceSession::Internal(session) = &session {
            self.internal.settings.source = session.client().subscribe().borrow().settings();
            self.internal.clear();
        }
        let generation = self.prepare_source_change();
        self.connection = Connection::Disconnecting;
        let playback = self.playback.client();
        let (completed, pending) = watch::channel(None);
        self.pending_media_shutdown = Some(pending);
        let task = self.runtime.spawn(async move {
            let shutdown = session.shutdown().await;
            completed.send_replace(Some(shutdown.clone()));
            let reset = playback
                .queue(PlaybackAction::Media(MediaUpdate::Reset))
                .map_err(|error| error.to_string())?
                .wait()
                .await
                .map_err(|error| error.to_string());
            shutdown.and_then(|settings| reset.map(|()| settings))
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = Self::update_desktop(&this, cx, |this, window, cx| {
                if this.generation != generation {
                    return;
                }
                this.pending_media_shutdown = None;
                this.connection = Connection::Disconnected;
                this.current_source = None;
                if let Some(removed) = this.remove_source_after_disconnect.take() {
                    this.unlist_source(removed);
                }
                this.apply_playback(&this.playback.client().snapshot(), window, cx);
                this.media.apply(MediaEvent::Reset);
                this.media.connected = false;
                match task_result(result) {
                    Ok(settings) => this.internal.finish_shutdown(settings),
                    Err(error) => {
                        this.internal.finish_shutdown(None);
                        this.errors.report(error.into());
                    }
                }
                if let Some(next) = next {
                    this.connect_source(next, false, window, cx);
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn connect_source(
        &mut self,
        source: SourceId,
        automatic: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let generation = if source.kind == SourceKind::Mpv && !automatic {
            self.prepare_source_change()
        } else {
            self.next_source_generation()
        };
        let profile = self.range_profile(source.kind);
        self.switch_integration_device_ranges(profile, window, cx);
        self.current_source = Some(source);
        self.connection = Connection::Connecting;
        // EDI starts each scene where the device is, without synchronizing.
        self.playback_command(
            PlaybackAction::SceneJoins(source.kind == SourceKind::Edi),
            cx,
        );
        match source.kind {
            SourceKind::IntifaceRelay | SourceKind::VirtualSerial | SourceKind::TcodeNetwork => {
                return;
            }
            SourceKind::Emby | SourceKind::Jellyfin | SourceKind::Plex => {
                self.connect_media_server(source, generation, automatic, window, cx);
            }
            #[cfg(unix)]
            SourceKind::Web => self.connect_web(generation, window, cx),
            SourceKind::Internal => self.connect_internal(generation, automatic, window, cx),
            SourceKind::Edi => self.connect_edi(generation, automatic, window, cx),
            SourceKind::Ofs | SourceKind::FapLand | SourceKind::Ive => {
                self.connect_ofs(source, generation, automatic, window, cx);
            }
            SourceKind::Vlc => self.connect_vlc(source.index, generation, automatic, window, cx),
            SourceKind::Mpc
            | SourceKind::Whirligig
            | SourceKind::DeoVr
            | SourceKind::HereSphere => {
                self.connect_tcp_source(source, generation, automatic, window, cx);
            }
            SourceKind::Mpv => {
                self.connect_mpv(generation, automatic, window, cx);
                return;
            }
        }
        cx.notify();
    }

    fn connect_mpv(
        &mut self,
        generation: u64,
        automatic: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let endpoint = PathBuf::from(self.endpoint.read(cx).value().as_str());
        let connected = endpoint.clone();
        let mut source = self.mpv_source.clone();
        source.arguments = ClrString::from(self.arguments.read(cx).value().as_str());
        let playback = self.playback.client();
        let task = self.runtime.spawn(async move {
            let result = match source.connect(&endpoint, Default::default()).await {
                Ok((session, updates)) => {
                    let reset = match playback.queue(PlaybackAction::Media(MediaUpdate::Reset)) {
                        Ok(completion) => completion.wait().await,
                        Err(error) => Err(error),
                    };
                    match reset {
                        Ok(()) => Ok((session, updates)),
                        Err(error) => {
                            let _ = session.shutdown().await;
                            Err(error.to_string())
                        }
                    }
                }
                Err(error) => Err(error.to_string()),
            };
            (source, result)
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = Self::update_desktop(&this, cx, |this, window, cx| {
                if this.generation != generation {
                    return;
                }
                let result =
                    result
                        .map_err(|error| error.to_string())
                        .and_then(|(source, result)| {
                            if let Some(path) = &source.executable {
                                this.executable.update(cx, |input, cx| {
                                    input.set_value(path.to_string_lossy().as_ref(), window, cx)
                                });
                            }
                            this.mpv_source.executable = source.executable;
                            result.map_err(|error| error.to_string())
                        });
                match result {
                    Ok((session, updates)) => {
                        if automatic {
                            this.invalidate_source_state();
                        }
                        this.playback.set_source(Some(generation));
                        this.plugin_media.send_replace(Some((
                            generation,
                            plugins::MediaSource::Mpv(session.client()),
                        )));
                        this.session = Some(SourceSession::Mpv(session));
                        this.mpv_connected = Some(connected);
                        this.connection = Connection::Connected;
                        this.media = PlaybackState {
                            connected: true,
                            ..PlaybackState::default()
                        };
                        this.watch_media(updates, generation, window, cx);
                    }
                    Err(error) => {
                        this.connection = Connection::Disconnected;
                        this.current_source = None;
                        if automatic {
                            log::debug!("MPV automatic connection did not succeed: {error}");
                        } else {
                            this.errors.report(error.into());
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn finish_network_connection(
        &mut self,
        result: Result<(SourceSession, MediaEvents), String>,
        generation: u64,
        automatic: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if self.generation != generation {
            return;
        }
        match result {
            Ok((session, updates)) => {
                let media = match &session {
                    SourceSession::Mpv(session) => plugins::MediaSource::Mpv(session.client()),
                    SourceSession::Ofs(session) => plugins::MediaSource::Ofs(session.client()),
                    SourceSession::Vlc(session) => plugins::MediaSource::Vlc(session.client()),
                    SourceSession::Mpc(session) => plugins::MediaSource::Mpc(session.client()),
                    SourceSession::Whirligig(_) => plugins::MediaSource::ReadOnly,
                    SourceSession::DeoVr(session) => plugins::MediaSource::DeoVr(session.client()),
                    SourceSession::Edi(session) => {
                        self.watch_edi(session.client(), generation, cx);
                        plugins::MediaSource::ReadOnly
                    }
                    #[cfg(unix)]
                    SourceSession::Web(session) => plugins::MediaSource::Web(session.client()),
                    SourceSession::Server(session) => {
                        plugins::MediaSource::Server(session.client())
                    }
                    SourceSession::Internal(session) => {
                        let client = session.client();
                        self.watch_internal(client.subscribe(), generation, cx);
                        plugins::MediaSource::Internal(client)
                    }
                };
                self.invalidate_script_loads();
                self.pending_media = None;
                self.playback.set_source(Some(generation));
                self.plugin_media.send_replace(Some((generation, media)));
                self.session = Some(session);
                self.connection = Connection::Connected;
                self.media = PlaybackState {
                    connected: true,
                    ..PlaybackState::default()
                };
                self.playback_command(PlaybackAction::Media(MediaUpdate::Reset), cx);
                self.watch_media(updates, generation, window, cx);
            }
            Err(error) => {
                self.connection = Connection::Disconnected;
                self.current_source = None;
                if !automatic {
                    self.errors.report(error.into());
                }
            }
        }
        cx.notify();
    }

    pub(super) fn choose_executable(&mut self, window: &Window, cx: &mut Context<Self>) {
        let prompt = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(tr().msg_source_mpv_path_prompt().into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = prompt.await;
            let _ = this.update_in(cx, |this, window, cx| {
                match result {
                    Ok(Ok(Some(mut paths))) if !paths.is_empty() => {
                        let path = paths.remove(0);
                        if !path
                            .file_stem()
                            .and_then(|name| name.to_str())
                            .is_some_and(|name| name.eq_ignore_ascii_case("mpv"))
                        {
                            return;
                        }
                        this.executable.update(cx, |input, cx| {
                            input.set_value(path.to_string_lossy().as_ref(), window, cx);
                        });
                        this.mpv_source.executable = Some(path);
                    }
                    Ok(Ok(_)) => {}
                    result => this.errors.report(
                        tr().msg_source_file_picker_error(format!("{result:?}"))
                            .into(),
                    ),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn open_media_location(&mut self, cx: &mut Context<Self>) {
        let Some(resource) = self.media_resource.clone() else {
            return;
        };
        let task = cx.background_executor().spawn(async move {
            let directory = resource
                .path()
                .filter(|_| !resource.is_url())
                .and_then(|path| {
                    let units: Vec<_> = path.utf16_units().collect();
                    let directory =
                        ClrString::from_utf16(PathFlavor::native().directory_name(&units).to_vec());
                    rfp_adapters::sources::media::directory_exists(&directory)
                        .then(|| rfp_adapters::sources::media::native_path(&directory))
                        .flatten()
                });
            (resource, directory)
        });
        cx.spawn(async move |this, cx| {
            let resource = task.await;
            let _ = this.update(cx, |_, cx| match resource {
                (resource, _) if resource.is_url() => {
                    if let Some(path) = resource.path() {
                        cx.open_url(path.to_utf8_lossy().as_ref());
                    }
                }
                (_, Some(directory)) => cx.open_with_system(&directory),
                _ => {}
            });
        })
        .detach();
    }
}
