//! Validated desktop settings and versioned upgrades.

use rfp_adapters::script_directory::LocalRepositorySettings;
use rfp_core::axis::AxisId;
use rfp_core::media::modifier::MediaPathModifier;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    io,
    path::PathBuf,
};

use super::{media_navigation::AutoSkipSettings, sync_settings::SyncPreferences};

mod migration;
mod motion;
mod network;
mod serial_line;
mod speed_limit;
pub use motion::MotionSettings;
pub use network::NetworkSettings;
pub(super) use network::{NetworkAddress, NetworkInstances};
use network::{
    deserialize_network_instances, deserialize_pipe_settings, deserialize_tcp_settings,
    deserialize_udp_settings, deserialize_websocket_settings,
};
pub(super) use serial_line::{SerialHandshake, SerialLine, SerialParity, SerialStopBits};

pub(super) const SETTINGS_SCHEMA: u32 = 20261124;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct DesktopSettings {
    pub schema: u32,
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    pub(crate) mcp_enabled: bool,
    pub(crate) logging: crate::logging::Preferences,
    /// The interface language: `system`, or a translated language such as
    /// `zh-Hans`.
    pub(crate) language: crate::i18n::Preference,
    /// How numbers, dates and times are written: `system`, or a BCP 47 locale
    /// such as `fr-FR`.
    pub(crate) regional_format: crate::i18n::Preference,
    pub(crate) theme: super::theme::ThemeSettings,
    pub(crate) interface: super::ui::InterfaceSettings,
    pub(crate) orientation: AppOrientation,
    pub(crate) window_location: super::window_location::WindowLocation,
    pub(crate) always_on_top: bool,
    pub(crate) allow_window_resize: bool,
    pub(crate) throttle_background_fps: bool,
    pub(crate) window_height: Option<f32>,
    pub(super) error_display: super::errors::ErrorDisplay,
    pub source_visible: bool,
    pub(super) devices: super::device_catalog::DeviceCatalog,
    pub source_expanded: bool,
    pub axis_expanded: bool,
    pub values_expanded: bool,
    pub(super) sync: SyncPreferences,
    pub media_expanded: bool,
    pub global_offset: f64,
    pub(super) auto_skip: AutoSkipSettings,
    pub(super) media_path_modifiers: Vec<MediaPathModifier>,
    pub mpv_endpoint: String,
    pub mpv_executable: Option<PathBuf>,
    pub mpv_arguments: String,
    pub mpv_auto_connect: bool,
    pub mpv_auto_start: bool,
    pub per_integration_device_range: bool,
    pub(super) integration_device_ranges: BTreeMap<RangeProfile, Vec<IntegrationOutputRange>>,
    /// The motion provider each axis plays without a script, remembered with
    /// the device ranges of each integration. `null` is no motion.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub(super) integration_motion_providers: BTreeMap<RangeProfile, IntegrationMotionProviders>,
    pub selected_source: SourceKind,
    pub(super) selected_source_index: usize,
    /// Names given to sources in place of their default label.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub(super) source_names: BTreeMap<SourceId, String>,
    /// How the mixer's Source page starts the app of a source before
    /// connecting it. A source without an entry uses its found default.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub(super) source_launch: BTreeMap<SourceId, SourceLaunch>,
    /// Image files shown on the mixer's Source page in place of a source's
    /// own icon.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub(super) source_icons: BTreeMap<SourceId, PathBuf>,
    /// The order the user arranged the listed sources in on the mixer's
    /// Source page. Listed sources missing from it follow by kind.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(super) source_order: Vec<SourceId>,
    pub source_scan: ScanSettings,
    pub output_scan: ScanSettings,
    pub script_repository: LocalRepositorySettings,
    pub(super) stash_repository: rfp_adapters::library::catalog::StashSettings,
    pub(super) xbvr_repository: rfp_adapters::library::catalog::XbvrSettings,
    pub(super) faptap_repository: rfp_adapters::library::catalog::FapTapSettings,
    pub ofs: OfsSettings,
    pub fapland: OfsSettings,
    /// The IVE source, which plays the IVE bridge's feed. `ive` holds the
    /// bridge's own settings.
    #[serde(deserialize_with = "OfsSettings::deserialize_ive")]
    pub ive_source: OfsSettings,
    pub vlc: VlcSettings,
    pub mpc: TcpSourceSettings,
    pub whirligig: TcpSourceSettings,
    pub deovr: TcpSourceSettings,
    pub heresphere: TcpSourceSettings,
    pub(super) edi: super::edi::EdiSettings,
    pub(super) funlink: super::funlink::FunlinkSettings,
    pub(super) ive: super::funlink::IveSettings,
    pub(super) inputs: super::inputs::InputSettings,
    pub(super) internal: super::internal::InternalDesktopSettings,
    pub(super) emby: super::media_server::ServerSettings,
    pub(super) jellyfin: super::media_server::ServerSettings,
    pub(super) plex: super::media_server::ServerSettings,
    #[cfg(unix)]
    pub(super) web: super::web_source::WebSettings,
    /// Added sources beyond the primary one of their kind.
    #[serde(skip_serializing_if = "SourceInstances::is_empty")]
    pub(super) source_instances: SourceInstances,
    pub inverted_axes: Vec<AxisId>,
    pub motion: BTreeMap<AxisId, MotionSettings>,
    pub serial: SerialSettings,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub(super) serial_instances: BTreeMap<usize, SerialSettings>,
    #[serde(default, deserialize_with = "deserialize_udp_settings")]
    pub udp: NetworkSettings,
    #[serde(
        default = "NetworkSettings::tcp",
        deserialize_with = "deserialize_tcp_settings"
    )]
    pub tcp: NetworkSettings,
    #[serde(
        default = "NetworkSettings::websocket",
        deserialize_with = "deserialize_websocket_settings"
    )]
    pub websocket: NetworkSettings,
    #[serde(
        default = "NetworkSettings::pipe",
        deserialize_with = "deserialize_pipe_settings"
    )]
    pub pipe: NetworkSettings,
    #[serde(
        default,
        deserialize_with = "deserialize_network_instances",
        skip_serializing_if = "NetworkInstances::is_empty"
    )]
    pub(super) network_instances: NetworkInstances<NetworkSettings>,
    pub recording: RecordingSettings,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub(super) recording_instances: BTreeMap<usize, RecordingSettings>,
    pub(super) buttplug: super::output::ButtplugSettings,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub(super) buttplug_instances: BTreeMap<usize, super::output::ButtplugSettings>,
    pub(super) handy: super::output::HandySettings,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub(super) handy_instances: BTreeMap<usize, super::output::HandySettings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) output_expanded: Option<bool>,
    pub selected_output: OutputKind,
    pub(super) selected_output_index: usize,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(super) output_order: Vec<OutputId>,
    pub heatmap: HeatmapSettings,
    pub(super) shortcuts: super::shortcuts::ShortcutSettings,
    pub plugin_views_expanded: bool,
    pub(super) updates: super::updates::UpdateSettings,
}

impl Default for DesktopSettings {
    fn default() -> Self {
        Self {
            schema: SETTINGS_SCHEMA,
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            mcp_enabled: true,
            logging: Default::default(),
            language: Default::default(),
            regional_format: Default::default(),
            theme: Default::default(),
            interface: Default::default(),
            orientation: AppOrientation::Vertical,
            window_location: Default::default(),
            always_on_top: false,
            allow_window_resize: false,
            throttle_background_fps: true,
            window_height: None,
            error_display: Default::default(),
            source_visible: false,
            devices: Default::default(),
            source_expanded: false,
            axis_expanded: false,
            values_expanded: false,
            sync: SyncPreferences::default(),
            media_expanded: false,
            global_offset: 0.0,
            auto_skip: AutoSkipSettings::default(),
            media_path_modifiers: Vec::new(),
            mpv_endpoint: super::default_endpoint().into(),
            mpv_executable: None,
            mpv_arguments: "--keep-open --pause".into(),
            mpv_auto_connect: false,
            mpv_auto_start: true,
            per_integration_device_range: false,
            integration_device_ranges: BTreeMap::new(),
            integration_motion_providers: BTreeMap::new(),
            selected_source: SourceKind::Mpv,
            selected_source_index: 0,
            source_names: BTreeMap::new(),
            source_order: Vec::new(),
            source_launch: BTreeMap::new(),
            source_icons: BTreeMap::new(),
            source_scan: ScanSettings::default(),
            output_scan: ScanSettings::default(),
            script_repository: LocalRepositorySettings::default(),
            stash_repository: Default::default(),
            xbvr_repository: Default::default(),
            faptap_repository: Default::default(),
            ofs: OfsSettings::default(),
            fapland: OfsSettings::default(),
            ive_source: OfsSettings::ive_default(),
            vlc: VlcSettings::default(),
            mpc: TcpSourceSettings::default(),
            whirligig: TcpSourceSettings::default(),
            deovr: TcpSourceSettings::default(),
            heresphere: TcpSourceSettings::default(),
            edi: Default::default(),
            funlink: Default::default(),
            ive: Default::default(),
            inputs: Default::default(),
            internal: super::internal::InternalDesktopSettings::default(),
            emby: super::media_server::ServerSettings::default(),
            jellyfin: super::media_server::ServerSettings::default(),
            plex: super::media_server::ServerSettings::plex_default(),
            #[cfg(unix)]
            web: Default::default(),
            source_instances: SourceInstances::default(),
            inverted_axes: Vec::new(),
            motion: BTreeMap::new(),
            serial: SerialSettings::default(),
            serial_instances: BTreeMap::new(),
            udp: NetworkSettings::default(),
            tcp: NetworkSettings::tcp(),
            websocket: NetworkSettings::websocket(),
            pipe: NetworkSettings::pipe(),
            network_instances: NetworkInstances::default(),
            recording: RecordingSettings::default(),
            recording_instances: BTreeMap::new(),
            buttplug: super::output::ButtplugSettings::default(),
            buttplug_instances: BTreeMap::new(),
            handy: super::output::HandySettings::default(),
            handy_instances: BTreeMap::new(),
            output_expanded: None,
            selected_output: OutputKind::Serial,
            selected_output_index: 0,
            output_order: Vec::new(),
            heatmap: HeatmapSettings::default(),
            shortcuts: super::shortcuts::ShortcutSettings::default(),
            plugin_views_expanded: false,
            updates: Default::default(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum AppOrientation {
    #[default]
    Vertical,
    Horizontal,
}

impl AppOrientation {
    pub(crate) const fn width(self) -> gpui::Pixels {
        gpui::px(match self {
            Self::Vertical => 600.0,
            Self::Horizontal => 1200.0,
        })
    }

    pub(super) fn label(self) -> String {
        match self {
            Self::Vertical => crate::i18n::tr().msg_app_orientation_vertical(),
            Self::Horizontal => crate::i18n::tr().msg_app_orientation_horizontal(),
        }
    }
}

#[derive(
    Clone, Copy, Debug, Default, Eq, Hash, PartialEq, Ord, PartialOrd, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum SourceKind {
    #[default]
    Mpv,
    Ofs,
    #[serde(rename = "fapland")]
    FapLand,
    Ive,
    Vlc,
    Mpc,
    Whirligig,
    #[serde(rename = "deovr")]
    DeoVr,
    #[serde(rename = "heresphere")]
    HereSphere,
    Internal,
    Emby,
    Jellyfin,
    Plex,
    #[cfg(unix)]
    Web,
    Edi,
    IntifaceRelay,
    VirtualSerial,
    TcodeNetwork,
}

impl From<rfp_adapters::sources::media_server::ServerKind> for SourceKind {
    fn from(kind: rfp_adapters::sources::media_server::ServerKind) -> Self {
        use rfp_adapters::sources::media_server::ServerKind;
        match kind {
            ServerKind::Emby => Self::Emby,
            ServerKind::Jellyfin => Self::Jellyfin,
            ServerKind::Plex => Self::Plex,
        }
    }
}

/// One listed source. Index 0 of every kind is its primary slot, kept in the
/// kind's own settings; other indexes are added instances. Saved as the
/// kind's settings name, followed by `:` and the index of an instance.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub(crate) struct SourceId {
    pub kind: SourceKind,
    pub index: usize,
}

impl From<SourceKind> for SourceId {
    fn from(kind: SourceKind) -> Self {
        Self { kind, index: 0 }
    }
}

impl SourceId {
    pub(super) const fn new(kind: SourceKind, index: usize) -> Self {
        Self { kind, index }
    }

    pub(super) fn key(self) -> String {
        let kind = serde_json::to_value(self.kind)
            .ok()
            .and_then(|kind| kind.as_str().map(str::to_owned))
            .unwrap_or_default();
        if self.index == 0 {
            kind
        } else {
            format!("{kind}:{}", self.index)
        }
    }

    fn parse(key: &str) -> Option<Self> {
        let (kind, index) = match key.split_once(':') {
            Some((kind, index)) => (kind, index.parse().ok().filter(|&index| index != 0)?),
            None => (key, 0),
        };
        let kind = SourceKind::deserialize(serde::de::value::StrDeserializer::<
            serde::de::value::Error,
        >::new(kind))
        .ok()?;
        (index == 0 || kind.has_instances()).then_some(Self { kind, index })
    }
}

impl Serialize for SourceId {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.key())
    }
}

impl<'de> Deserialize<'de> for SourceId {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let key = String::deserialize(deserializer)?;
        Self::parse(&key)
            .ok_or_else(|| serde::de::Error::custom(format!("unknown media source `{key}`")))
    }
}

/// Settings of added sources by kind and index. Index 0 is the primary
/// source in the kind's own settings and never appears here.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct SourceInstances {
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub ofs: BTreeMap<usize, OfsSettings>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub fapland: BTreeMap<usize, OfsSettings>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub vlc: BTreeMap<usize, VlcSettings>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub mpc: BTreeMap<usize, TcpSourceSettings>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub whirligig: BTreeMap<usize, TcpSourceSettings>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub deovr: BTreeMap<usize, TcpSourceSettings>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub heresphere: BTreeMap<usize, TcpSourceSettings>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub emby: BTreeMap<usize, super::media_server::ServerSettings>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub jellyfin: BTreeMap<usize, super::media_server::ServerSettings>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub plex: BTreeMap<usize, super::media_server::ServerSettings>,
}

impl SourceInstances {
    fn is_empty(&self) -> bool {
        self.ids().is_empty()
    }

    /// Every instance, grouped by kind.
    pub(super) fn ids(&self) -> Vec<SourceId> {
        fn ids<T>(kind: SourceKind, map: &BTreeMap<usize, T>) -> impl Iterator<Item = SourceId> {
            map.keys().map(move |&index| SourceId::new(kind, index))
        }
        ids(SourceKind::Ofs, &self.ofs)
            .chain(ids(SourceKind::FapLand, &self.fapland))
            .chain(ids(SourceKind::Vlc, &self.vlc))
            .chain(ids(SourceKind::Mpc, &self.mpc))
            .chain(ids(SourceKind::Whirligig, &self.whirligig))
            .chain(ids(SourceKind::DeoVr, &self.deovr))
            .chain(ids(SourceKind::HereSphere, &self.heresphere))
            .chain(ids(SourceKind::Emby, &self.emby))
            .chain(ids(SourceKind::Jellyfin, &self.jellyfin))
            .chain(ids(SourceKind::Plex, &self.plex))
            .collect()
    }

    fn validate(&self) -> io::Result<()> {
        if self.ids().iter().any(|id| id.index == 0) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Source instance 0 uses the primary settings",
            ));
        }
        for settings in self.ofs.values().chain(self.fapland.values()) {
            rfp_adapters::sources::ofs::normalize_endpoint(&settings.endpoint)
                .map_err(io::Error::other)?;
        }
        Ok(())
    }
}

/// The motion provider of each axis, or none for no motion.
pub(super) type IntegrationMotionProviders = BTreeMap<AxisId, Option<String>>;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct IntegrationOutputRange {
    pub output: OutputId,
    pub axes: BTreeMap<AxisId, OutputAxis>,
}

/// What a set of remembered output ranges belongs to: a media integration,
/// or one game behind the EDI integration. Saved as the integration's
/// settings name, or `edi:` and the game's ID.
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub(super) enum RangeProfile {
    Source(SourceKind),
    EdiGame(String),
}

impl RangeProfile {
    const EDI_GAME: &str = "edi:";
}

impl From<SourceKind> for RangeProfile {
    fn from(source: SourceKind) -> Self {
        Self::Source(source)
    }
}

impl Serialize for RangeProfile {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Source(source) => source.serialize(serializer),
            Self::EdiGame(game) => serializer.serialize_str(&format!("{}{game}", Self::EDI_GAME)),
        }
    }
}

impl<'de> Deserialize<'de> for RangeProfile {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let key = String::deserialize(deserializer)?;
        if let Some(game) = key.strip_prefix(Self::EDI_GAME) {
            return Ok(Self::EdiGame(game.to_owned()));
        }
        SourceKind::deserialize(serde::de::value::StrDeserializer::<D::Error>::new(&key))
            .map(Self::Source)
    }
}

impl SourceKind {
    pub(super) const ALL: [Self;
        16 + cfg!(unix) as usize + cfg!(any(target_os = "linux", target_os = "macos")) as usize] = [
        Self::Mpv,
        Self::Ofs,
        Self::Vlc,
        Self::Whirligig,
        Self::Internal,
        Self::Emby,
        Self::Jellyfin,
        Self::Plex,
        #[cfg(unix)]
        Self::Web,
        Self::Mpc,
        Self::Edi,
        // Last, so the rows of earlier kinds keep their place in source menus.
        Self::FapLand,
        Self::DeoVr,
        Self::HereSphere,
        Self::Ive,
        Self::IntifaceRelay,
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        Self::VirtualSerial,
        Self::TcodeNetwork,
    ];

    /// Sources that may report a Windows path from another machine. Their
    /// native Unix paths still use the native flavor.
    pub(super) const fn remote_paths(self) -> bool {
        matches!(
            self,
            Self::Vlc
                | Self::Mpc
                | Self::Whirligig
                | Self::DeoVr
                | Self::HereSphere
                | Self::Emby
                | Self::Jellyfin
                | Self::Plex
        )
    }

    /// Whether more than one source of this kind can be added. MPV, the
    /// internal player, the web browser and the EDI server each run once.
    pub(super) const fn has_instances(self) -> bool {
        matches!(
            self,
            Self::Ofs
                | Self::FapLand
                | Self::Vlc
                | Self::Mpc
                | Self::Whirligig
                | Self::DeoVr
                | Self::HereSphere
                | Self::Emby
                | Self::Jellyfin
                | Self::Plex
        )
    }

    /// Sources that speak the OpenFunscripter WebSocket API.
    pub(super) const fn ofs(self) -> bool {
        matches!(self, Self::Ofs | Self::FapLand | Self::Ive)
    }

    pub(super) const fn server(self) -> Option<rfp_adapters::sources::media_server::ServerKind> {
        use rfp_adapters::sources::media_server::ServerKind;
        match self {
            Self::Emby => Some(ServerKind::Emby),
            Self::Jellyfin => Some(ServerKind::Jellyfin),
            Self::Plex => Some(ServerKind::Plex),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct ScanSettings {
    pub delay_ms: u32,
    pub interval_ms: u32,
}

impl Default for ScanSettings {
    fn default() -> Self {
        Self {
            delay_ms: 2500,
            interval_ms: 5000,
        }
    }
}

/// How a source's app starts when it is launched from the mixer's Source
/// page.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct SourceLaunch {
    /// Starts the app before connecting; off only connects.
    pub enabled: bool,
    /// A shell command with the placeholders `%host%`, `%port%`,
    /// `%password%` and `%url%`. Empty uses the command found for the app.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub command: String,
}

impl Default for SourceLaunch {
    fn default() -> Self {
        Self {
            enabled: true,
            command: String::new(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct OfsSettings {
    pub visible: bool,
    pub endpoint: String,
    pub force_seek: bool,
    pub auto_connect: bool,
}

impl Default for OfsSettings {
    fn default() -> Self {
        Self {
            visible: false,
            endpoint: rfp_adapters::sources::ofs::DEFAULT_ENDPOINT.into(),
            force_seek: false,
            auto_connect: false,
        }
    }
}

impl OfsSettings {
    /// The IVE source's settings, which play the IVE bridge's feed.
    pub(super) fn ive_default() -> Self {
        Self {
            endpoint: format!(
                "ws://127.0.0.1:{}/ofs",
                rfp_adapters::sources::ive::FEED_PORT
            ),
            ..Self::default()
        }
    }

    /// The IVE source's settings, with the feed as the endpoint they leave out.
    fn deserialize_ive<'de, D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Self, D::Error> {
        // The other fields default as in `OfsSettings`.
        #[derive(Default, Deserialize)]
        #[serde(default)]
        struct Ive {
            visible: bool,
            endpoint: Option<String>,
            force_seek: bool,
            auto_connect: bool,
        }
        let ive = Ive::deserialize(deserializer)?;
        Ok(Self {
            visible: ive.visible,
            endpoint: ive.endpoint.unwrap_or_else(|| Self::ive_default().endpoint),
            force_seek: ive.force_seek,
            auto_connect: ive.auto_connect,
        })
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct VlcSettings {
    pub visible: bool,
    pub endpoint: String,
    pub auto_connect: bool,
    pub saved_password: bool,
}

impl Default for VlcSettings {
    fn default() -> Self {
        Self {
            visible: false,
            endpoint: rfp_adapters::sources::vlc::DEFAULT_ENDPOINT.into(),
            auto_connect: false,
            saved_password: false,
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TcpSourceSettings {
    pub visible: bool,
    pub endpoint: String,
    pub auto_connect: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct SerialSettings {
    pub visible: bool,
    pub expanded: bool,
    pub path: PathBuf,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) device_id: Option<String>,
    pub baud_rate: u32,
    pub preserve_pins: bool,
    pub(super) auto_connect: bool,
    pub(super) line: SerialLine,
    pub(super) update_mode: TCodeUpdateMode,
    pub(super) additional_polled_duration_ms: f64,
    pub(super) cubic_moves: bool,
    /// Send `DSTOP` when playback pauses.
    pub(super) stop_on_pause: bool,
    #[serde(flatten)]
    pub fixed: FixedTargetSettings,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum TCodeUpdateMode {
    #[default]
    Fixed,
    Polled,
}

impl TCodeUpdateMode {
    pub(super) const fn label(self) -> &'static str {
        match self {
            Self::Fixed => "FixedUpdate",
            Self::Polled => "PolledUpdate",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OutputKind {
    #[default]
    Serial,
    Udp,
    File,
    Tcp,
    #[serde(rename = "websocket")]
    WebSocket,
    Pipe,
    Buttplug,
    Handy,
}

/// A target's visible index is independent of its connection generation.
#[derive(Clone, Copy, Debug, Default, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub(super) struct OutputId {
    pub kind: OutputKind,
    pub index: usize,
}

impl From<OutputKind> for OutputId {
    fn from(kind: OutputKind) -> Self {
        Self { kind, index: 0 }
    }
}

impl OutputId {
    pub fn serial(index: usize) -> Self {
        Self {
            kind: OutputKind::Serial,
            index,
        }
    }
}

impl OutputKind {
    pub(super) const ALL: [Self; 8] = [
        Self::Serial,
        Self::Udp,
        Self::File,
        Self::Tcp,
        Self::WebSocket,
        Self::Pipe,
        Self::Buttplug,
        Self::Handy,
    ];
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum RecordingFormat {
    #[default]
    Funscript,
    Csv,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct RecordingSettings {
    pub visible: bool,
    pub expanded: bool,
    pub(super) auto_connect: bool,
    pub directory: PathBuf,
    pub(super) format: RecordingFormat,
    #[serde(flatten, deserialize_with = "deserialize_recording_fixed")]
    pub fixed: FixedTargetSettings,
}

impl Default for RecordingSettings {
    fn default() -> Self {
        Self {
            visible: false,
            expanded: false,
            auto_connect: false,
            directory: PathBuf::new(),
            format: RecordingFormat::default(),
            fixed: FixedTargetSettings {
                interval_ms: recording_interval_ms(),
                ..FixedTargetSettings::default()
            },
        }
    }
}

const fn recording_interval_ms() -> u32 {
    20
}

fn deserialize_recording_fixed<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<FixedTargetSettings, D::Error> {
    #[derive(Deserialize)]
    struct Fields {
        #[serde(default = "recording_interval_ms")]
        interval_ms: u32,
        #[serde(flatten)]
        fixed: FixedTargetSettings,
    }
    let Fields {
        interval_ms,
        mut fixed,
    } = Fields::deserialize(deserializer)?;
    fixed.interval_ms = interval_ms;
    Ok(fixed)
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HeatmapSettings {
    pub split_axes: bool,
    pub hide_unused_axes: bool,
    pub show_range: bool,
    pub enable_preview: bool,
    pub combine_heat: bool,
    pub invert_y: bool,
    pub quality: usize,
}

impl Default for HeatmapSettings {
    fn default() -> Self {
        Self {
            split_axes: false,
            hide_unused_axes: false,
            show_range: true,
            enable_preview: true,
            combine_heat: true,
            invert_y: false,
            quality: 333,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct FixedTargetSettings {
    pub interval_ms: u32,
    pub precise: bool,
    pub offload_elapsed_time: bool,
    pub additional_elapsed_ms: f64,
    pub dirty_only: bool,
    pub axes: BTreeMap<AxisId, OutputAxis>,
}

impl Default for SerialSettings {
    fn default() -> Self {
        Self {
            visible: false,
            expanded: false,
            path: PathBuf::new(),
            device_id: None,
            baud_rate: 115_200,
            preserve_pins: false,
            auto_connect: false,
            line: SerialLine::default(),
            update_mode: TCodeUpdateMode::Fixed,
            additional_polled_duration_ms: 0.0,
            cubic_moves: false,
            stop_on_pause: false,
            fixed: FixedTargetSettings::default(),
        }
    }
}

impl Default for FixedTargetSettings {
    fn default() -> Self {
        Self {
            interval_ms: 10,
            precise: true,
            offload_elapsed_time: false,
            additional_elapsed_ms: 0.0,
            dirty_only: true,
            axes: BTreeMap::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct OutputAxis {
    pub enabled: bool,
    pub minimum: f64,
    pub maximum: f64,
}
pub(super) const OUTPUT_MINIMUM_SPAN: f64 = 0.01;

impl OutputAxis {
    pub(super) fn valid_bounds(&self) -> bool {
        (0.0..=1.0).contains(&self.minimum)
            && (0.0..=1.0).contains(&self.maximum)
            // Percent inputs are divided by 100 before storage. Their binary
            // rounding can put an exact one-percent span just below 0.01.
            && self.maximum - self.minimum >= OUTPUT_MINIMUM_SPAN - f64::EPSILON
    }
}

impl Default for OutputAxis {
    fn default() -> Self {
        Self {
            enabled: true,
            minimum: 0.0,
            maximum: 1.0,
        }
    }
}

/// Presentation state every persisted output keeps, whatever its kind.
trait OutputPreferences {
    fn visible(&self) -> bool;
    fn expanded(&self) -> bool;
}

macro_rules! output_preferences {
    ($($settings:ty),*) => {$(
        impl OutputPreferences for $settings {
            fn visible(&self) -> bool {
                self.visible
            }

            fn expanded(&self) -> bool {
                self.expanded
            }
        }
    )*};
}

output_preferences!(
    SerialSettings,
    NetworkSettings,
    RecordingSettings,
    super::output::ButtplugSettings,
    super::output::HandySettings
);

impl DesktopSettings {
    /// Whether the primary source of `kind` is listed.
    fn primary_source_visible(&self, kind: SourceKind) -> bool {
        match kind {
            SourceKind::Mpv => self.source_visible,
            SourceKind::Ofs => self.ofs.visible,
            SourceKind::FapLand => self.fapland.visible,
            SourceKind::Ive => self.ive_source.visible,
            SourceKind::Vlc => self.vlc.visible,
            SourceKind::Mpc => self.mpc.visible,
            SourceKind::Whirligig => self.whirligig.visible,
            SourceKind::DeoVr => self.deovr.visible,
            SourceKind::HereSphere => self.heresphere.visible,
            SourceKind::Internal => self.internal.visible,
            SourceKind::Emby => self.emby.visible,
            SourceKind::Jellyfin => self.jellyfin.visible,
            SourceKind::Plex => self.plex.visible,
            #[cfg(unix)]
            SourceKind::Web => self.web.visible,
            SourceKind::Edi => self.edi.visible,
            SourceKind::IntifaceRelay => self.inputs.intiface_relay.enabled,
            SourceKind::VirtualSerial => self.inputs.virtual_serial.enabled,
            SourceKind::TcodeNetwork => self.inputs.tcode_network.enabled,
        }
    }

    /// Listed sources in the order the user arranged them in, then the rest
    /// in the order of their kinds, each kind's first source before the ones
    /// added to it. Like the original, a restart does not keep the order in
    /// which sources were added.
    pub(super) fn ordered_sources(&self) -> Vec<SourceId> {
        let instances = self.source_instances.ids();
        let mut listed: Vec<SourceId> = SourceKind::ALL
            .into_iter()
            .flat_map(|kind| {
                let primary = self
                    .primary_source_visible(kind)
                    .then_some(SourceId::from(kind));
                primary.into_iter().chain(
                    instances
                        .iter()
                        .copied()
                        .filter(move |instance| instance.kind == kind),
                )
            })
            .collect();
        let mut order = Vec::with_capacity(listed.len());
        for source in &self.source_order {
            if let Some(position) = listed.iter().position(|listed| listed == source) {
                order.push(listed.remove(position));
            }
        }
        order.extend(listed);
        order
    }

    /// Saved settings of the media server source `source`.
    pub(super) fn server_settings_mut(
        &mut self,
        source: SourceId,
    ) -> Option<&mut super::media_server::ServerSettings> {
        let (primary, instances) = match source.kind {
            SourceKind::Emby => (&mut self.emby, &mut self.source_instances.emby),
            SourceKind::Jellyfin => (&mut self.jellyfin, &mut self.source_instances.jellyfin),
            SourceKind::Plex => (&mut self.plex, &mut self.source_instances.plex),
            _ => return None,
        };
        if source.index == 0 {
            Some(primary)
        } else {
            instances.get_mut(&source.index)
        }
    }

    pub(super) fn selected_source(&self, order: &[SourceId]) -> SourceId {
        let preferred = SourceId::new(self.selected_source, self.selected_source_index);
        if order.contains(&preferred) {
            preferred
        } else {
            order.first().copied().unwrap_or_default()
        }
    }

    pub(super) fn ordered_outputs(&self) -> Vec<OutputId> {
        let mut visible: BTreeSet<_> = OutputKind::ALL
            .into_iter()
            .map(OutputId::from)
            .chain(self.serial_instances.keys().copied().map(OutputId::serial))
            .chain(self.network_instances.entries().map(|(id, _)| id))
            .chain(self.recording_instances.keys().map(|&index| OutputId {
                kind: OutputKind::File,
                index,
            }))
            .chain(self.buttplug_instances.keys().map(|&index| OutputId {
                kind: OutputKind::Buttplug,
                index,
            }))
            .chain(self.handy_instances.keys().map(|&index| OutputId {
                kind: OutputKind::Handy,
                index,
            }))
            .filter(|&id| self.output_visible(id))
            .collect();
        let mut order = Vec::with_capacity(visible.len());
        order.extend(
            self.output_order
                .iter()
                .copied()
                .filter(|id| visible.remove(id)),
        );
        order.extend(visible);
        order
    }

    pub(super) fn selected_output(&self, order: &[OutputId]) -> OutputId {
        let preferred = OutputId {
            kind: self.selected_output,
            index: self.selected_output_index,
        };
        if order.contains(&preferred) {
            preferred
        } else {
            order.first().copied().unwrap_or_default()
        }
    }

    /// Persisted settings of the output `id`. Index 0 of every kind is its
    /// primary slot; other indexes are its instances.
    fn output_preferences(&self, id: OutputId) -> Option<&dyn OutputPreferences> {
        if id.index == 0 {
            return Some(match id.kind {
                OutputKind::Serial => &self.serial,
                OutputKind::Udp => &self.udp,
                OutputKind::Tcp => &self.tcp,
                OutputKind::WebSocket => &self.websocket,
                OutputKind::Pipe => &self.pipe,
                OutputKind::File => &self.recording,
                OutputKind::Buttplug => &self.buttplug,
                OutputKind::Handy => &self.handy,
            });
        }
        Some(match id.kind {
            OutputKind::Serial => self.serial_instances.get(&id.index)?,
            OutputKind::File => self.recording_instances.get(&id.index)?,
            OutputKind::Buttplug => self.buttplug_instances.get(&id.index)?,
            OutputKind::Handy => self.handy_instances.get(&id.index)?,
            OutputKind::Udp | OutputKind::Tcp | OutputKind::WebSocket | OutputKind::Pipe => {
                self.network_instances.get(id)?
            }
        })
    }

    fn output_visible(&self, id: OutputId) -> bool {
        self.output_preferences(id)
            .is_some_and(|settings| settings.visible())
    }

    pub(super) fn output_is_expanded(&self, selected: OutputId) -> bool {
        self.output_expanded.unwrap_or_else(|| {
            // An unknown instance falls back to its kind's primary settings.
            self.output_preferences(selected)
                .or_else(|| self.output_preferences(OutputId::from(selected.kind)))
                .is_some_and(|settings| settings.expanded())
        })
    }

    pub fn validate(&self) -> io::Result<()> {
        if self.schema != SETTINGS_SCHEMA {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "unsupported settings version",
            ));
        }
        crate::i18n::validate(&self.language, &self.regional_format)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        for ranges in self.integration_device_ranges.values() {
            for output in ranges {
                if output.axes.values().any(|range| !range.valid_bounds()) {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "invalid integration device range",
                    ));
                }
            }
        }
        self.serial.validate()?;
        for (&index, serial) in &self.serial_instances {
            if index == 0 {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "Serial instance 0 uses the primary settings",
                ));
            }
            serial.validate()?;
        }
        self.udp.validate()?;
        self.tcp.validate()?;
        self.websocket.validate()?;
        self.pipe.validate()?;
        for (id, settings) in self.network_instances.entries() {
            if id.index == 0 {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "Network instance 0 uses the primary settings",
                ));
            }
            settings.validate()?;
        }
        self.recording.fixed.validate()?;
        for (&index, recording) in &self.recording_instances {
            if index == 0 {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "File instance 0 uses the primary settings",
                ));
            }
            recording.fixed.validate()?;
        }
        self.buttplug.validate()?;
        for (&index, settings) in &self.buttplug_instances {
            if index == 0 {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "Buttplug instance 0 uses the primary settings",
                ));
            }
            settings.validate()?;
        }
        self.handy.validate()?;
        for (&index, handy) in &self.handy_instances {
            if index == 0 {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "Handy instance 0 uses the primary settings",
                ));
            }
            handy.validate()?;
        }
        self.sync.validate()?;
        if !self.auto_skip.offset.is_finite() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Auto-skip offset must be finite",
            ));
        }
        if !self.global_offset.is_finite() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Media offset must be finite",
            ));
        }
        self.heatmap.validate()?;
        self.shortcuts.validate()?;
        rfp_adapters::sources::ofs::normalize_endpoint(&self.ofs.endpoint)
            .map_err(io::Error::other)?;
        rfp_adapters::sources::ofs::normalize_endpoint(&self.fapland.endpoint)
            .map_err(io::Error::other)?;
        rfp_adapters::sources::ofs::normalize_endpoint(&self.ive_source.endpoint)
            .map_err(io::Error::other)?;
        self.source_instances.validate()?;
        for (&axis, settings) in &self.motion {
            settings.validate(axis)?;
        }
        Ok(())
    }
}

impl HeatmapSettings {
    pub const MAX_QUALITY: usize = 500;
    pub const MIN_QUALITY: usize = 100;

    pub(super) fn validate(self) -> io::Result<()> {
        if (Self::MIN_QUALITY..=Self::MAX_QUALITY).contains(&self.quality) {
            return Ok(());
        }
        Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Invalid heatmap quality",
        ))
    }
}

impl SerialSettings {
    pub fn validate(&self) -> io::Result<()> {
        if self.baud_rate == 0 || self.baud_rate > i32::MAX as u32 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "invalid serial baud rate",
            ));
        }
        self.line.validate()?;
        validate_additional_elapsed(self.additional_polled_duration_ms)?;
        self.fixed.validate()
    }
}

impl FixedTargetSettings {
    pub(super) fn set_additional_elapsed(&mut self, text: &str) -> io::Result<()> {
        self.additional_elapsed_ms = parse_additional_duration(text)?;
        Ok(())
    }

    fn validate(&self) -> io::Result<()> {
        if !(1..=1000).contains(&self.interval_ms) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "output update interval must be between 1 and 1000 ms",
            ));
        }
        validate_additional_elapsed(self.additional_elapsed_ms)?;
        for range in self.axes.values() {
            if !range.valid_bounds() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "output range must span at least 1% within 0–100%",
                ));
            }
        }
        Ok(())
    }
}

pub(super) fn parse_additional_duration(text: &str) -> io::Result<f64> {
    let value = text.trim().parse().map_err(io::Error::other)?;
    validate_additional_elapsed(value)?;
    Ok(value)
}

fn validate_additional_elapsed(milliseconds: f64) -> io::Result<()> {
    if (0.0..=f64::from(i32::MAX)).contains(&milliseconds) {
        return Ok(());
    }
    Err(io::Error::new(
        io::ErrorKind::InvalidData,
        "Additional elapsed time must be a finite, nonnegative TCode duration in milliseconds",
    ))
}

#[cfg(test)]
mod tests;
