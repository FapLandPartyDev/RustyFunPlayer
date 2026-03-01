//! The listed media sources: adding, naming and removing them. Index 0 of a
//! kind keeps its settings when removed; an added source is deleted with its
//! settings, like an added output.

use crate::app::widgets::modal::Modal;
use std::path::Path;

use gpui::{
    App, AppContext, Context, Focusable, SharedString, Subscription, Window, div, prelude::*, px,
};
use gpui_component::input::{Input, InputState};

use crate::i18n::tr;

use super::{
    DesktopSettings, Player, TcpSourcePanel,
    media_server::{ServerPanel, ServerSettings},
    ofs::OfsPanel,
    settings::{
        OfsSettings, SourceId, SourceInstances, SourceKind, TcpSourceSettings, VlcSettings,
    },
    source,
    vlc::VlcPanel,
};

/// Saved settings of one source with instances.
pub(super) enum InstanceSettings {
    Ofs(OfsSettings),
    Vlc(VlcSettings),
    Tcp(TcpSourceSettings),
    Server(ServerSettings),
}

impl InstanceSettings {
    /// The settings of a newly added source of `kind`.
    fn new(kind: SourceKind) -> Option<Self> {
        Some(match kind {
            SourceKind::Ofs | SourceKind::FapLand => Self::Ofs(OfsSettings {
                visible: true,
                ..OfsSettings::default()
            }),
            SourceKind::Vlc => Self::Vlc(VlcSettings {
                visible: true,
                ..VlcSettings::default()
            }),
            SourceKind::Mpc
            | SourceKind::Whirligig
            | SourceKind::DeoVr
            | SourceKind::HereSphere => Self::Tcp(TcpSourceSettings {
                visible: true,
                ..TcpSourceSettings::default()
            }),
            SourceKind::Emby | SourceKind::Jellyfin | SourceKind::Plex => {
                let mut settings = if kind == SourceKind::Plex {
                    ServerSettings::plex_default()
                } else {
                    ServerSettings::default()
                };
                settings.visible = true;
                Self::Server(settings)
            }
            // One IVE bridge runs, so its source has no instances.
            SourceKind::IntifaceRelay
            | SourceKind::VirtualSerial
            | SourceKind::TcodeNetwork
            | SourceKind::Mpv
            | SourceKind::Internal
            | SourceKind::Edi
            | SourceKind::Ive => {
                return None;
            }
            #[cfg(unix)]
            SourceKind::Web => return None,
        })
    }

    /// Every primary source and saved instance with a settings panel, with
    /// its settings.
    pub(super) fn take_from(settings: &mut DesktopSettings) -> Vec<(SourceId, Self)> {
        let primaries = [
            (
                SourceKind::Ofs,
                Self::Ofs(std::mem::take(&mut settings.ofs)),
            ),
            (
                SourceKind::FapLand,
                Self::Ofs(std::mem::take(&mut settings.fapland)),
            ),
            (
                SourceKind::Ive,
                Self::Ofs(std::mem::take(&mut settings.ive_source)),
            ),
            (
                SourceKind::Vlc,
                Self::Vlc(std::mem::take(&mut settings.vlc)),
            ),
            (
                SourceKind::Mpc,
                Self::Tcp(std::mem::take(&mut settings.mpc)),
            ),
            (
                SourceKind::Whirligig,
                Self::Tcp(std::mem::take(&mut settings.whirligig)),
            ),
            (
                SourceKind::DeoVr,
                Self::Tcp(std::mem::take(&mut settings.deovr)),
            ),
            (
                SourceKind::HereSphere,
                Self::Tcp(std::mem::take(&mut settings.heresphere)),
            ),
            (
                SourceKind::Emby,
                Self::Server(std::mem::take(&mut settings.emby)),
            ),
            (
                SourceKind::Jellyfin,
                Self::Server(std::mem::take(&mut settings.jellyfin)),
            ),
            (
                SourceKind::Plex,
                Self::Server(std::mem::take(&mut settings.plex)),
            ),
        ]
        .map(|(kind, settings)| (SourceId::from(kind), settings));
        let instances = Self::take_all(&mut settings.source_instances);
        primaries.into_iter().chain(instances).collect()
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    pub(super) const fn visible(&self) -> bool {
        match self {
            Self::Ofs(settings) => settings.visible,
            Self::Vlc(settings) => settings.visible,
            Self::Tcp(settings) => settings.visible,
            Self::Server(settings) => settings.visible,
        }
    }

    /// Whether the panel of `source` would refuse the endpoint in these
    /// settings.
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    pub(super) fn invalid_endpoint(&self, source: SourceId) -> bool {
        match self {
            Self::Ofs(settings) => {
                !settings.endpoint.contains("://")
                    || rfp_adapters::sources::ofs::normalize_endpoint(&settings.endpoint).is_err()
            }
            Self::Vlc(settings) => {
                rfp_adapters::sources::vlc::normalize_endpoint(&settings.endpoint).is_err()
            }
            Self::Tcp(settings) => source
                .kind
                .tcp_source()
                .is_none_or(|tcp| tcp.normalize(&settings.endpoint).is_none()),
            Self::Server(settings) => !settings.valid_endpoint(),
        }
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    /// The settings as saved, for comparing them.
    pub(super) fn to_value(&self) -> serde_json::Value {
        match self {
            Self::Ofs(settings) => serde_json::to_value(settings),
            Self::Vlc(settings) => serde_json::to_value(settings),
            Self::Tcp(settings) => serde_json::to_value(settings),
            Self::Server(settings) => serde_json::to_value(settings),
        }
        .unwrap_or_default()
    }

    /// Every saved instance with its settings.
    fn take_all(instances: &mut SourceInstances) -> Vec<(SourceId, Self)> {
        fn take<T>(
            kind: SourceKind,
            map: &mut std::collections::BTreeMap<usize, T>,
            wrap: fn(T) -> InstanceSettings,
        ) -> impl Iterator<Item = (SourceId, InstanceSettings)> {
            std::mem::take(map)
                .into_iter()
                .map(move |(index, settings)| (SourceId::new(kind, index), wrap(settings)))
        }
        take(SourceKind::Ofs, &mut instances.ofs, Self::Ofs)
            .chain(take(SourceKind::FapLand, &mut instances.fapland, Self::Ofs))
            .chain(take(SourceKind::Vlc, &mut instances.vlc, Self::Vlc))
            .chain(take(SourceKind::Mpc, &mut instances.mpc, Self::Tcp))
            .chain(take(
                SourceKind::Whirligig,
                &mut instances.whirligig,
                Self::Tcp,
            ))
            .chain(take(SourceKind::DeoVr, &mut instances.deovr, Self::Tcp))
            .chain(take(
                SourceKind::HereSphere,
                &mut instances.heresphere,
                Self::Tcp,
            ))
            .chain(take(SourceKind::Emby, &mut instances.emby, Self::Server))
            .chain(take(
                SourceKind::Jellyfin,
                &mut instances.jellyfin,
                Self::Server,
            ))
            .chain(take(SourceKind::Plex, &mut instances.plex, Self::Server))
            .collect()
    }
}

/// The settings panel of one source with instances.
pub(super) enum SourcePanel {
    Ofs(OfsPanel),
    Vlc(VlcPanel),
    Tcp(TcpSourcePanel),
    Server(ServerPanel),
}

impl SourcePanel {
    /// The panel of `id` with the observers of its fields. `None` if the
    /// settings belong to another kind.
    pub(super) fn new(
        id: SourceId,
        settings: InstanceSettings,
        profile: &Path,
        window: &mut Window,
        cx: &mut Context<Player>,
    ) -> Option<(Self, Vec<Subscription>)> {
        Some(match (settings, id.kind) {
            (InstanceSettings::Ofs(settings), kind) if kind.ofs() => {
                let panel = OfsPanel::new(settings, window, cx);
                let observers = [&panel.host, &panel.port]
                    .map(|input| source::redraw_endpoint(input, cx))
                    .into();
                (Self::Ofs(panel), observers)
            }
            (InstanceSettings::Vlc(settings), SourceKind::Vlc) => {
                let panel = VlcPanel::new(id.index, settings, profile.to_path_buf(), window, cx);
                let observers = panel.subscribe(window, cx).into();
                (Self::Vlc(panel), observers)
            }
            (InstanceSettings::Tcp(settings), kind) => {
                let panel = TcpSourcePanel::new(kind.tcp_source()?, settings, window, cx);
                let observers = panel.subscribe(cx).into();
                (Self::Tcp(panel), observers)
            }
            (InstanceSettings::Server(settings), kind) if kind.server().is_some() => {
                let panel = ServerPanel::new(id, settings, profile.to_path_buf(), window, cx);
                let observers = panel.subscribe(window, cx).into();
                (Self::Server(panel), observers)
            }
            _ => return None,
        })
    }
}

/// The label of a source without a given name: its kind, numbered from the
/// second source of a kind on.
pub(super) fn default_label(id: SourceId) -> SharedString {
    if id.index == 0 {
        id.kind.title()
    } else {
        tr().msg_source_numbered(id.kind.title(), (id.index + 1).to_string())
            .into()
    }
}

impl Player {
    pub(super) fn source_is_visible(&self, source: SourceId) -> bool {
        self.source_tabs.contains(&source)
    }

    /// The kind of the connected or connecting source.
    pub(super) fn current_kind(&self) -> Option<SourceKind> {
        self.current_source.map(|source| source.kind)
    }

    /// The name shown for `source`.
    pub(super) fn source_label(&self, source: SourceId) -> SharedString {
        self.source_names
            .get(&source)
            .cloned()
            .unwrap_or_else(|| default_label(source))
    }

    /// The source of `kind` that a shortcut or an offer acts on: the
    /// connected one, else the selected one, else the first listed one, else
    /// the primary one.
    pub(super) fn source_of_kind(&self, kind: SourceKind) -> SourceId {
        [self.current_source, Some(self.selected_source)]
            .into_iter()
            .flatten()
            .find(|source| source.kind == kind)
            .or_else(|| {
                self.source_tabs
                    .iter()
                    .copied()
                    .find(|source| source.kind == kind)
            })
            .unwrap_or_else(|| kind.into())
    }

    /// Lists a source of `kind`: its primary source if that is not listed,
    /// otherwise a new one with default settings. Returns the listed source.
    pub(super) fn add_source(
        &mut self,
        kind: SourceKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<SourceId> {
        let primary = SourceId::from(kind);
        let source = if !self.source_is_visible(primary) {
            primary
        } else if kind.has_instances() {
            let index = self.next_source_index(kind);
            let source = SourceId::new(kind, index);
            let settings = InstanceSettings::new(kind)?;
            let profile = self.handy_profile.clone();
            let (panel, observers) = SourcePanel::new(source, settings, &profile, window, cx)?;
            self.insert_source_panel(source, panel, observers);
            source
        } else {
            return None;
        };
        self.list_source(source, cx);
        if kind.server().is_some() {
            self.restore_server_key(source, window, cx);
        }
        if kind == SourceKind::Vlc {
            self.restore_vlc_password(source.index, window, cx);
        }
        cx.notify();
        Some(source)
    }

    /// The lowest index no source of `kind` uses.
    fn next_source_index(&self, kind: SourceKind) -> usize {
        let used = |index: usize| match kind {
            SourceKind::Vlc => self.vlc.contains_key(&index),
            _ => {
                let id = SourceId::new(kind, index);
                self.ofs.contains_key(&id)
                    || self.tcp_sources.contains_key(&id)
                    || self.servers.contains_key(&id)
            }
        };
        (1..).find(|&index| !used(index)).unwrap_or(1)
    }

    pub(super) fn insert_source_panel(
        &mut self,
        source: SourceId,
        panel: SourcePanel,
        observers: Vec<Subscription>,
    ) {
        match panel {
            SourcePanel::Ofs(panel) => {
                self.ofs.insert(source, panel);
            }
            SourcePanel::Vlc(panel) => {
                self.vlc.insert(source.index, panel);
            }
            SourcePanel::Tcp(panel) => {
                self.tcp_sources.insert(source, panel);
            }
            SourcePanel::Server(panel) => {
                self.servers.insert(source, panel);
            }
        }
        self.source_subscriptions.insert(source, observers);
    }

    /// Adds `source` to the end of the list and selects it.
    pub(super) fn list_source(&mut self, source: SourceId, cx: &mut Context<Self>) {
        if self.source_is_visible(source) {
            self.selected_source = source;
            return;
        }
        self.source_tabs_scroll
            .scroll_to_item(self.source_tabs.len());
        self.source_tabs.push(source);
        self.source_focus
            .entry(source)
            .or_insert_with(|| cx.focus_handle());
        self.selected_source = source;
        self.set_primary_visible(source, true);
        if source.kind == SourceKind::VirtualSerial {
            self.set_virtual_serial(true, cx);
        }
        if source.kind == SourceKind::IntifaceRelay {
            self.set_intiface_relay(true, cx);
        }
        if source.kind == SourceKind::TcodeNetwork {
            self.set_tcode_network(true, cx);
        }
    }

    /// Removes `source` from the list. A connected source disconnects first.
    pub(super) fn remove_source(
        &mut self,
        source: SourceId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.connection.busy() || !self.source_is_visible(source) {
            return;
        }
        if self.current_source == Some(source) && self.session.is_some() {
            self.remove_source_after_disconnect = Some(source);
            self.disconnect_source(None, window, cx);
        } else {
            self.unlist_source(source);
        }
        cx.notify();
    }

    /// Takes `source` off the list. An added source is deleted.
    pub(super) fn unlist_source(&mut self, source: SourceId) {
        let Some(position) = self.source_tabs.iter().position(|&tab| tab == source) else {
            return;
        };
        self.source_tabs.remove(position);
        self.modern.forget_source(source);
        if self.selected_source == source {
            // Closing the active tab activates its left neighbor, or the
            // new first tab if the one at the left edge was closed.
            let next = position.saturating_sub(1);
            if let Some(&neighbor) = self.source_tabs.get(next) {
                self.selected_source = neighbor;
                self.source_tabs_scroll.scroll_to_item(next);
            } else {
                self.selected_source = SourceId::default();
            }
        }
        if source.index == 0 {
            self.set_primary_visible(source, false);
            return;
        }
        self.ofs.remove(&source);
        self.tcp_sources.remove(&source);
        if let Some(mut panel) = self.servers.remove(&source) {
            panel.invalidate_requests();
        }
        if source.kind == SourceKind::Vlc {
            self.vlc.remove(&source.index);
        }
        self.source_subscriptions.remove(&source);
        self.source_focus.remove(&source);
        self.source_names.remove(&source);
        self.source_launch.remove(&source);
        self.source_icons.remove(&source);
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    /// Why the settings of `source` cannot change now, if they cannot.
    pub(super) fn source_settings_locked(&self, source: SourceId) -> Option<String> {
        if self.connection.busy() {
            return Some("Wait until the source connection has settled".into());
        }
        (self.current_source == Some(source) && self.connection != super::Connection::Disconnected)
            .then(|| format!("Disconnect source {} first", source.key()))
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    /// Applies saved settings to `source` as its fields and shortcuts would,
    /// and lists or removes it to match their visibility. `None` removes an
    /// added source. A source must be disconnected; see
    /// [`Self::source_settings_locked`].
    pub(super) fn configure_source(
        &mut self,
        source: SourceId,
        settings: Option<InstanceSettings>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let settings = match settings {
            Some(settings) if settings.visible() => settings,
            hidden => {
                if let Some(settings) = hidden.filter(|_| source.index == 0) {
                    self.apply_source_settings(source, settings, window, cx);
                }
                self.remove_source(source, window, cx);
                return;
            }
        };
        let added = !self.source_is_visible(source);
        let exists = match source.kind {
            SourceKind::Vlc => self.vlc.contains_key(&source.index),
            _ => {
                self.ofs.contains_key(&source)
                    || self.tcp_sources.contains_key(&source)
                    || self.servers.contains_key(&source)
            }
        };
        if exists {
            self.apply_source_settings(source, settings, window, cx);
        } else {
            let profile = self.handy_profile.clone();
            let Some((panel, observers)) = SourcePanel::new(source, settings, &profile, window, cx)
            else {
                return;
            };
            self.insert_source_panel(source, panel, observers);
        }
        if added {
            self.list_source(source, cx);
            if source.kind.server().is_some() {
                self.restore_server_key(source, window, cx);
            }
            if source.kind == SourceKind::Vlc {
                self.restore_vlc_password(source.index, window, cx);
            }
        }
        cx.notify();
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    fn apply_source_settings(
        &mut self,
        source: SourceId,
        settings: InstanceSettings,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match settings {
            InstanceSettings::Ofs(settings) => {
                if let Some(panel) = self.ofs.get_mut(&source) {
                    panel.settings.force_seek = settings.force_seek;
                    panel.settings.auto_connect = settings.auto_connect;
                    panel.set_endpoint(&settings.endpoint, window, cx);
                }
            }
            InstanceSettings::Vlc(settings) => {
                if let Some(panel) = self.vlc.get_mut(&source.index) {
                    panel.settings.auto_connect = settings.auto_connect;
                }
                self.set_vlc_endpoint(source.index, &settings.endpoint, window, cx);
            }
            InstanceSettings::Tcp(settings) => {
                if let Some(panel) = self.tcp_sources.get_mut(&source) {
                    panel.settings.auto_connect = settings.auto_connect;
                    panel.set_endpoint(&settings.endpoint, window, cx);
                }
            }
            InstanceSettings::Server(settings) => {
                self.apply_server_settings(source, settings, window, cx);
            }
        }
    }

    /// Keeps the saved membership of a primary source in its settings.
    fn set_primary_visible(&mut self, source: SourceId, visible: bool) {
        if source.index != 0 {
            return;
        }
        match source.kind {
            SourceKind::VirtualSerial => {
                self.inputs.settings.virtual_serial.enabled = visible;
                if !visible {
                    self.inputs.stop_serial();
                }
            }
            SourceKind::IntifaceRelay => {
                self.inputs.settings.intiface_relay.enabled = visible;
                if !visible {
                    self.inputs.stop_relay();
                }
            }
            SourceKind::TcodeNetwork => {
                self.inputs.settings.tcode_network.enabled = visible;
                if !visible {
                    self.inputs.stop_network();
                }
            }
            SourceKind::Mpv => self.source_visible = visible,
            SourceKind::Ofs | SourceKind::FapLand | SourceKind::Ive => {
                if let Some(panel) = self.ofs.get_mut(&source) {
                    panel.settings.visible = visible;
                }
            }
            SourceKind::Vlc => {
                if let Some(panel) = self.vlc.get_mut(&0) {
                    panel.settings.visible = visible;
                }
            }
            SourceKind::Mpc
            | SourceKind::Whirligig
            | SourceKind::DeoVr
            | SourceKind::HereSphere => {
                if let Some(panel) = self.tcp_sources.get_mut(&source) {
                    panel.settings.visible = visible;
                }
            }
            SourceKind::Edi => self.edi.settings.visible = visible,
            SourceKind::Internal => self.internal.settings.visible = visible,
            SourceKind::Emby | SourceKind::Jellyfin | SourceKind::Plex => {
                if let Some(panel) = self.servers.get_mut(&source) {
                    panel.settings.visible = visible;
                    if !visible {
                        panel.invalidate_requests();
                    }
                }
            }
            #[cfg(unix)]
            SourceKind::Web => self.web.visible = visible,
        }
    }

    /// Names `source`. An empty name restores its default label.
    pub(super) fn rename_source(&mut self, source: SourceId, name: &str, cx: &mut Context<Self>) {
        let name = name.trim();
        if name.is_empty() || name == default_label(source).as_ref() {
            self.source_names.remove(&source);
        } else {
            self.source_names.insert(source, name.to_owned().into());
        }
        cx.notify();
    }

    /// Asks for a new name of `source`.
    pub(super) fn open_rename_source(
        &self,
        source: SourceId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let current = self.source_label(source);
        let placeholder = default_label(source);
        let field = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(current.clone())
                .placeholder(placeholder)
        });
        field.focus_handle(cx).focus(window, cx);
        let player = cx.entity().downgrade();
        window.open_alert_modal(cx, move |dialog, _, _| {
            let field = field.clone();
            let player = player.clone();
            dialog
                .centered()
                .width(px(360.0))
                .title(tr().msg_source_rename_title(&current))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .child(
                            Input::new(&field)
                                .w_full()
                                .aria_label(tr().msg_source_name()),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .opacity(0.7)
                                .child(tr().msg_source_rename_hint()),
                        ),
                )
                .confirm()
                .ok_text(tr().msg_common_rename())
                .ok_variant(Default::default())
                .on_ok(move |_, _, cx| {
                    let name = field.read(cx).value().to_string();
                    let _ = player.update(cx, |player, cx| player.rename_source(source, &name, cx));
                    true
                })
        });
    }
}

impl Player {
    pub(super) fn saved_ofs(&self, source: SourceId, cx: &App) -> OfsSettings {
        self.ofs
            .get(&source)
            .map_or_else(OfsSettings::default, |panel| panel.saved_settings(cx))
    }

    pub(super) fn saved_vlc(&self, index: usize, cx: &App) -> VlcSettings {
        self.vlc
            .get(&index)
            .map_or_else(VlcSettings::default, |panel| panel.saved_settings(cx))
    }

    pub(super) fn saved_tcp_source(&self, source: SourceId, cx: &App) -> TcpSourceSettings {
        self.tcp_sources
            .get(&source)
            .map_or_else(TcpSourceSettings::default, |panel| panel.saved_settings(cx))
    }

    pub(super) fn saved_server(&self, source: SourceId) -> ServerSettings {
        self.servers.get(&source).map_or_else(
            || match source.kind {
                SourceKind::Plex => ServerSettings::plex_default(),
                _ => ServerSettings::default(),
            },
            ServerPanel::settings,
        )
    }

    /// Settings of every added source beyond the primary ones.
    pub(super) fn saved_source_instances(&self, cx: &App) -> SourceInstances {
        let mut instances = SourceInstances::default();
        for &source in self.source_tabs.iter().filter(|source| source.index != 0) {
            let index = source.index;
            match source.kind {
                SourceKind::Ofs => {
                    instances.ofs.insert(index, self.saved_ofs(source, cx));
                }
                SourceKind::FapLand => {
                    instances.fapland.insert(index, self.saved_ofs(source, cx));
                }
                SourceKind::Vlc => {
                    instances.vlc.insert(index, self.saved_vlc(index, cx));
                }
                SourceKind::Mpc => {
                    instances
                        .mpc
                        .insert(index, self.saved_tcp_source(source, cx));
                }
                SourceKind::Whirligig => {
                    instances
                        .whirligig
                        .insert(index, self.saved_tcp_source(source, cx));
                }
                SourceKind::DeoVr => {
                    instances
                        .deovr
                        .insert(index, self.saved_tcp_source(source, cx));
                }
                SourceKind::HereSphere => {
                    instances
                        .heresphere
                        .insert(index, self.saved_tcp_source(source, cx));
                }
                SourceKind::Emby => {
                    instances.emby.insert(index, self.saved_server(source));
                }
                SourceKind::Jellyfin => {
                    instances.jellyfin.insert(index, self.saved_server(source));
                }
                SourceKind::Plex => {
                    instances.plex.insert(index, self.saved_server(source));
                }
                SourceKind::IntifaceRelay
                | SourceKind::VirtualSerial
                | SourceKind::TcodeNetwork
                | SourceKind::Mpv
                | SourceKind::Internal
                | SourceKind::Edi
                | SourceKind::Ive => {}
                #[cfg(unix)]
                SourceKind::Web => {}
            }
        }
        instances
    }
}

impl SourceId {
    /// A distinct element ID for `name` of this source.
    pub(super) fn element_id(self, name: &str) -> gpui::ElementId {
        gpui::ElementId::Name(format!("{name}-{}", self.key()).into())
    }
}

impl Player {
    /// Lists the first source of `kind`, or removes it when listed.
    pub(super) fn toggle_primary_source(
        &mut self,
        kind: SourceKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.connection.busy() {
            return;
        }
        let primary = SourceId::from(kind);
        if self.source_is_visible(primary) {
            self.remove_source(primary, window, cx);
        } else {
            self.add_source(kind, window, cx);
        }
    }
}
