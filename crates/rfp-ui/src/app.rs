//! Main window state. I/O jobs return typed results before updating the GPUI entity.

use crate::app::theme::colors;
use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Instant,
};

use gpui::{
    AsyncWindowContext, Context, Entity, FocusHandle, IntoElement, PathPromptOptions, Pixels,
    SharedString, Size, Subscription, Task, WeakEntity, Window, div, prelude::*, px, rgb,
};
use gpui_component::{
    FocusableExt, Icon,
    input::{InputEvent, InputState},
    menu::{DropdownMenu, PopupMenuItem},
};
use rfp_adapters::playback::{MediaUpdate, PlaybackAction, PlaybackSnapshot, PlaybackStatus};
use rfp_adapters::sources::deovr::{DeoVrControl, DeoVrError, DeoVrSession};
use rfp_adapters::sources::edi::EdiSession;
use rfp_adapters::sources::internal::{InternalControl, InternalSession};
use rfp_adapters::sources::media::{
    MediaDelivery, MediaEvent, MediaEvents, MediaReceipt, PlaybackState,
};
use rfp_adapters::sources::media_server::{ServerControl, ServerError, ServerSession};
use rfp_adapters::sources::mpc::{MpcControl, MpcSession};
use rfp_adapters::sources::mpv::{MpvError, MpvSession, source::MpvSource};
use rfp_adapters::sources::ofs::{OfsControl, OfsSession};
use rfp_adapters::sources::vlc::{VlcControl, VlcSession};
use rfp_adapters::sources::whirligig::{WhirligigError, WhirligigSession};
use rfp_adapters::storage::SettingsFile;
use rfp_core::{
    axis::AxisId,
    media::{MediaContext, ResourceInfo, modifier::MediaPathModifier},
    playback::{AxisSettings, AxisState},
    script::Resource,
    text::ClrString,
    time::TimeSpan,
};
use tokio::{runtime::Handle, sync::watch};

mod axis;
mod compatibility;
mod credentials;
mod device_catalog;
mod device_editor;
mod edi;
mod errors;
mod funlink;
mod information;
mod inputs;
mod internal;
mod library_settings;
mod licenses;
mod lifecycle;
#[cfg(target_os = "macos")]
pub(crate) mod macos;
mod manual_scripts;
mod markers;
#[cfg(any(target_os = "linux", target_os = "macos"))]
pub(crate) mod mcp_settings;
#[cfg(any(target_os = "linux", target_os = "macos"))]
pub(crate) mod mcp_state;
mod media_card;
mod media_navigation;
mod media_path;
mod media_server;
mod media_watch;
mod motion;
mod ofs;
mod output;
mod playback;
mod plugins;
mod repository;
mod repository_settings;
mod settings;
mod shortcuts;
#[cfg(any(target_os = "linux", target_os = "macos"))]
pub(crate) use shortcuts::mcp as mcp_shortcuts;
mod shutdown;
mod source;
mod source_connection;
mod source_list;
mod sync_settings;
mod tcp_source;
mod theme;
mod timeline;
mod ui;
mod updates;
mod values;
mod view;
mod vlc;
mod web_pages;
#[cfg(unix)]
mod web_source;
mod widgets;
pub(crate) mod window_location;
pub(crate) mod window_resize;
mod window_stacking;
#[cfg(target_os = "linux")]
mod x11;

pub use playback::DesktopPlayback;
pub use settings::DesktopSettings;
use settings::{AppOrientation, OutputKind, SETTINGS_SCHEMA, SourceId, SourceKind};
use tcp_source::{TcpSource, TcpSourcePanel};
pub(crate) use theme::apply_theme;
pub(crate) use ui::{Interface, InterfaceStyle, load_theme_file, watch_theme_file};
pub use updates::take_relaunch;
use window_location::WindowLocation;
use window_resize::WindowResize;
use window_stacking::WindowStacking;

const TITLE_HEIGHT: Pixels = px(33.0);
const NARROW_PANE_WIDTH: Pixels = px(440.0);

/// The header row of a secondary window such as Settings. On macOS the
/// window's title bar is transparent, so the header moves the window and
/// leaves room for the traffic lights; elsewhere it is the row as given.
pub(crate) fn window_header(
    height: Pixels,
    background: impl Into<gpui::Fill>,
    header: gpui::Div,
) -> gpui::AnyElement {
    if cfg!(target_os = "macos") {
        gpui_component::TitleBar::new()
            .h(height)
            .border_b_0()
            .bg(background)
            // Grow across the macOS title bar only. In the window column this
            // would split the height between the header and the page.
            .child(header.flex_1())
            .into_any_element()
    } else {
        let _ = (height, background.into());
        header.into_any_element()
    }
}

fn same_resource<T: ?Sized>(previous: &Option<Arc<T>>, current: &Option<Arc<T>>) -> bool {
    match (previous, current) {
        (Some(previous), Some(current)) => Arc::ptr_eq(previous, current),
        (None, None) => true,
        _ => false,
    }
}

type MediaShutdown = Result<Option<rfp_adapters::sources::internal::InternalSettings>, String>;
type PendingMediaShutdown = watch::Receiver<Option<MediaShutdown>>;
type HandyPasswordUpdate = (credentials::PasswordUpdate, Option<shortcuts::HandyKeyRef>);

#[derive(Debug)]
pub struct SavedDesktop {
    settings: DesktopSettings,
    serial_discovery: Option<crate::serial_discovery::Discovery>,
    outputs: Vec<output::LiveOutput>,
    playback: Option<rfp_adapters::playback::PlaybackOwner<std::io::Error>>,
    media: Option<SourceSession>,
    pending_media_shutdown: Option<PendingMediaShutdown>,
    closing_internal_modes: Vec<(rfp_adapters::sources::internal::PlaylistMode, Option<bool>)>,
    #[cfg(unix)]
    pending_web: Option<web_source::PendingWeb>,
    plugins: plugins::PluginShutdown,
    vlc_passwords: Vec<(usize, credentials::PasswordUpdate)>,
    handy_keys: Vec<(usize, HandyPasswordUpdate)>,
    shortcut_keys: shortcuts::ShortcutKeyWrites,
    server_keys: Vec<(SourceId, credentials::PasswordUpdate)>,
    stash_key: Option<credentials::PasswordUpdate>,
}

pub struct FinishedDesktop {
    pub settings: DesktopSettings,
    pub output_error: Option<std::io::Error>,
    pub credential_error: Option<String>,
}

use widgets::popup_toolbar_button;

#[derive(Debug)]
struct AxisScript {
    id: AxisId,
    /// Display text for `id`, shared by every render.
    label: SharedString,
    friendly_name: SharedString,
    default_value: f64,
    resource: Option<Arc<Resource>>,
    state: AxisState,
    settings: Arc<AxisSettings>,
    provider_configuration: rfp_core::playback::providers::ProviderConfiguration,
    looping_file: Option<Arc<PathBuf>>,
    looping_script: Option<Arc<Resource>>,
    looping_revision: u64,
    curve_points: Option<Arc<[rfp_core::keyframes::Keyframe]>>,
    curve_time: f64,
    focus: FocusHandle,
    revision: u64,
    motion: motion::MotionEditor,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ScriptLoad {
    Manual,
    Shortcut,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Connection {
    Disconnected,
    Connecting,
    Connected,
    Disconnecting,
}

#[derive(Debug)]
enum SourceSession {
    Mpv(MpvSession),
    Ofs(OfsSession),
    Vlc(VlcSession),
    Mpc(MpcSession),
    Whirligig(WhirligigSession),
    DeoVr(DeoVrSession),
    Edi(EdiSession),
    Internal(InternalSession),
    Server(ServerSession),
    #[cfg(unix)]
    Web(rfp_adapters::sources::web::Session),
}

impl SourceSession {
    async fn shutdown(self) -> MediaShutdown {
        let result = match self {
            Self::Mpv(session) => match session.shutdown().await {
                Ok(()) => Ok(()),
                Err(error @ (MpvError::Disconnected | MpvError::Io(_))) => {
                    log::debug!("MPV disconnected: {error}");
                    Ok(())
                }
                Err(error) => Err(error.to_string()),
            },
            Self::Ofs(session) => session.shutdown().await.map_err(|error| error.to_string()),
            Self::Vlc(session) => session.shutdown().await.map_err(|error| error.to_string()),
            #[cfg(unix)]
            Self::Web(session) => session.shutdown().await.map_err(|error| error.to_string()),
            Self::Server(session) => session.shutdown().await.map_err(|error| error.to_string()),
            Self::Mpc(session) => session.shutdown().await.map_err(|error| error.to_string()),
            // The original only logs Whirligig I/O failures such as a reset.
            Self::Whirligig(session) => match session.shutdown().await {
                Ok(()) => Ok(()),
                Err(error @ WhirligigError::Io(_)) => {
                    log::debug!("Whirligig disconnected: {error}");
                    Ok(())
                }
                Err(error) => Err(error.to_string()),
            },
            // DeoVR and HereSphere likewise, in the original.
            Self::DeoVr(session) => match session.shutdown().await {
                Ok(()) => Ok(()),
                Err(error @ DeoVrError::Io(_)) => {
                    log::debug!("VR player disconnected: {error}");
                    Ok(())
                }
                Err(error) => Err(error.to_string()),
            },
            Self::Edi(session) => session.shutdown().await.map_err(|error| error.to_string()),
            Self::Internal(session) => {
                return session
                    .shutdown()
                    .await
                    .map(Some)
                    .map_err(|error| error.to_string());
            }
        };
        result.map(|()| None)
    }
}

#[derive(Clone, Copy)]
pub(super) enum ConnectionCommand {
    Connect,
    Disconnect,
    Toggle,
}

impl ConnectionCommand {
    pub(super) const ALL: [Self; 3] = [Self::Connect, Self::Disconnect, Self::Toggle];

    pub(super) const fn name(self) -> &'static str {
        match self {
            Self::Connect => "Connect",
            Self::Disconnect => "Disconnect",
            Self::Toggle => "Toggle",
        }
    }
}

impl Connection {
    fn label(self) -> &'static str {
        match self {
            Self::Disconnected => "Disconnected",
            Self::Connecting => "Connecting",
            Self::Connected => "Connected",
            Self::Disconnecting => "Disconnecting",
        }
    }
    fn busy(self) -> bool {
        matches!(self, Self::Connecting | Self::Disconnecting)
    }
}

#[derive(Debug)]
pub struct Player {
    runtime: Handle,
    serial_discovery: Option<crate::serial_discovery::Discovery>,
    serial: BTreeMap<usize, output::SerialOutput>,
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    serial_popup: Option<(gpui::AnyWindowHandle, gpui::Bounds<Pixels>)>,
    output_expanded: bool,
    networks: BTreeMap<settings::OutputId, output::NetworkOutput>,
    recordings: BTreeMap<usize, output::RecordingOutput>,
    buttplugs: BTreeMap<usize, output::ButtplugOutput>,
    handy_outputs: BTreeMap<usize, output::HandyOutput>,
    handy_profile: PathBuf,
    /// Scripts the media source may play next, for Handy HSSP outputs.
    scene_catalog: rfp_adapters::catalog::CatalogSender,
    selected_output: settings::OutputId,
    output_order: Vec<settings::OutputId>,
    output_tabs_scroll: gpui::ScrollHandle,
    playback: DesktopPlayback,
    plugins: Entity<plugins::Plugins>,
    plugin_strip: Entity<plugins::PluginStrip>,
    shortcuts: Entity<shortcuts::Shortcuts>,
    plugin_media: watch::Sender<Option<(u64, plugins::MediaSource)>>,
    motion_settings: BTreeMap<AxisId, settings::MotionSettings>,
    session: Option<SourceSession>,
    pending_media_shutdown: Option<PendingMediaShutdown>,
    current_source: Option<SourceId>,
    per_integration_device_range: bool,
    integration_device_ranges:
        BTreeMap<settings::RangeProfile, Vec<settings::IntegrationOutputRange>>,
    integration_motion_providers:
        BTreeMap<settings::RangeProfile, settings::IntegrationMotionProviders>,
    range_source: Option<settings::RangeProfile>,
    selected_source: SourceId,
    source_tabs: Vec<SourceId>,
    /// Whether the user arranged the listed sources, which keeps their
    /// order across restarts.
    sources_arranged: bool,
    /// Names given to listed sources in place of their default label.
    source_names: BTreeMap<SourceId, SharedString>,
    /// How the mixer's Source page starts the app of a listed source.
    source_launch: BTreeMap<SourceId, settings::SourceLaunch>,
    /// Image files shown in place of a listed source's own icon.
    source_icons: BTreeMap<SourceId, std::path::PathBuf>,
    source_tabs_scroll: gpui::ScrollHandle,
    generation: u64,
    connection: Connection,
    source_admission: Arc<tokio::sync::Mutex<()>>,
    media: PlaybackState,
    media_resource: Option<Arc<ResourceInfo<MediaContext>>>,
    presented_item_revision: Option<u64>,
    sync_editor: Entity<sync_settings::SyncEditor>,
    media_expanded: bool,
    global_offset: f64,
    global_offset_input: Entity<InputState>,
    media_navigation: media_navigation::MediaNavigation,
    media_path_modifiers: watch::Sender<Arc<[MediaPathModifier]>>,
    media_path_editor: Option<Entity<media_path::PathModifierEditor>>,
    media_epoch: u64,
    pending_media: Option<watch::Receiver<()>>,
    endpoint: Entity<InputState>,
    mpv_source: MpvSource,
    /// The IPC endpoint of the mpv the source last connected.
    mpv_connected: Option<PathBuf>,
    /// The address of the VLC or the TCP player, such as MPC, that its source
    /// last connected.
    web_connected: Option<String>,
    executable: Entity<InputState>,
    arguments: Entity<InputState>,
    source_expanded: bool,
    source_visible: bool,
    devices: Entity<device_catalog::Devices>,
    #[cfg(unix)]
    web: web_source::WebPanel,
    source_focus: BTreeMap<SourceId, FocusHandle>,
    /// Input observers of each source panel, dropped with the source.
    source_subscriptions: BTreeMap<SourceId, Vec<Subscription>>,
    source_scan: source::ScanEditor,
    output_scan: source::ScanEditor,
    /// OFS and FapLand sources.
    ofs: BTreeMap<SourceId, ofs::OfsPanel>,
    vlc: BTreeMap<usize, vlc::VlcPanel>,
    /// MPC-HC and Whirligig sources.
    tcp_sources: BTreeMap<SourceId, TcpSourcePanel>,
    edi: edi::EdiPanel,
    funlink: funlink::FunlinkPanel,
    inputs: inputs::Inputs,
    internal: internal::InternalPanel,
    servers: BTreeMap<SourceId, media_server::ServerPanel>,
    remove_source_after_disconnect: Option<SourceId>,
    axis_expanded: bool,
    values_expanded: bool,
    orientation: AppOrientation,
    window_location: WindowLocation,
    window_position_supported: bool,
    window_stacking: WindowStacking,
    logging: crate::logging::Preferences,
    window_resize: WindowResize,
    throttle_background_fps: bool,
    fitted_size: Option<(AppOrientation, Size<Pixels>)>,
    axes: Vec<AxisScript>,
    axis_subscriptions: Vec<Subscription>,
    selected: usize,
    selection_started: Option<Instant>,
    script_revision: u64,
    script_catalog: Option<repository::ScriptCatalog>,
    repository_search: repository::SearchCancellation,
    local_repository: Entity<repository_settings::LocalRepositoryEditor>,
    repository_media: Option<Arc<ResourceInfo<MediaContext>>>,
    cursor: f64,
    markers: Entity<markers::Markers>,
    _subscriptions: Vec<Subscription>,
    timeline: timeline::Timeline,
    errors: errors::Errors,
    updates: updates::UpdateSettings,
    update_install: updates::Installation,
    modern: ui::modern::State,
    main_window: gpui::AnyWindowHandle,
}

impl Player {
    fn playback_command(&mut self, action: PlaybackAction, cx: &mut Context<Self>) {
        self.publish_playback_command(action, self.playback_source(), None, cx);
    }

    fn playback_source(&self) -> u64 {
        if self.connection == Connection::Connected {
            self.generation
        } else {
            0
        }
    }

    fn publish_playback_command(
        &mut self,
        action: PlaybackAction,
        source: u64,
        receipt: Option<MediaReceipt<std::io::Error>>,
        cx: &mut Context<Self>,
    ) {
        let resource = match &action {
            PlaybackAction::Media(MediaUpdate::Resource { resource, .. }) => Some(resource.clone()),
            PlaybackAction::Media(MediaUpdate::Reset) => Some(None),
            _ => None,
        };
        let position = match &action {
            PlaybackAction::Media(MediaUpdate::Position { time, force_seek }) if source != 0 => {
                Some((*time, *force_seek))
            }
            _ => None,
        };
        let script_search = match &action {
            PlaybackAction::RepositoryScripts { scripts, .. }
                if self.plugins.read(cx).watches_script_search() =>
            {
                self.repository_media
                    .as_ref()
                    .map(|media| (self.script_revision, media.clone(), scripts.clone()))
            }
            _ => None,
        };
        #[cfg(unix)]
        let web = matches!(self.session, Some(SourceSession::Web(_)));
        #[cfg(not(unix))]
        let web = false;
        let item_revision = if (matches!(self.session, Some(SourceSession::Server(_))) || web)
            && action.controls_media_item()
        {
            let Some(revision) = self.presented_item_revision else {
                return;
            };
            Some(revision)
        } else {
            None
        };
        let completion = receipt.unwrap_or_else(|| {
            let client = self.playback.client();
            match item_revision {
                Some(revision) => client.queue_for_item(action, source, revision),
                // A desktop transition targets a device axis and works with
                // Serial alone. Managed requests keep their explicit source scope.
                None if matches!(action, PlaybackAction::AxisTransition { .. }) => {
                    client.queue(action)
                }
                None => client.queue_for_source(action, source),
            }
        });
        let completion = match completion {
            Ok(completion) => completion,
            Err(error) => {
                self.errors.report(error.to_string().into());
                cx.notify();
                return;
            }
        };
        if let Some((time, force_seek)) = position {
            self.plugins
                .read(cx)
                .publish_position(source, time, force_seek);
        }
        if let Some(resource) = resource {
            if resource != self.repository_media {
                self.script_catalog = None;
            }
            self.repository_media = resource;
        }
        cx.spawn(async move |this, cx| {
            let result = completion.wait().await;
            if result.is_ok() && script_search.is_none() {
                return;
            }
            let _ = this.update(cx, |this, cx| match result {
                Err(error) => {
                    this.errors.report(error.to_string().into());
                    cx.notify();
                }
                Ok(()) => {
                    if let Some((revision, media, scripts)) = script_search
                        && revision == this.script_revision
                        && this.playback_source() == source
                    {
                        this.plugins.read(cx).publish_script_search(
                            (source != 0).then_some(source),
                            media,
                            scripts,
                        );
                    }
                }
            });
        })
        .detach();
    }

    fn update_desktop<R>(
        desktop: &WeakEntity<Self>,
        cx: &mut AsyncWindowContext,
        update: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) -> R,
    ) -> Option<R> {
        let desktop = desktop.upgrade()?;
        // A popup that reads Player can become its most recently used window.
        // Use the desktop window captured when this task was started.
        cx.update(|window, cx| desktop.update(cx, |player, cx| update(player, window, cx)))
            .ok()
    }

    fn watch_playback(&mut self, window: &Window, cx: &mut Context<Self>) {
        let mut updates = self.playback.client().subscribe();
        cx.spawn_in(window, async move |this, cx| {
            while let Ok(snapshot) = updates.next().await {
                if Self::update_desktop(&this, cx, |player, window, cx| {
                    if player.apply_playback(&snapshot, window, cx) {
                        cx.notify();
                    }
                })
                .is_none()
                {
                    break;
                }
            }
        })
        .detach();

        let mut status = self.playback.client().subscribe_status();
        cx.spawn(async move |this, cx| {
            while let Ok(status) = status.next().await {
                if let PlaybackStatus::Failed(error) = status {
                    let _ = this.update(cx, |this, cx| {
                        this.errors.report(error.into());
                        cx.notify();
                    });
                    break;
                }
            }
        })
        .detach();

        if let Some(mut controls) = self.playback.take_controls() {
            cx.spawn(async move |this, cx| {
                while let Some(message) = controls.recv().await {
                    if this
                        .update(cx, |this, cx| {
                            if this.generation == message.generation
                                && this.connection == Connection::Connected
                            {
                                this.send_control(message.control, message.item_revision, cx);
                            }
                        })
                        .is_err()
                    {
                        break;
                    }
                }
            })
            .detach();
        }
    }

    fn apply_playback(
        &mut self,
        snapshot: &PlaybackSnapshot,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let media_changed = !same_resource(&self.media_resource, &snapshot.resource);
        if media_changed {
            self.timeline.clear_preview();
        }
        // Keep a current model for actions even when nothing on screen changed.
        let previous_loop = self.media_navigation.media_loop;
        // The modern page is cached; its live layer draws the values, the
        // scrubber and the time, so playback alone redraws only that layer.
        let modern = Interface::get(cx).settings.style == ui::InterfaceStyle::Modern;
        let mut live = false;
        let mut redraw = media_changed
            || self.presented_item_revision != snapshot.item_revision
            || previous_loop.start() != snapshot.media_loop.start()
            || previous_loop.end() != snapshot.media_loop.end();
        if self.cursor.to_bits() != snapshot.position.to_bits()
            && let Some(duration) = self.media.duration
        {
            let markers = self
                .markers
                .read(cx)
                .cursor_moved(snapshot.position, duration, window);
            if modern {
                use ui::modern::{time_template, transport_time};
                let time = |cursor| transport_time(cursor, self.media.duration);
                redraw |= self.timeline.previewing()
                    || time_template(&time(self.cursor)) != time_template(&time(snapshot.position));
                live |= markers
                    || self
                        .timeline
                        .scrubber_moved(snapshot.position, duration, window)
                    || time(self.cursor) != time(snapshot.position);
            } else {
                redraw |= markers
                    || self
                        .timeline
                        .cursor_moved(snapshot.position, duration, window);
            }
        }
        self.cursor = snapshot.position;
        self.presented_item_revision = snapshot.item_revision;
        self.media_navigation.media_loop = snapshot.media_loop;
        self.media_resource.clone_from(&snapshot.resource);
        for axis in &mut self.axes {
            if let Some(state) = snapshot.axis(axis.id) {
                redraw |= !same_resource(&axis.resource, &state.script)
                    || axis.state.is_speed_limited != state.state.is_speed_limited
                    || axis.state.is_smart_limited != state.state.is_smart_limited
                    || (!modern
                        && axis.state.sync_time.to_bits() != state.state.sync_time.to_bits())
                    || (!modern
                        && self.values_expanded
                        && values::bar_changed(axis.state, state.state))
                    || axis.provider_configuration != state.provider_configuration
                    || !same_resource(&axis.looping_file, &state.looping_file)
                    || !same_resource(&axis.looping_script, &state.looping_script)
                    || !same_resource(&axis.curve_points, &state.curve_points)
                    || axis.curve_time.to_bits() != state.curve_time.to_bits();
                live |= modern
                    && (axis.state.value.to_bits() != state.state.value.to_bits()
                        || axis.state.speed.to_bits() != state.state.speed.to_bits()
                        || axis.state.sync_time.to_bits() != state.state.sync_time.to_bits());
                axis.resource.clone_from(&state.script);
                axis.state = state.state;
                // The owner shares unchanged settings. Float fields prevent the
                // standard Arc comparison from taking its identity shortcut.
                if !Arc::ptr_eq(&axis.settings, &state.settings) && axis.settings != state.settings
                {
                    axis.motion
                        .sync_inputs(&axis.settings, &state.settings, window, cx);
                    redraw = true;
                }
                axis.settings.clone_from(&state.settings);
                axis.provider_configuration = state.provider_configuration;
                axis.looping_file.clone_from(&state.looping_file);
                axis.looping_script.clone_from(&state.looping_script);
                axis.curve_points.clone_from(&state.curve_points);
                axis.curve_time = state.curve_time;
            }
        }
        if let Some(revision) = snapshot.item_revision {
            self.publish_internal_duration(revision, snapshot.playlist_duration, cx);
        }
        if live && !redraw {
            self.notify_live(cx);
        }
        redraw
    }

    fn send_control(
        &mut self,
        control: playback::SourceControl,
        item_revision: Option<u64>,
        cx: &mut Context<Self>,
    ) {
        use playback::SourceControl;

        let task = match self.session.as_ref() {
            Some(SourceSession::Mpv(session)) => {
                let client = session.client();
                let reply = match control {
                    // A cleared native shortcut would otherwise tell mpv to load
                    // an empty file. Some mpv configurations quit on that error.
                    SourceControl::Path(path) if path.as_str() == Some("") => return,
                    SourceControl::Path(path) => client.queue_load_native(path),
                    SourceControl::Seek(time) => client.queue_seek_time(time),
                    SourceControl::PlayPause(playing) => client.queue_pause(!playing),
                    SourceControl::Speed(speed) => client.queue_speed(speed),
                };
                spawn_reply(&self.runtime, reply, |reply| reply.wait())
            }
            Some(SourceSession::Ofs(session)) => {
                let reply = session.client().queue(match control {
                    SourceControl::Path(_) => return,
                    SourceControl::Seek(time) => OfsControl::Seek(time),
                    SourceControl::PlayPause(playing) => OfsControl::Play(playing),
                    SourceControl::Speed(speed) => OfsControl::Speed(speed),
                });
                spawn_reply(&self.runtime, reply, |reply| reply.wait())
            }
            Some(SourceSession::Vlc(session)) => {
                let reply = session.client().queue(match control {
                    SourceControl::Path(path) => {
                        VlcControl::Path(path.to_utf8_lossy().into_owned())
                    }
                    SourceControl::Seek(time) => VlcControl::Seek(time),
                    SourceControl::PlayPause(playing) => VlcControl::Play(playing),
                    SourceControl::Speed(speed) => VlcControl::Speed(speed),
                });
                spawn_reply(&self.runtime, reply, |reply| reply.wait())
            }
            Some(SourceSession::Mpc(session)) => {
                let reply = session.client().queue(match control {
                    SourceControl::Path(path) => {
                        MpcControl::Path(path.to_utf8_lossy().into_owned())
                    }
                    SourceControl::Seek(time) => MpcControl::Seek(time),
                    SourceControl::PlayPause(playing) => MpcControl::Play(playing),
                    SourceControl::Speed(_) => return,
                });
                spawn_reply(&self.runtime, reply, |reply| reply.wait())
            }
            Some(SourceSession::DeoVr(session)) => {
                let reply = session.client().queue(match control {
                    SourceControl::Path(path) => {
                        DeoVrControl::Path(path.to_utf8_lossy().into_owned())
                    }
                    SourceControl::Seek(time) => DeoVrControl::Seek(time),
                    SourceControl::PlayPause(playing) => DeoVrControl::Play(playing),
                    SourceControl::Speed(speed) => DeoVrControl::Speed(speed),
                });
                spawn_reply(&self.runtime, reply, |reply| reply.wait())
            }
            Some(SourceSession::Server(session)) => {
                let Some(item_revision) = item_revision else {
                    return;
                };
                let plex = self.current_kind() == Some(SourceKind::Plex);
                let reply = session.client().queue_at(
                    match control {
                        SourceControl::Path(_) => return,
                        SourceControl::Seek(time) => ServerControl::Seek(time),
                        SourceControl::PlayPause(playing) => ServerControl::Play(playing),
                        SourceControl::Speed(_speed) => return,
                    },
                    item_revision,
                );
                self.runtime.spawn(async move {
                    let result = match reply {
                        Ok(reply) => reply.wait().await,
                        Err(error) => Err(error),
                    };
                    match result {
                        Err(
                            ServerError::NoSession
                            | ServerError::UnsupportedControl
                            | ServerError::StaleSession,
                        ) if plex => Ok(()),
                        result => result.map_err(|error| error.to_string()),
                    }
                })
            }
            #[cfg(unix)]
            Some(SourceSession::Web(session)) => {
                use rfp_adapters::sources::web::WebControl;
                let control = match control {
                    SourceControl::Path(path) => {
                        WebControl::Navigate(path.to_utf8_lossy().into_owned())
                    }
                    SourceControl::Seek(time) => WebControl::Seek(time),
                    SourceControl::PlayPause(playing) => WebControl::Play(playing),
                    SourceControl::Speed(speed) => WebControl::Speed(speed),
                };
                if let Err(error) = session.client().send_at(item_revision, control) {
                    self.errors.report(error.to_string().into());
                    cx.notify();
                }
                return;
            }
            Some(SourceSession::Internal(_)) => {
                let request = match control {
                    SourceControl::Path(path) => Some((
                        InternalControl::ChangePath(Some(PathBuf::from(
                            path.to_utf8_lossy().as_ref(),
                        ))),
                        None,
                    )),
                    SourceControl::Seek(time) => {
                        item_revision.map(|revision| (InternalControl::Seek(time), Some(revision)))
                    }
                    // These controls follow a preceding playlist change on the
                    // same source. Item revisions still protect computed seeks.
                    SourceControl::PlayPause(playing) => {
                        Some((InternalControl::Play(playing), None))
                    }
                    SourceControl::Speed(speed) => Some((InternalControl::Speed(speed), None)),
                };
                if let Some((control, revision)) = request {
                    self.internal_control_for_item(control, revision, cx);
                }
                return;
            }
            Some(SourceSession::Whirligig(_) | SourceSession::Edi(_)) | None => return,
        };
        let generation = self.generation;
        cx.spawn(async move |this, cx| {
            if let Err(error) = task_result(task.await) {
                let _ = this.update(cx, |this, cx| {
                    if this.generation == generation {
                        this.errors.report(error.into());
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }

    fn server_controls_available(&self, control: ServerControl) -> bool {
        #[cfg(unix)]
        if self.current_kind() == Some(SourceKind::Web) {
            return matches!(&self.session, Some(SourceSession::Web(session)) if
                session.client().revision().is_some_and(|revision| Some(revision) == self.presented_item_revision));
        }
        if self.current_kind() != Some(SourceKind::Plex) {
            return true;
        }
        matches!(&self.session, Some(SourceSession::Server(session)) if session.client().can_control(control))
    }

    fn seek_time(&mut self, time: TimeSpan, cx: &mut Context<Self>) {
        if self.server_controls_available(ServerControl::Seek(time)) {
            self.playback_command(PlaybackAction::SeekTime(time.seconds()), cx);
        }
    }
}

#[cfg(unix)]
fn default_endpoint() -> &'static str {
    "/tmp/mpv.sock"
}
#[cfg(windows)]
fn default_endpoint() -> &'static str {
    r"\\.\pipe\rustyfunplayer-mpv"
}

fn display_text(text: &ClrString) -> SharedString {
    match text.utf8_arc() {
        Some(text) => text.into(),
        None => text.to_utf8_lossy().into_owned().into(),
    }
}

/// Waits off GPUI for a queued control's reply. Admission and reply failures
/// are both reported as text.
fn spawn_reply<R, T, E, F>(
    runtime: &Handle,
    reply: Result<R, E>,
    wait: impl FnOnce(R) -> F + Send + 'static,
) -> tokio::task::JoinHandle<Result<(), String>>
where
    R: Send + 'static,
    E: std::fmt::Display + Send + 'static,
    F: Future<Output = Result<T, E>> + Send,
{
    runtime.spawn(async move {
        wait(reply.map_err(|error| error.to_string())?)
            .await
            .map(|_| ())
            .map_err(|error| error.to_string())
    })
}

fn task_result<T, E: std::fmt::Display>(
    result: Result<Result<T, E>, tokio::task::JoinError>,
) -> Result<T, String> {
    result
        .map_err(|error| error.to_string())?
        .map_err(|error| error.to_string())
}
