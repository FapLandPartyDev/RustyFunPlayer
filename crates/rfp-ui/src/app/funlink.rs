//! Funlink in the desktop: the hub that applications and the EDI game
//! detector announce themselves to, and the card that offers to connect
//! them, like a phone offering to pair headphones that were just opened.

use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use gpui::{
    AnimationExt, Context, IntoElement, ParentElement, Styled, Window, div, img, prelude::*, px,
};
use gpui_component::{
    ActiveTheme, Icon, Sizable,
    button::{Button, ButtonVariants},
};
use rfp_adapters::sources::{
    edi::{gallery::CONFIG_FILE, game::EdiGame, steam::Steam},
    funlink::{
        self, BUTTPLUG_PROTOCOL, EDI_PROTOCOL, FAPLAND_FEATURE, Hub, HubInfo, MPC_PROTOCOL,
        MPV_PROTOCOL, NeverAskChanges, OFS_EXTENDED_PROTOCOL, OFS_FAPLAND_PROTOCOL, OFS_PROTOCOL,
        Peer, PeerState, TCODE_SERIAL_PROTOCOL, TCODE_TCP_PROTOCOL, TCODE_UDP_PROTOCOL,
        TCODE_WS_PROTOCOL, VLC_PROTOCOL,
    },
    mpc,
    ofs::normalize_endpoint,
    vlc,
};
use serde::{Deserialize, Serialize};

use crate::i18n::tr;

mod chime;

use super::{
    Connection, Player,
    output::Transport,
    settings::{NetworkAddress, SourceId, SourceKind},
    theme::colors,
    ui::material::{self, ButtonKind},
};

/// The OFS service feature of the detector's IVE bridge.
const IVE_FEATURE: &str = "ive-bridge";
/// The ID the detector announces a running OpenFunscripter under.
const OFS_DETECTOR_ID: &str = "openfunscripter";
/// The extension the detector adds to a USB serial device: the ID a serial
/// output saves it under.
const SERIAL_EXTENSION: &str = "org.rustyfunplayer.serial";
/// The extension the EDI game detector adds to its announcements.
const EDI_EXTENSION: &str = "org.rustyfunplayer.edi";
/// The extension the detector adds to a VLC: the process to read the
/// password of its web interface from, which is never announced.
const VLC_EXTENSION: &str = "org.rustyfunplayer.vlc";
/// Offer notifications are tagged with this and the offer key.
const NOTIFICATION_TAG: &str = "funlink-offer:";
const NOTIFICATION_ACCEPT: &str = "accept";
const NOTIFICATION_LATER: &str = "later";
/// How long the card takes to rise into place and its border to stop glowing.
const CARD_ENTER: Duration = Duration::from_millis(900);
const STATE_REFRESH: Duration = Duration::from_secs(1);
/// How long after a game is started from the mixer's Source page its
/// announcements connect without asking.
const LAUNCH_GRACE: Duration = Duration::from_secs(120);
/// How long a game the user always plays may take to announce itself with
/// its port after the detector announced it.
const GAME_ANNOUNCE_WAIT: Duration = Duration::from_secs(5);
/// How long the detector may take to say goodbye when it stops.
#[cfg(any(target_os = "linux", target_os = "macos"))]
const DETECTOR_EXIT: Duration = Duration::from_secs(2);
/// How often a missing detector is started again, for example after a
/// user service it gave way to has stopped.
#[cfg(any(target_os = "linux", target_os = "macos"))]
const DETECTOR_RETRY: Duration = Duration::from_secs(30);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FunlinkSettings {
    /// Listens for applications and games that announce themselves.
    pub enabled: bool,
    /// Runs the EDI game detector while the app runs.
    pub detect_games: bool,
    /// Runs the detector while the app runs to offer a running
    /// OpenFunscripter whose WebSocket API listens.
    pub detect_ofs: bool,
    /// Offers a running mpv with an IPC socket to the mpv source.
    pub detect_mpv: bool,
    /// Offers a plugged-in USB serial device as a TCode output.
    pub detect_devices: bool,
    /// Offers a running VLC or MPC-HC or MPC-BE whose web interface is on to
    /// its source.
    pub detect_players: bool,
    /// Offers a running Intiface Central to a Buttplug output.
    pub detect_intiface: bool,
    /// Applications and games never to offer again, until removed.
    pub never_ask: Vec<NeverAsk>,
    /// Applications and games to connect as soon as they are offered, until
    /// removed. One that is offered while another source plays asks to switch.
    pub always_connect: Vec<NeverAsk>,
    /// Adds an app or game to `always_connect` when the user accepts its
    /// card. Off, new apps and games ask each time; the ones already on the
    /// list still connect without asking.
    pub remember: bool,
    /// Plays a chime when an application or game is first offered.
    pub sound: bool,
    /// Animates the card that offers it.
    pub animate: bool,
    /// Also offers it in a desktop notification.
    pub notify: bool,
    /// Lets the user add further sources of a kind, like the entries that
    /// offers on another address create.
    pub manual_services: bool,
    /// Also offers apps and devices that announce themselves on the local
    /// network, through DNS-SD and the Funlink beacon. Anyone on the
    /// network can announce, so it is off by default.
    pub lan: bool,
    /// Addresses on the local network, such as `192.168.2.40`, that are
    /// also asked directly, which reaches devices on other subnets.
    pub lan_hosts: Vec<String>,
}

impl Default for FunlinkSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            detect_games: true,
            detect_ofs: true,
            detect_mpv: true,
            detect_devices: true,
            detect_players: true,
            detect_intiface: true,
            never_ask: Vec::new(),
            always_connect: Vec::new(),
            remember: true,
            sound: false,
            animate: true,
            notify: false,
            manual_services: false,
            lan: false,
            lan_hosts: Vec::new(),
        }
    }
}

pub use funlink::NeverAsk;

/// The bridge between IVE's browser extension and the IVE Companion, which
/// the detector runs. It offers what IVE plays as an OFS service.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct IveSettings {
    /// Relays the extension to the Companion while IVE is installed. The
    /// detector then moves the Companion to `companion_port`, starts at
    /// login, and the app connects IVE when nothing else plays.
    pub enabled: bool,
    /// Where the extension connects. IVE cannot change it.
    pub extension_port: u16,
    /// Where the bridge moves the Companion.
    pub companion_port: u16,
    /// Where the OFS source connects to play it.
    pub feed_port: u16,
}

impl Default for IveSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            extension_port: rfp_adapters::sources::ive::EXTENSION_PORT,
            companion_port: rfp_adapters::sources::ive::COMPANION_PORT,
            feed_port: rfp_adapters::sources::ive::FEED_PORT,
        }
    }
}

/// What an announcement offers that the app can connect.
#[derive(Clone, Debug, PartialEq)]
enum Offer {
    /// An OpenFunscripter WebSocket server, played by the OFS source, or by
    /// the FapLand source when FapLand announces it.
    Ofs { endpoint: String, kind: SourceKind },
    Edi {
        root: PathBuf,
        executable: PathBuf,
        config: PathBuf,
        /// The port the game calls EDI on, when the game itself said so. The
        /// detector only echoes the app's own setting.
        port: Option<u16>,
    },
    /// A running mpv's IPC socket, followed by the mpv source.
    Mpv { socket: PathBuf },
    /// A USB serial device, played on by a serial output.
    Serial { device_id: String },
    /// A VLC's web interface, followed by the VLC source with the password
    /// read from the process `pid` started at `start`.
    Vlc {
        endpoint: String,
        pid: u32,
        start: u64,
    },
    /// MPC-HC's or MPC-BE's web interface, followed by the MPC source.
    Mpc { endpoint: String },
    /// A Buttplug server, played on by a Buttplug output.
    Intiface { endpoint: String },
    /// A TCode device on the network, played on by a network output of
    /// `transport` set to `address`.
    Network {
        transport: Transport,
        address: NetworkAddress,
    },
}

/// What an offer is, for its card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum OfferKind {
    App,
    Game,
    Device,
    /// A server of devices, such as Intiface Central.
    DeviceServer,
}

impl OfferKind {
    /// Whether accepting adds an output, which plays beside any source,
    /// rather than replacing the source.
    fn plays_beside_source(self) -> bool {
        matches!(self, Self::Device | Self::DeviceServer)
    }
}

impl Offer {
    fn kind(&self) -> OfferKind {
        match self {
            Self::Ofs { .. } | Self::Mpv { .. } | Self::Vlc { .. } | Self::Mpc { .. } => {
                OfferKind::App
            }
            Self::Edi { .. } => OfferKind::Game,
            Self::Serial { .. } | Self::Network { .. } => OfferKind::Device,
            Self::Intiface { .. } => OfferKind::DeviceServer,
        }
    }
}

/// What `peer` offers. A game's program and configuration must lie inside
/// its folder, so an announcement cannot put an unrelated program in the
/// library.
fn offer(peer: &Peer, games: bool) -> Option<Offer> {
    let announcement = &peer.announcement;
    let lan = peer.address.is_some();
    if let Some(service) = ofs_service(announcement) {
        // An announced URL is absolute: no path means the root, not the
        // `/ofs` a typed host gets.
        // Schemes are case-insensitive.
        let endpoint = &match service.endpoint.split_once("://") {
            Some((scheme, rest)) => format!("{}://{rest}", scheme.to_ascii_lowercase()),
            None => service.endpoint.clone(),
        };
        let host = endpoint.find("://").map_or(0, |scheme| scheme + 3);
        let path = endpoint[host..]
            .find(['/', '?'])
            .map_or(endpoint.len(), |at| host + at);
        let rooted = if endpoint[path..].starts_with('/') {
            endpoint.clone()
        } else {
            format!("{}/{}", &endpoint[..path], &endpoint[path..])
        };
        let feature = |name: &str| service.features.iter().any(|feature| feature == name);
        let kind = if fapland(announcement) {
            SourceKind::FapLand
        } else if !lan && feature(IVE_FEATURE) {
            SourceKind::Ive
        } else {
            SourceKind::Ofs
        };
        return normalize_endpoint(&rooted)
            .ok()
            .map(|endpoint| Offer::Ofs { endpoint, kind });
    }
    if lan {
        // A peer on the local network describes another machine: only its
        // network services count, never its paths, processes or games.
        return buttplug_offer(announcement).or_else(|| tcode_offer(announcement));
    }
    if let Some(service) = announcement.service(MPV_PROTOCOL) {
        return funlink::endpoint_path(&service.endpoint).map(|socket| Offer::Mpv { socket });
    }
    if let Some(service) = announcement.service(TCODE_SERIAL_PROTOCOL) {
        // A serial output saves the device by this ID, else by its path.
        let path = funlink::endpoint_path(&service.endpoint)?;
        let device_id = announcement
            .ext
            .get(SERIAL_EXTENSION)
            .and_then(|device| device["device_id"].as_str())
            .filter(|id| !id.is_empty())
            .map_or_else(|| path.to_string_lossy().into_owned(), str::to_owned);
        return Some(Offer::Serial { device_id });
    }
    if let Some(service) = announcement.service(VLC_PROTOCOL) {
        // Only the detector says which process holds the password.
        let process = announcement.ext.get(VLC_EXTENSION)?;
        return Some(Offer::Vlc {
            endpoint: vlc::normalize_endpoint(&service.endpoint).ok()?,
            pid: u32::try_from(process["pid"].as_u64()?).ok()?,
            start: process["start"].as_u64()?,
        });
    }
    if let Some(service) = announcement.service(MPC_PROTOCOL) {
        return mpc::normalize_endpoint(&service.endpoint)
            .ok()
            .map(|endpoint| Offer::Mpc { endpoint });
    }
    if announcement.service(BUTTPLUG_PROTOCOL).is_some() {
        return buttplug_offer(announcement);
    }
    if let Some(offer) = tcode_offer(announcement) {
        return Some(offer);
    }
    if !games {
        return None;
    }
    let port = announcement.service(EDI_PROTOCOL)?.port()?;
    let game = announcement.ext.get(EDI_EXTENSION)?;
    let port = (game["detected"] != true).then_some(port);
    let path = |key: &str| {
        let path = PathBuf::from(game.get(key)?.as_str()?);
        let plain = path.is_absolute()
            && path
                .components()
                .all(|part| !matches!(part, std::path::Component::ParentDir));
        plain.then_some(path)
    };
    let (root, executable, config) = (path("root")?, path("executable")?, path("config")?);
    let named = |path: &Path, expected: &str| {
        path.file_name()
            .is_some_and(|name| name.eq_ignore_ascii_case(expected))
    };
    // The detector offers a game without an EDI configuration by the gallery
    // folder in its Edi folder, as the PNC Framework installs it, or in the
    // game's folder, where CubiLink syncs its scripts.
    let named_config = named(&config, CONFIG_FILE)
        || named(&config, "Edi")
        || (named(&config, "Gallery")
            && config
                .parent()
                .is_some_and(|parent| named(parent, "Edi") || parent == root));
    (executable.starts_with(&root) && config.starts_with(&root) && named_config).then_some(
        Offer::Edi {
            root,
            executable,
            config,
            port,
        },
    )
}

/// The OFS service of an announcement: the `ofs-ws-extended` one, under
/// either name, before the plain `ofs-ws` one that announces the same socket
/// for hubs without the extension, so the app is offered once.
fn ofs_service(announcement: &funlink::Announcement) -> Option<&funlink::Service> {
    announcement
        .service(OFS_FAPLAND_PROTOCOL)
        .or_else(|| announcement.service(OFS_EXTENDED_PROTOCOL))
        .or_else(|| announcement.service(OFS_PROTOCOL))
}

/// The Buttplug server an announcement offers.
fn buttplug_offer(announcement: &funlink::Announcement) -> Option<Offer> {
    let service = announcement.service(BUTTPLUG_PROTOCOL)?;
    rfp_adapters::outputs::websocket_output::endpoint_uri(&service.endpoint)
        .ok()
        .map(|endpoint| Offer::Intiface {
            endpoint: endpoint.as_str().trim_end_matches('/').to_owned(),
        })
}

/// The first TCode service on the network an announcement offers, in the
/// order the peer lists them.
fn tcode_offer(announcement: &funlink::Announcement) -> Option<Offer> {
    announcement.services.iter().find_map(|service| {
        let transport = match service.protocol.as_str() {
            TCODE_UDP_PROTOCOL => Transport::Udp,
            TCODE_TCP_PROTOCOL => Transport::Tcp,
            TCODE_WS_PROTOCOL => Transport::WebSocket,
            _ => return None,
        };
        let address = if transport == Transport::WebSocket {
            let uri =
                rfp_adapters::outputs::websocket_output::endpoint_uri(&service.endpoint).ok()?;
            NetworkAddress::WebSocket { uri: uri.into() }
        } else {
            let (host, port) = funlink::endpoint_socket(&service.endpoint)?;
            NetworkAddress::Socket { host, port }
        };
        Some(Offer::Network { transport, address })
    })
}

/// Whether an announcement is FapLand's, played by the FapLand source: by
/// its `ofs-ws-fapland` service, or the `fapland-native` feature older
/// FapLand releases put on their `ofs-ws` service.
fn fapland(announcement: &funlink::Announcement) -> bool {
    announcement.services.iter().any(|service| {
        service.protocol == OFS_FAPLAND_PROTOCOL
            || (service.protocol == OFS_PROTOCOL
                && service
                    .features
                    .iter()
                    .any(|feature| feature == FAPLAND_FEATURE))
    })
}

/// The name of a source added for the service at `endpoint` of the
/// application `name`: the application's name, with the service's address
/// when another source has that name. `None` keeps the default name.
fn service_name(name: &str, endpoint: &str, taken: impl Fn(&str) -> bool) -> Option<String> {
    let name = name.trim();
    if name.is_empty() {
        return None;
    }
    if !taken(name) {
        return Some(name.to_owned());
    }
    let address = endpoint
        .split_once("://")
        .map_or(endpoint, |(_, rest)| rest);
    let authority = address.split(['/', '?']).next().unwrap_or(address);
    Some(format!("{name} ({authority})"))
}

/// What the user answers for: a game, by its configuration, which the
/// detector and the game itself may both announce, or else the announcing app.
fn offer_key(peer: &Peer, offer: &Offer) -> String {
    match offer {
        Offer::Edi { config, .. } => game_key(config),
        Offer::Ofs { .. }
        | Offer::Mpv { .. }
        | Offer::Serial { .. }
        | Offer::Vlc { .. }
        | Offer::Mpc { .. }
        | Offer::Intiface { .. }
        | Offer::Network { .. } => funlink::answer_key(&peer.announcement.id, peer.address),
    }
}

/// The addresses typed into the settings, separated by commas or spaces.
pub(super) fn parse_lan_hosts(text: &str) -> Vec<String> {
    text.split([',', ' ', '\n', '\t', ';'])
        .map(str::trim)
        .filter(|host| !host.is_empty())
        .map(str::to_owned)
        .collect()
}

/// The entry that remembers an answer to `offer`: under its offer key, and
/// for a peer on the local network under its ID and address.
fn answer_entry(peer: &Peer, offer: &Offer) -> NeverAsk {
    let name = peer.announcement.name.clone();
    match peer.address {
        Some(address) => NeverAsk {
            id: peer.announcement.id.clone(),
            name,
            address: Some(address),
        },
        None => NeverAsk {
            id: offer_key(peer, offer),
            name,
            address: None,
        },
    }
}

/// The ID of the EDI game at `path`, its configuration or its folder, with
/// links resolved once per path, so drawing the card does not touch the file
/// system again. Library entries and announcements that name one path
/// through different links match.
pub(super) fn game_key(root: &std::path::Path) -> String {
    static KEYS: std::sync::OnceLock<std::sync::Mutex<HashMap<PathBuf, String>>> =
        std::sync::OnceLock::new();
    let mut keys = KEYS
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(key) = keys.get(root) {
        return key.clone();
    }
    let key = funlink::edi_game_id(root);
    // A folder that cannot be resolved now, such as one on a drive that is
    // not mounted yet, is resolved again next time.
    if std::fs::canonicalize(root).is_ok() {
        keys.insert(root.to_path_buf(), key.clone());
    }
    key
}

/// The peers, by offer key and session, whose offer the app plays now.
fn connected_peers(
    peers: &[Peer],
    games: bool,
    launches: &Launches,
    playing: impl Fn(&Offer) -> bool,
) -> Vec<(String, String)> {
    let offers: Vec<(&Peer, Offer, String)> = peers
        .iter()
        .filter_map(|peer| {
            let offer = offer(peer, games)?;
            let key = offer_key(peer, &offer);
            Some((peer, offer, key))
        })
        .collect();
    // The detector does not know the port; when the game itself asks for one,
    // only that port reaches it.
    let required = |key: &str, session: &str| {
        offers.iter().find_map(|(peer, offer, other)| match offer {
            Offer::Edi {
                port: Some(port), ..
            } if other == key && launches.same(session, &peer.announcement.session) => Some(*port),
            _ => None,
        })
    };
    offers
        .iter()
        .filter_map(|(peer, offer, key)| {
            let mut offer = offer.clone();
            if let Offer::Edi { port, .. } = &mut offer
                && port.is_none()
            {
                *port = required(key, &peer.announcement.session);
            }
            playing(&offer).then(|| (key.clone(), peer.announcement.session.clone()))
        })
        .collect()
}

/// See [`Player::answered`]. `dismissed` holds the user's answers, which hold
/// for the whole launch; `played` holds sessions found connected by hand,
/// which answer only themselves, since a native announcement may ask for
/// another port. Another announcement passes its answer on only when
/// `launches` counts it to the same launch.
fn answered(
    dismissed: &HashSet<(String, String)>,
    played: &HashSet<(String, String)>,
    launches: &Launches,
    peers: &[Peer],
    games: bool,
    (key, session): &(String, String),
) -> bool {
    let own = (key.clone(), session.clone());
    dismissed.contains(&own)
        || played.contains(&own)
        || peers.iter().any(|peer| {
            let other = &peer.announcement.session;
            offer(peer, games).is_some_and(|offer| &offer_key(peer, &offer) == key)
                && launches.same(session, other)
                && dismissed.contains(&(key.clone(), other.clone()))
        })
}

/// The live announcements answered only through another announcement of
/// the same launch, to be recorded so the answer outlives that one.
fn inherited_answers(
    dismissed: &HashSet<(String, String)>,
    launches: &Launches,
    peers: &[Peer],
    games: bool,
) -> Vec<(String, String)> {
    peers
        .iter()
        .filter_map(|peer| {
            let offer = offer(peer, games)?;
            let answer = (offer_key(peer, &offer), peer.announcement.session.clone());
            let answered = answered(dismissed, &HashSet::new(), launches, peers, games, &answer);
            (!dismissed.contains(&answer) && answered).then_some(answer)
        })
        .collect()
}

/// Which launch of its game each session belongs to, counted per offer key.
/// An announcer whose new session replaces one of the current launch saw
/// the game start again, and begins the next launch; one still on an earlier
/// launch catches up to the current one. The others' sessions left over from
/// the previous launch then pass no answer on to the new one.
#[derive(Debug, Default)]
struct Launches {
    /// The latest session of each announcer, by ID.
    latest: HashMap<String, String>,
    /// The current launch of each offer key.
    current: HashMap<String, u64>,
    /// The launch of each session.
    of: HashMap<String, u64>,
}

impl Launches {
    fn note(&mut self, peer: &Peer, key: &str) {
        let announcement = &peer.announcement;
        if self.of.contains_key(&announcement.session) {
            return;
        }
        let current = self.current.entry(key.to_owned()).or_default();
        let earlier = self
            .latest
            .insert(announcement.id.clone(), announcement.session.clone());
        if earlier.is_some_and(|earlier| self.of.get(&earlier) == Some(current)) {
            *current += 1;
        }
        self.of.insert(announcement.session.clone(), *current);
    }

    fn same(&self, session: &str, other: &str) -> bool {
        self.of
            .get(session)
            .is_some_and(|launch| self.of.get(other) == Some(launch))
    }

    /// Whether `session` belongs to the latest launch of its game, rather
    /// than one left over from the previous launch.
    fn latest(&self, key: &str, session: &str) -> bool {
        self.of
            .get(session)
            .is_none_or(|launch| self.current.get(key) == Some(launch))
    }
}

/// An accepted offer, until its connection succeeds or ends.
#[derive(Clone, Debug)]
struct Accepting {
    id: String,
    /// What the answer is recorded under, see `offer_key`.
    key: String,
    session: String,
    offer: Offer,
    /// The game is still being added to the library.
    discovering: bool,
}

/// Where the answers of one list given in the app go, and the list the
/// profile supplies. Each answer is saved on its own, so neither a managed
/// profile, which is not saved, nor another instance saving its whole
/// profile on exit loses it.
#[derive(Debug)]
pub(super) struct AnswerStore {
    path: PathBuf,
    supplied: Vec<NeverAsk>,
}

impl AnswerStore {
    /// Takes the profile's `list` and applies the answers saved at `path`.
    pub(super) fn open(path: PathBuf, list: &mut Vec<NeverAsk>) -> Self {
        let supplied = std::mem::take(list);
        *list = NeverAskChanges::load(&path).apply(&supplied);
        Self { path, supplied }
    }

    /// Saves an answer and puts the saved list in `list`.
    pub(super) fn change(
        &self,
        list: &mut Vec<NeverAsk>,
        change: impl FnOnce(&mut NeverAskChanges, &[NeverAsk]),
    ) {
        match NeverAskChanges::update(&self.path, |changes| change(changes, &self.supplied)) {
            // Also shows answers another instance gave meanwhile.
            Ok(changes) => *list = changes.apply(&self.supplied),
            Err(error) => log::warn!("Cannot save {}: {error}", self.path.display()),
        }
    }
}

pub(super) struct FunlinkPanel {
    pub settings: FunlinkSettings,
    pub ive: IveSettings,
    hub: Option<Hub>,
    /// Bumped whenever the hub stops, so its watchers end.
    generation: u64,
    /// Every live announcement the hub knows.
    heard: Vec<Peer>,
    /// The announcements the settings offer: without the apps and devices
    /// the detector found whose detection is off.
    peers: Vec<Peer>,
    /// Offers declined for one launch of the peer, by ID and session.
    dismissed: HashSet<(String, String)>,
    /// Sessions found connected by hand, by offer key.
    played: HashSet<(String, String)>,
    launches: Launches,
    never_ask_store: Option<AnswerStore>,
    always_connect_store: Option<AnswerStore>,
    accepting: Option<Accepting>,
    /// Offers already announced with the chime or a notification, by offer
    /// key and session.
    announced: HashSet<(String, String)>,
    /// Games started from the mixer's Source page, by library ID, with when
    /// they started. Their announcements connect without a card.
    launched: HashMap<String, std::time::Instant>,
    /// Sources whose app was started from the Source page, with when.
    launched_sources: HashMap<SourceId, std::time::Instant>,
    /// Announcements, by offer key and session, connected that way once. A
    /// failed attempt offers the card as usual.
    auto_accepted: HashSet<(String, String)>,
    /// The offer key of a game the user always plays, while it waits for the
    /// game's own announcement. Its card stays hidden meanwhile.
    waiting: Option<String>,
    icons: HashMap<String, Option<Arc<gpui::Image>>>,
    /// How listening on the local network last started: its ports, or why
    /// it failed. `None` while it is off.
    lan: Option<Result<funlink::LanPorts, String>>,
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    detector: Option<std::process::Child>,
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    detector_started: Option<std::time::Instant>,
    /// The detector relays IVE and outlives the app.
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    detector_relays: bool,
}

impl std::fmt::Debug for FunlinkPanel {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("FunlinkPanel")
            .field("settings", &self.settings)
            .field("hub", &self.hub)
            .field("peers", &self.peers.len())
            .finish_non_exhaustive()
    }
}

impl FunlinkPanel {
    /// `profile` is the settings file the app writes.
    pub fn new(
        mut settings: FunlinkSettings,
        ive: IveSettings,
        profile: Option<&std::path::Path>,
    ) -> Self {
        let never_ask_store = profile.map(|profile| {
            AnswerStore::open(NeverAskChanges::path(profile), &mut settings.never_ask)
        });
        let always_connect_store = profile.map(|profile| {
            AnswerStore::open(
                NeverAskChanges::always_connect_path(profile),
                &mut settings.always_connect,
            )
        });
        Self {
            settings,
            ive,
            hub: None,
            generation: 0,
            heard: Vec::new(),
            peers: Vec::new(),
            dismissed: HashSet::new(),
            played: HashSet::new(),
            launches: Launches::default(),
            never_ask_store,
            always_connect_store,
            accepting: None,
            announced: HashSet::new(),
            launched: HashMap::new(),
            launched_sources: HashMap::new(),
            auto_accepted: HashSet::new(),
            waiting: None,
            icons: HashMap::new(),
            lan: None,
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            detector: None,
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            detector_started: None,
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            detector_relays: false,
        }
    }

    /// Whether the app runs the detector: to detect games or
    /// apps and devices, or to relay IVE.
    fn detector_wanted(&self) -> bool {
        let settings = &self.settings;
        settings.detect_games
            || settings.detect_ofs
            || settings.detect_mpv
            || settings.detect_devices
            || settings.detect_players
            || settings.detect_intiface
            || self.relays_ive()
    }

    /// Takes the hub's live announcements and offers those the settings allow.
    fn hear(&mut self, peers: Vec<Peer>) {
        self.heard = peers;
        // The hub already keeps one entry for a launch heard from several
        // addresses.
        self.peers = self
            .heard
            .iter()
            .filter(|peer| self.detection_allows(peer))
            .cloned()
            .collect();
    }

    /// Whether the settings offer `peer`: what the detector found only while
    /// its kind's detection is on.
    fn detection_allows(&self, peer: &Peer) -> bool {
        let announcement = &peer.announcement;
        let settings = &self.settings;
        // The detection settings are about this machine; the local network
        // has its own.
        if peer.address.is_some() {
            return settings.lan;
        }
        (settings.detect_ofs || announcement.id != OFS_DETECTOR_ID)
            && (settings.detect_mpv || announcement.service(MPV_PROTOCOL).is_none())
            && (settings.detect_devices || announcement.service(TCODE_SERIAL_PROTOCOL).is_none())
            && (settings.detect_players
                || (announcement.service(VLC_PROTOCOL).is_none()
                    && announcement.service(MPC_PROTOCOL).is_none()))
            && (settings.detect_intiface || announcement.service(BUTTPLUG_PROTOCOL).is_none())
    }

    /// Starts or stops listening on the local network as the settings say,
    /// once the hub runs.
    fn apply_lan(&mut self) {
        let Some(hub) = &self.hub else {
            return;
        };
        let wanted = self.settings.enabled && self.settings.lan;
        if !wanted {
            hub.stop_lan();
            self.lan = None;
            return;
        }
        if hub.lan_running() {
            return;
        }
        let hosts = &self.settings.lan_hosts;
        for host in hosts {
            if funlink::lan_host(host, funlink::LAN_PORT).is_none() {
                log::warn!("Funlink skips the address {host:?}, which is not an IP address");
            }
        }
        let started = hub.start_lan(funlink::LanOptions::new(hosts));
        match &started {
            Ok(ports) => log::info!(
                "Funlink listens on the local network on ports {} and {}",
                ports.beacon,
                ports.mdns
            ),
            Err(error) => log::warn!("Funlink cannot listen on the local network: {error}"),
        }
        self.lan = Some(started.map_err(|error| error.to_string()));
    }

    /// Whether the detector relays IVE: when it is on and IVE is installed.
    fn relays_ive(&self) -> bool {
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        return self.ive.enabled
            && rfp_adapters::sources::ive::companion::Handoff::user().installed();
        #[cfg(not(any(target_os = "linux", target_os = "macos")))]
        false
    }

    /// Whether the app or game of the offer key `key` is never offered.
    fn never(&self, key: &str) -> bool {
        self.settings
            .never_ask
            .iter()
            .any(|never| never.key() == key)
    }

    /// Whether the app or game of the offer key `key` connects without
    /// asking.
    fn always(&self, key: &str) -> bool {
        self.settings
            .always_connect
            .iter()
            .any(|always| always.key() == key)
    }

    /// The settings to save: the lists the profile supplied, since the
    /// answers given in the app are saved beside it.
    pub fn saved_settings(&self) -> FunlinkSettings {
        let mut settings = self.settings.clone();
        if let Some(store) = &self.never_ask_store {
            settings.never_ask.clone_from(&store.supplied);
        }
        if let Some(store) = &self.always_connect_store {
            settings.always_connect.clone_from(&store.supplied);
        }
        settings
    }

    /// Saves a never-ask answer given in the app.
    fn change_never_ask(&mut self, change: impl FnOnce(&mut NeverAskChanges, &[NeverAsk])) {
        if let Some(store) = &self.never_ask_store {
            store.change(&mut self.settings.never_ask, change);
        }
    }

    /// Saves an always-connect answer given in the app.
    fn change_always_connect(&mut self, change: impl FnOnce(&mut NeverAskChanges, &[NeverAsk])) {
        if let Some(store) = &self.always_connect_store {
            store.change(&mut self.settings.always_connect, change);
        }
    }

    fn icon(&mut self, peer: &Peer) -> Option<Arc<gpui::Image>> {
        let announcement = &peer.announcement;
        let key = format!(
            "{}:{}",
            announcement.id,
            announcement.icon.as_ref().map_or(0, String::len)
        );
        self.icons
            .entry(key)
            .or_insert_with(|| {
                announcement
                    .icon_png()
                    .map(|png| Arc::new(gpui::Image::from_bytes(gpui::ImageFormat::Png, png)))
            })
            .clone()
    }

    /// Stops the detector this app started; a user service keeps running,
    /// and so does a detector that relays IVE, since the IVE Companion then
    /// listens where only the bridge leads. The detector says goodbye on
    /// SIGTERM, so its game cards close at once.
    pub fn stop_detector(&mut self) {
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        if self.detector_relays {
            return;
        }
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        if let Some(mut detector) = self.detector.take() {
            let pid = rustix::process::Pid::from_child(&detector);
            let _ = rustix::process::kill_process(pid, rustix::process::Signal::TERM);
            // Wait briefly, so a detector started right after does not find
            // the outgoing one still holding the lock.
            let deadline = std::time::Instant::now() + DETECTOR_EXIT;
            while detector.try_wait().is_ok_and(|status| status.is_none())
                && std::time::Instant::now() < deadline
            {
                std::thread::sleep(Duration::from_millis(10));
            }
            if detector.try_wait().is_ok_and(|status| status.is_none()) {
                let _ = detector.kill();
                let _ = detector.wait();
            }
        }
    }
}

impl Player {
    /// Fills in what the Doctor settings page reports about Funlink.
    pub(super) fn funlink_compatibility(&mut self, session: &mut super::compatibility::Session) {
        let funlink = &mut self.funlink;
        session.funlink = funlink
            .settings
            .enabled
            .then(|| funlink.hub.as_ref().map(Hub::port));
        session.funlink_lan = funlink.lan.clone().map(|ports| super::compatibility::Lan {
            ports,
            hosts: funlink.settings.lan_hosts.len(),
            peers: funlink
                .heard
                .iter()
                .filter(|peer| peer.address.is_some())
                .count(),
        });
        session.detect_games = funlink.settings.detect_games;
        session.detect_apps = funlink.settings.detect_ofs
            || funlink.settings.detect_mpv
            || funlink.settings.detect_devices
            || funlink.settings.detect_players
            || funlink.settings.detect_intiface;
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        {
            session.detector_child = funlink
                .detector
                .as_mut()
                .is_some_and(|child| child.try_wait().is_ok_and(|status| status.is_none()));
        }
    }
}

impl Player {
    /// Starts what the settings enable: the hub and the game detector.
    /// Starts what the settings enable: the hub and the detector, which
    /// detects games and relays IVE.
    pub(super) fn start_funlink(&mut self, cx: &mut Context<Self>) {
        self.watch_funlink_notifications(cx);
        if self.funlink.settings.enabled {
            self.start_funlink_hub(cx);
        }
        if self.funlink.detector_wanted() {
            self.start_game_detector();
        }
    }

    pub(super) fn set_funlink_enabled(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.funlink.settings.enabled = enabled;
        if enabled {
            if self.funlink.hub.is_none() {
                self.start_funlink_hub(cx);
            }
        } else {
            self.funlink.generation += 1;
            self.funlink.hub = None;
            self.funlink.hear(Vec::new());
        }
        cx.notify();
    }

    pub(super) fn set_manual_services(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.funlink.settings.manual_services = enabled;
        cx.notify();
    }

    pub(super) fn set_game_detection(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.funlink.settings.detect_games = enabled;
        if enabled {
            self.start_game_detector();
        } else if !self.funlink.detector_wanted() {
            self.funlink.stop_detector();
        }
        self.sync_funlink_states();
        cx.notify();
    }

    pub(super) fn set_ofs_detection(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.set_detection(|settings| settings.detect_ofs = enabled, enabled, cx);
    }

    pub(super) fn set_mpv_detection(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.set_detection(|settings| settings.detect_mpv = enabled, enabled, cx);
    }

    pub(super) fn set_device_detection(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.set_detection(|settings| settings.detect_devices = enabled, enabled, cx);
    }

    pub(super) fn set_player_detection(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.set_detection(|settings| settings.detect_players = enabled, enabled, cx);
    }

    pub(super) fn set_intiface_detection(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.set_detection(|settings| settings.detect_intiface = enabled, enabled, cx);
    }

    /// Off, what the detector finds of a kind is no longer offered, even by a
    /// detector that keeps running for games, IVE or as a user service.
    fn set_detection(
        &mut self,
        change: impl FnOnce(&mut FunlinkSettings),
        enabled: bool,
        cx: &mut Context<Self>,
    ) {
        change(&mut self.funlink.settings);
        if enabled {
            self.start_game_detector();
        } else if !self.funlink.detector_wanted() {
            self.funlink.stop_detector();
        }
        self.funlink.hear(self.funlink.heard.clone());
        self.sync_funlink_states();
        self.announce_funlink_offer(cx);
        cx.notify();
    }

    /// Every detector follows the choice while the app runs, and the
    /// profile after it closes. Turned off, the relaying detector moves the
    /// IVE Companion back and exits.
    pub(super) fn set_ive_bridge(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.funlink.ive.enabled = enabled;
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        {
            use rfp_adapters::sources::ive::companion::{Choice, Handoff};
            let choice = Choice {
                pid: std::process::id(),
                enabled,
            };
            if let Some(path) = Choice::path()
                && let Err(error) = choice.save(&path)
            {
                log::warn!("Cannot save {}: {error}", path.display());
            }
            if enabled {
                self.start_game_detector();
            } else if !detector_running() && Handoff::user().installed() {
                // Without a detector, one starts to move the Companion back.
                self.spawn_detector(true);
            }
        }
        self.sync_funlink_states();
        cx.notify();
    }

    /// Turning the chime on plays it, so the user hears what it sounds like.
    pub(super) fn set_funlink_sound(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.funlink.settings.sound = enabled;
        if enabled {
            chime::play();
        }
        cx.notify();
    }

    pub(super) fn set_funlink_remember(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.funlink.settings.remember = enabled;
        cx.notify();
    }

    pub(super) fn set_funlink_animation(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.funlink.settings.animate = enabled;
        cx.notify();
    }

    pub(super) fn set_funlink_notifications(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.funlink.settings.notify = enabled;
        cx.notify();
    }

    pub(super) fn play_funlink_chime() {
        chime::play();
    }

    pub(super) fn never_ask(&self) -> &[NeverAsk] {
        &self.funlink.settings.never_ask
    }

    pub(super) fn always_connect(&self) -> &[NeverAsk] {
        &self.funlink.settings.always_connect
    }

    /// Asks again before connecting the app or game whose answer has the key
    /// `key`, see [`NeverAsk::key`].
    pub(super) fn forget_always_connect(&mut self, key: &str, cx: &mut Context<Self>) {
        self.funlink
            .settings
            .always_connect
            .retain(|always| always.key() != key);
        self.funlink
            .change_always_connect(|changes, supplied| changes.remove(key, supplied));
        cx.notify();
    }

    /// Connects the app or game of an accepted offer without asking from now
    /// on, unless the settings ask each time.
    fn remember_connect(&mut self, peer: &Peer, offer: &Offer) {
        let key = offer_key(peer, offer);
        if !self.funlink.settings.remember || self.funlink.always(&key) {
            return;
        }
        let always = answer_entry(peer, offer);
        self.funlink.settings.always_connect.push(always.clone());
        self.funlink
            .change_always_connect(|changes, supplied| changes.add(always, supplied));
    }

    /// Offers again the app or game whose answer has the key `key`, see
    /// [`NeverAsk::key`].
    pub(super) fn forget_never_ask(&mut self, key: &str, cx: &mut Context<Self>) {
        self.funlink
            .settings
            .never_ask
            .retain(|never| never.key() != key);
        self.funlink
            .change_never_ask(|changes, supplied| changes.remove(key, supplied));
        // Asks again while the app or game still runs.
        self.funlink
            .dismissed
            .retain(|(dismissed, _)| dismissed != key);
        self.funlink.played.retain(|(played, _)| played != key);
        cx.notify();
    }

    /// Turns listening on the local network on or off.
    pub(super) fn set_funlink_lan(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.funlink.settings.lan = enabled;
        self.funlink.apply_lan();
        self.funlink.hear(self.funlink.heard.clone());
        self.sync_funlink_states();
        cx.notify();
    }

    /// Sets the addresses on the local network that are also asked
    /// directly, restarting the listener with them.
    pub(super) fn set_funlink_lan_hosts(&mut self, hosts: Vec<String>, cx: &mut Context<Self>) {
        if self.funlink.settings.lan_hosts == hosts {
            return;
        }
        self.funlink.settings.lan_hosts = hosts;
        if let Some(hub) = &self.funlink.hub {
            hub.stop_lan();
        }
        self.funlink.apply_lan();
        cx.notify();
    }

    /// Asks the local network for its apps and devices now.
    pub(super) fn search_funlink_lan(&mut self) {
        if let Some(hub) = &self.funlink.hub {
            hub.search();
        }
    }

    fn start_funlink_hub(&mut self, cx: &mut Context<Self>) {
        self.funlink.generation += 1;
        let generation = self.funlink.generation;
        let info = HubInfo {
            id: format!("rustyfunplayer-{}", funlink::new_session()),
            name: "RustyFunPlayer".into(),
            version: Some(env!("CARGO_PKG_VERSION").into()),
        };
        self.refresh_funlink_states(generation, cx);
        let ports = funlink::ports();
        let task = self.runtime.spawn(async move {
            let protocols = [
                OFS_PROTOCOL,
                OFS_EXTENDED_PROTOCOL,
                OFS_FAPLAND_PROTOCOL,
                EDI_PROTOCOL,
                MPV_PROTOCOL,
                TCODE_SERIAL_PROTOCOL,
                TCODE_UDP_PROTOCOL,
                TCODE_TCP_PROTOCOL,
                TCODE_WS_PROTOCOL,
                VLC_PROTOCOL,
                MPC_PROTOCOL,
                BUTTPLUG_PROTOCOL,
            ];
            Hub::start(info, protocols.map(Into::into).to_vec(), &ports).await
        });
        cx.spawn(async move |this, cx| {
            let hub = match task.await {
                Ok(Ok(hub)) => hub,
                Ok(Err(error)) => {
                    log::warn!("Funlink is unavailable: {error}");
                    return;
                }
                Err(error) => {
                    log::warn!("Funlink did not start: {error}");
                    return;
                }
            };
            log::info!("Funlink listens on port {}", hub.port());
            let mut peers = hub.subscribe();
            let started = this.update(cx, |this, _| {
                if this.funlink.generation != generation {
                    return false;
                }
                this.funlink.hub = Some(hub);
                this.funlink.apply_lan();
                true
            });
            if !matches!(started, Ok(true)) {
                return;
            }
            // Peers that announced before this point are already in the
            // snapshot; identical heartbeats would not publish them again.
            loop {
                let live = peers.borrow_and_update().clone();
                let current = this.update(cx, |this, cx| {
                    if this.funlink.generation != generation {
                        return false;
                    }
                    this.funlink.hear(live);
                    this.sync_funlink_states();
                    this.announce_funlink_offer(cx);
                    this.accept_launched_offer(cx);
                    cx.notify();
                    true
                });
                if !matches!(current, Ok(true)) {
                    return;
                }
                if peers.changed().await.is_err() {
                    return;
                }
            }
        })
        .detach();
    }

    /// Keeps peer states current while the hub of `generation` runs.
    fn refresh_funlink_states(&mut self, generation: u64, cx: &mut Context<Self>) {
        let timer = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            loop {
                timer.timer(STATE_REFRESH).await;
                let alive = this.update(cx, |this, cx| {
                    let alive = this.funlink.generation == generation;
                    if alive {
                        let accepting = this.funlink.accepting.is_some();
                        this.sync_funlink_states();
                        // A card may also appear because a source disconnected.
                        this.announce_funlink_offer(cx);
                        this.accept_launched_offer(cx);
                        // A failed attempt brings the card back for a retry.
                        if accepting && this.funlink.accepting.is_none() {
                            cx.notify();
                        }
                    }
                    alive
                });
                if !matches!(alive, Ok(true)) {
                    return;
                }
            }
        })
        .detach();
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    fn start_game_detector(&mut self) {
        let relays = self.funlink.relays_ive();
        if let Some(detector) = &mut self.funlink.detector
            && detector.try_wait().is_ok_and(|status| status.is_none())
        {
            // A detector that only detects games gives way to one that also
            // relays IVE. A relaying one exits by itself once it is off.
            if self.funlink.detector_relays || !relays {
                return;
            }
            self.funlink.stop_detector();
        }
        self.funlink.detector_started = Some(std::time::Instant::now());
        // A user service, or a detector that relays IVE, already runs; check
        // again later.
        if detector_running() {
            return;
        }
        self.spawn_detector(relays);
    }

    /// Starts the detector: tied to the app, or relaying IVE on its own,
    /// so the Companion stays reachable after the app closes.
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    fn spawn_detector(&mut self, relays: bool) {
        use std::os::unix::process::CommandExt;
        // Packages install it beside the app; development builds share a target folder.
        let program = std::env::var_os("RFP_DETECTOR")
            .map(PathBuf::from)
            .or_else(|| {
                let beside = std::env::current_exe()
                    .ok()?
                    .with_file_name("rustyfunplayer-detect");
                beside.is_file().then_some(beside)
            })
            .unwrap_or_else(|| PathBuf::from("rustyfunplayer-detect"));
        let mut command = std::process::Command::new(&program);
        if relays {
            // Its own process group keeps it out of the app's terminal.
            command.arg("--while-ive").process_group(0);
        } else {
            command
                .args(["--parent".to_owned(), std::process::id().to_string()])
                .args(["--ive", "off"]);
        }
        let spawned = command
            .args(["--edi-port".to_owned(), self.edi.settings.port.to_string()])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .spawn();
        match spawned {
            Ok(child) => {
                self.funlink.detector = Some(child);
                self.funlink.detector_relays = relays;
            }
            Err(error) => log::warn!(
                "Cannot start the EDI game detector {}: {error}",
                program.display()
            ),
        }
    }

    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    fn start_game_detector(&mut self) {}
}

/// Whether a detector runs for this user, such as the user service. Each
/// one holds the same per-user lock while it runs.
#[cfg(any(target_os = "linux", target_os = "macos"))]
pub(super) fn detector_running() -> bool {
    use rfp_adapters::detector_instance;
    detector_instance::held(&detector_instance::detector_name())
}

impl Player {
    /// Whether the app plays `offer` right now.
    fn offer_connected(&self, offer: &Offer) -> bool {
        // A device plays whichever source plays.
        match offer {
            Offer::Serial { device_id } => {
                return self.serial_device_connection(device_id) == Some(Connection::Connected);
            }
            Offer::Intiface { endpoint } => {
                return self.buttplug_connection(endpoint) == Some(Connection::Connected);
            }
            Offer::Network { transport, address } => {
                return self.network_connection(*transport, address) == Some(Connection::Connected);
            }
            _ => {}
        }
        if self.connection != Connection::Connected {
            return false;
        }
        let web_connected = |kind: SourceKind, endpoint: &str| {
            self.current_kind() == Some(kind)
                && self.web_connected.as_deref().is_some_and(|connected| {
                    funlink::same_endpoint(
                        &format!("http://{connected}/"),
                        &format!("http://{endpoint}/"),
                    )
                })
        };
        match offer {
            Offer::Serial { .. } | Offer::Intiface { .. } | Offer::Network { .. } => false,
            Offer::Vlc { endpoint, .. } => web_connected(SourceKind::Vlc, endpoint),
            Offer::Mpc { endpoint } => web_connected(SourceKind::Mpc, endpoint),
            Offer::Mpv { socket } => {
                self.current_kind() == Some(SourceKind::Mpv)
                    && self
                        .mpv_connected
                        .as_deref()
                        .is_some_and(|connected| same_socket(connected, socket))
            }
            Offer::Ofs { endpoint, kind } => self
                .current_source
                .filter(|source| source.kind == *kind)
                .and_then(|source| self.ofs.get(&source)?.connected.as_ref())
                .is_some_and(|connected| funlink::same_endpoint(connected, endpoint)),
            Offer::Edi {
                root, config, port, ..
            } => {
                // A game that asked for a port is only reached on that port.
                self.current_kind() == Some(SourceKind::Edi)
                    && self
                        .edi
                        .active_game()
                        .is_some_and(|game| super::edi::same_game(game, root, config))
                    && port.is_none_or(|port| {
                        self.edi
                            .status
                            .as_ref()
                            .is_some_and(|status| status.port == port)
                    })
            }
        }
    }

    /// Tells each peer whether it is connected or declined, and reaps a
    /// detector that exited because another one already runs.
    fn sync_funlink_states(&mut self) {
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        {
            if let Some(detector) = &mut self.funlink.detector
                && detector.try_wait().is_ok_and(|status| status.is_some())
            {
                self.funlink.detector = None;
                self.funlink.detector_relays = false;
            }
            if self.funlink.detector_wanted()
                && self.funlink.detector.is_none()
                && self
                    .funlink
                    .detector_started
                    .is_none_or(|started| started.elapsed() >= DETECTOR_RETRY)
            {
                self.start_game_detector();
            }
        }
        if let Some(accepting) = self.funlink.accepting.clone()
            && !accepting.discovering
        {
            if self.offer_connected(&accepting.offer) {
                // Playing an offered app or game answers it for the launch.
                // A game played without the port it asks for, from the
                // detector's offer, answers only that offer, so the game's
                // own announcement of another port stays offered.
                let answer = (accepting.key, accepting.session);
                if matches!(accepting.offer, Offer::Edi { port: None, .. }) {
                    self.funlink.played.insert(answer);
                } else {
                    self.funlink.dismissed.insert(answer);
                }
                self.funlink.accepting = None;
            } else if match &accepting.offer {
                // A device's output settles on its own.
                Offer::Serial { device_id } => !self
                    .serial_device_connection(device_id)
                    .is_some_and(Connection::busy),
                Offer::Intiface { endpoint } => !self
                    .buttplug_connection(endpoint)
                    .is_some_and(Connection::busy),
                Offer::Network { transport, address } => !self
                    .network_connection(*transport, address)
                    .is_some_and(Connection::busy),
                _ => matches!(
                    self.connection,
                    Connection::Disconnected | Connection::Connected
                ),
            } {
                // The attempt failed or another source connected; a failed
                // offer stays available to retry.
                self.funlink.accepting = None;
            }
        }
        let games = self.funlink.settings.detect_games;
        for peer in &self.funlink.peers {
            if let Some(offer) = offer(peer, games) {
                self.funlink.launches.note(peer, &offer_key(peer, &offer));
            }
        }
        let Some(hub) = &self.funlink.hub else {
            return;
        };
        let connected = connected_peers(
            &self.funlink.peers,
            games,
            &self.funlink.launches,
            |offer| self.offer_connected(offer),
        );
        for peer in &self.funlink.heard {
            if !self.funlink.peers.contains(peer) {
                hub.set_state(peer.address, &peer.announcement.id, None);
            }
        }
        for peer in &self.funlink.peers {
            let announcement = &peer.announcement;
            let Some(key) = offer(peer, games).map(|offer| offer_key(peer, &offer)) else {
                hub.set_state(peer.address, &announcement.id, None);
                continue;
            };
            let answered = (key.clone(), announcement.session.clone());
            let state = if connected.contains(&answered) {
                Some(PeerState::Connected)
            } else if self.funlink.never(&key) || self.answered(&answered) {
                Some(PeerState::Dismissed)
            } else {
                None
            };
            hub.set_state(peer.address, &announcement.id, state);
        }
        // Connected by hand counts as answered too: disconnecting does not
        // bring the card back for this announcement.
        self.funlink.played.extend(connected);
        // An answer given through one announcement holds for every live
        // announcement of the launch, even after that one goes away, such as
        // when the detector restarts while the game runs.
        let inherited = inherited_answers(
            &self.funlink.dismissed,
            &self.funlink.launches,
            &self.funlink.peers,
            games,
        );
        self.funlink.dismissed.extend(inherited);
    }

    /// Whether the user answered this launch: its own session, or the session
    /// of another live announcement of the same game, such as the detector's
    /// when the game announces itself later.
    fn answered(&self, answer: &(String, String)) -> bool {
        answered(
            &self.funlink.dismissed,
            &self.funlink.played,
            &self.funlink.launches,
            &self.funlink.peers,
            self.funlink.settings.detect_games,
            answer,
        )
    }

    /// The peer to offer now: none while a source connects or disconnects
    /// or an accepted offer connects, and never one the user declined. While
    /// a source plays, only an app or game the user always connects is
    /// offered, to switch to it. Background source scans do not hide the card, so it
    /// does not flicker.
    fn funlink_offer(&self) -> Option<(Peer, Offer)> {
        let playing = self.session.is_some();
        if (playing && self.connection != Connection::Connected)
            || self.connection == Connection::Disconnecting
            || self.funlink.accepting.is_some()
        {
            return None;
        }
        let games = self.funlink.settings.detect_games;
        let candidates: Vec<(&Peer, Offer, String)> = self
            .funlink
            .peers
            .iter()
            .filter_map(|peer| {
                let offer = offer(peer, games)?;
                let key = offer_key(peer, &offer);
                let session = &peer.announcement.session;
                let answered = (key.clone(), session.clone());
                // A game started from the Source page connects by itself and
                // asks only when that failed.
                let launched =
                    self.launched_game(&offer) && !self.funlink.auto_accepted.contains(&answered);
                let switch = || self.funlink.always(&key) && !self.offer_connected(&offer);
                // A device plays along with any source; one whose output
                // connects it by itself needs no card.
                let device = match &offer {
                    Offer::Serial { device_id } => {
                        if self.serial_device_auto_connects(device_id) {
                            return None;
                        }
                        true
                    }
                    Offer::Intiface { endpoint } => {
                        if self.buttplug_auto_connects(endpoint) {
                            return None;
                        }
                        true
                    }
                    Offer::Network { transport, address } => {
                        if self.network_auto_connects(*transport, address) {
                            return None;
                        }
                        true
                    }
                    _ => false,
                };
                (!self.funlink.never(&key)
                    && !self.answered(&answered)
                    && !launched
                    && self.funlink.launches.latest(&key, session)
                    && (!playing || device || switch()))
                .then_some((peer, offer, key))
            })
            .collect();
        let (_, _, first) = candidates.first()?;
        // A game that announces itself knows its port; prefer it over the
        // detector's announcement of the same game.
        let (peer, offer, _) = candidates
            .iter()
            .find(|(_, offer, key)| {
                key == first && matches!(offer, Offer::Edi { port: Some(_), .. })
            })
            .or_else(|| candidates.first())?;
        Some(((*peer).clone(), offer.clone()))
    }

    /// Lets the announcements of the game `id`, started from the mixer's
    /// Source page, connect without asking.
    pub(super) fn note_launched_game(&mut self, id: &str) {
        let now = std::time::Instant::now();
        self.funlink
            .launched
            .retain(|_, started| now.duration_since(*started) < LAUNCH_GRACE);
        self.funlink.launched.insert(id.to_owned(), now);
    }

    /// Lets the announcements of the app of `source`, started from the
    /// mixer's Source page, connect that source without asking.
    pub(super) fn note_launched_source(&mut self, source: SourceId) {
        let now = std::time::Instant::now();
        self.funlink
            .launched_sources
            .retain(|_, started| now.duration_since(*started) < LAUNCH_GRACE);
        self.funlink.launched_sources.insert(source, now);
    }

    /// The listed source of `kind` whose app was started from the Source
    /// page lately.
    fn launched_source(&self, kind: SourceKind) -> Option<SourceId> {
        self.funlink
            .launched_sources
            .iter()
            .filter(|(source, started)| {
                source.kind == kind
                    && started.elapsed() < LAUNCH_GRACE
                    && self.source_is_visible(**source)
            })
            .max_by_key(|(_, started)| **started)
            .map(|(source, _)| *source)
    }

    /// Whether `offer` is a game or app started from the Source page lately.
    fn launched_game(&self, offer: &Offer) -> bool {
        match offer {
            Offer::Edi { root, config, .. } => self
                .edi
                .game_in(root, config)
                .and_then(|game| self.funlink.launched.get(&game.id))
                .is_some_and(|started| started.elapsed() < LAUNCH_GRACE),
            Offer::Ofs { kind, .. } => self.launched_source(*kind).is_some(),
            Offer::Vlc { .. } => self.launched_source(SourceKind::Vlc).is_some(),
            Offer::Mpc { .. } => self.launched_source(SourceKind::Mpc).is_some(),
            Offer::Mpv { .. }
            | Offer::Serial { .. }
            | Offer::Intiface { .. }
            | Offer::Network { .. } => false,
        }
    }

    /// The announcement of a launched game that is not played yet, with its
    /// answer. The game's own announcement knows its port and comes first.
    /// Another source the user connected meanwhile stays connected.
    fn launched_offer(&self) -> Option<(Peer, Offer, (String, String))> {
        if self.funlink.accepting.is_some()
            || self.connection.busy()
            || (self.session.is_some() && self.current_kind() != Some(SourceKind::Edi))
        {
            return None;
        }
        let games = self.funlink.settings.detect_games;
        let candidates: Vec<(&Peer, Offer, (String, String))> = self
            .funlink
            .peers
            .iter()
            .filter_map(|peer| {
                let offer = offer(peer, games)?;
                let answer = (offer_key(peer, &offer), peer.announcement.session.clone());
                (self.launched_game(&offer)
                    && !self.funlink.auto_accepted.contains(&answer)
                    && !self.answered(&answer)
                    && !self.offer_connected(&offer)
                    && self.funlink.launches.latest(&answer.0, &answer.1))
                .then_some((peer, offer, answer))
            })
            .collect();
        candidates
            .iter()
            .find(|(_, offer, _)| matches!(offer, Offer::Edi { port: Some(_), .. }))
            .or_else(|| candidates.first())
            .map(|(peer, offer, answer)| ((*peer).clone(), offer.clone(), answer.clone()))
    }

    /// Connects a launched game's announcement without a card, once per
    /// announcement.
    fn accept_launched_offer(&mut self, cx: &mut Context<Self>) {
        if self.launched_offer().is_none() {
            return;
        }
        let window = self.main_window;
        cx.spawn(async move |this, cx| {
            let _ = cx.update_window(window, |_, window, cx| {
                let _ = this.update(cx, |this, cx| {
                    if let Some((peer, offer, answer)) = this.launched_offer() {
                        this.funlink.auto_accepted.insert(answer);
                        this.accept_offer(peer, offer, window, cx);
                    }
                });
            });
        })
        .detach();
    }

    /// Chimes and posts a notification, as the settings ask, the first time
    /// a launch is offered. Another announcement of the same launch, such
    /// as the game's own after the detector's, stays quiet.
    fn announce_funlink_offer(&mut self, cx: &mut Context<Self>) {
        let Some((peer, offer)) = self.funlink_offer() else {
            return;
        };
        let key = offer_key(&peer, &offer);
        // An app or game the user always connects connects by itself while no
        // other source plays; the card stays for a failed attempt.
        let device = offer.kind().plays_beside_source();
        let switching = self.session.is_some() && !device;
        let automatic = !switching && self.funlink.always(&key);
        if automatic && !device && self.connection.busy() {
            return;
        }
        let session = &peer.announcement.session;
        let launches = &self.funlink.launches;
        if self.funlink.announced.iter().any(|(announced, other)| {
            announced == &key && (other == session || launches.same(other, session))
        }) {
            return;
        }
        self.funlink
            .announced
            .insert((key.clone(), session.clone()));
        if automatic {
            // The detector does not know a game's port; the game may still
            // announce itself with it.
            let wait = matches!(offer, Offer::Edi { port: None, .. }).then_some(GAME_ANNOUNCE_WAIT);
            self.connect_remembered(key, wait, cx);
            return;
        }
        let settings = &self.funlink.settings;
        if settings.sound {
            chime::play();
        }
        if settings.notify {
            let kind = offer.kind();
            let name = &peer.announcement.name;
            cx.show_system_notification(gpui::SystemNotification {
                tag: format!("{NOTIFICATION_TAG}{key}").into(),
                title: tr().msg_funlink_available(name).into(),
                body: tr()
                    .msg_funlink_notification_body(name, self.offer_detail(&peer, &offer))
                    .into(),
                actions: vec![
                    gpui::SystemNotificationAction {
                        id: NOTIFICATION_ACCEPT.into(),
                        label: accept_label(kind, switching).into(),
                    },
                    gpui::SystemNotificationAction {
                        id: NOTIFICATION_LATER.into(),
                        label: tr().msg_funlink_not_now().into(),
                    },
                ],
            });
        }
    }

    /// Connects the offer of `key`, which the user always connects, after
    /// `wait`, unless another source plays by then. With a wait, its card
    /// stays hidden until then; the game's own announcement, which knows its
    /// port, is preferred if it came meanwhile.
    fn connect_remembered(&mut self, key: String, wait: Option<Duration>, cx: &mut Context<Self>) {
        if wait.is_some() {
            self.funlink.waiting = Some(key.clone());
        }
        let window = self.main_window;
        let timer = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            if let Some(wait) = wait {
                timer.timer(wait).await;
            }
            let _ = cx.update_window(window, |_, window, cx| {
                let _ = this.update(cx, |player, cx| {
                    if player.funlink.waiting.as_ref() == Some(&key) {
                        player.funlink.waiting = None;
                    }
                    // Another source may play meanwhile; then the card asks.
                    let current = player
                        .funlink_offer()
                        .filter(|(peer, offer)| offer_key(peer, offer) == key);
                    if let Some((peer, offer)) = current
                        && (offer.kind().plays_beside_source()
                            || (player.session.is_none() && !player.connection.busy()))
                    {
                        player.accept_offer(peer, offer, window, cx);
                    }
                    cx.notify();
                });
            });
        })
        .detach();
    }

    /// Answers the offer from its notification. Clicking the notification
    /// itself shows the window.
    fn watch_funlink_notifications(&self, cx: &mut Context<Self>) {
        let player = cx.entity().downgrade();
        let window = self.main_window;
        cx.on_system_notification_response(move |response, cx| {
            let Some(key) = response.tag.strip_prefix(NOTIFICATION_TAG) else {
                return;
            };
            let key = key.to_owned();
            let _ = window.update(cx, |_, window, cx| {
                let _ = player.update(cx, |player, cx| {
                    // The card may be answered meanwhile, or show another offer;
                    // a notification left in the shade then only shows the window.
                    let current = player
                        .funlink_offer()
                        .filter(|(peer, offer)| offer_key(peer, offer) == key);
                    match (response.action_id.as_deref(), current) {
                        (Some(NOTIFICATION_LATER), Some((peer, offer))) => {
                            player.decline_offer(&peer, &offer, false, cx);
                        }
                        (Some(NOTIFICATION_LATER), None) => {}
                        (Some(NOTIFICATION_ACCEPT), Some((peer, offer))) => {
                            window.activate_window();
                            player.remember_connect(&peer, &offer);
                            player.accept_offer(peer, offer, window, cx);
                        }
                        _ => window.activate_window(),
                    }
                });
            });
        });
    }

    fn decline_offer(
        &mut self,
        peer: &Peer,
        declined: &Offer,
        never: bool,
        cx: &mut Context<Self>,
    ) {
        let key = offer_key(peer, declined);
        let games = self.funlink.settings.detect_games;
        // Every announcement of the same launch is answered at once.
        let launches = &self.funlink.launches;
        let sessions: Vec<String> = self
            .funlink
            .peers
            .iter()
            .filter(|other| {
                offer(other, games).is_some_and(|other_offer| offer_key(other, &other_offer) == key)
                    && launches.same(&peer.announcement.session, &other.announcement.session)
            })
            .map(|other| other.announcement.session.clone())
            .chain([peer.announcement.session.clone()])
            .collect();
        for session in sessions {
            self.funlink.dismissed.insert((key.clone(), session));
        }
        if never && self.funlink.always(&key) {
            self.funlink
                .settings
                .always_connect
                .retain(|always| always.key() != key);
            self.funlink
                .change_always_connect(|changes, supplied| changes.remove(&key, supplied));
        }
        if never && !self.funlink.never(&key) {
            let never = answer_entry(peer, declined);
            self.funlink.settings.never_ask.push(never.clone());
            self.funlink
                .change_never_ask(|changes, supplied| changes.add(never, supplied));
        }
        self.sync_funlink_states();
        cx.notify();
    }

    fn accept_offer(
        &mut self,
        peer: Peer,
        offer: Offer,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // A background source scan may be connecting; the click must not be
        // lost. A device connects beside any source.
        if self.connection.busy() && !offer.kind().plays_beside_source() {
            self.errors
                .report(tr().msg_funlink_still_connecting().into());
            return;
        }
        let announcement = &peer.announcement;
        let (id, session) = (announcement.id.clone(), announcement.session.clone());
        self.funlink.accepting = Some(Accepting {
            id: id.clone(),
            key: offer_key(&peer, &offer),
            session: session.clone(),
            offer: offer.clone(),
            discovering: false,
        });
        match offer {
            Offer::Mpv { socket } => {
                self.endpoint.update(cx, |input, cx| {
                    input.set_value(socket.to_string_lossy().as_ref(), window, cx);
                });
                self.activate_source(SourceKind::Mpv.into(), window, cx);
            }
            Offer::Serial { device_id } => self.connect_serial_device(&device_id, window, cx),
            Offer::Intiface { endpoint } => self.connect_buttplug_endpoint(&endpoint, window, cx),
            Offer::Network { transport, address } => {
                self.connect_network_address(transport, address, window, cx);
            }
            Offer::Vlc {
                endpoint,
                pid,
                start,
            } => {
                let source = self.web_source_for(SourceKind::Vlc, &endpoint, cx);
                self.list_source(source, cx);
                self.set_vlc_endpoint(source.index, &endpoint, window, cx);
                // Read now, from the running VLC, so the password never
                // passes through an announcement.
                #[cfg(any(target_os = "linux", target_os = "macos"))]
                let password = vlc::web_interface::running_password(pid, start);
                #[cfg(not(any(target_os = "linux", target_os = "macos")))]
                let password: Option<String> = {
                    let _ = (pid, start);
                    None
                };
                if let Some(password) = password {
                    self.set_vlc_password(source.index, &password, window, cx);
                }
                self.activate_source(source, window, cx);
            }
            Offer::Mpc { endpoint } => {
                let source = self.web_source_for(SourceKind::Mpc, &endpoint, cx);
                self.list_source(source, cx);
                if let Some(panel) = self.tcp_panel(source) {
                    panel.set_endpoint(&endpoint, window, cx);
                }
                self.activate_source(source, window, cx);
            }
            Offer::Ofs { endpoint, kind } => {
                let name = peer.announcement.name.clone();
                // An app started from the Source page plays in its source.
                let source = match self.launched_source(kind) {
                    Some(source) => source,
                    None => self.ofs_source_for(kind, &endpoint, &name, window, cx),
                };
                if let Some(panel) = self.ofs.get_mut(&source) {
                    panel.set_endpoint(&endpoint, window, cx);
                }
                self.adopt_announced_icon(source, &peer, cx);
                self.activate_source(source, window, cx);
            }
            Offer::Edi {
                root,
                executable,
                config,
                port,
            } => {
                if let Some(port) = port
                    && self.edi.port(cx) != port
                {
                    self.edi.set_port(port, window, cx);
                }
                if let Some(game) = self.edi.game_in(&root, &config).map(|game| game.id.clone()) {
                    self.select_edi_game(game, window, cx);
                    self.activate_source(SourceKind::Edi.into(), window, cx);
                    cx.notify();
                    return;
                }
                if let Some(accepting) = &mut self.funlink.accepting {
                    accepting.discovering = true;
                }
                let task = cx.background_executor().spawn(async move {
                    // The detector already found the gallery; the running program is
                    // the one to launch, in the folder offered around it.
                    EdiGame::discover(&config, &Steam::discover())
                        .map(|game| EdiGame {
                            executable: Some(executable),
                            ..game.in_folder(root)
                        })
                        .map_err(|error| error.to_string())
                });
                cx.spawn_in(window, async move |this, cx| {
                    let found = task.await;
                    let _ = this.update_in(cx, |this, window, cx| {
                        // The user may have connected something else meanwhile;
                        // then the game is only added to the library.
                        // The game may also have quit, which removes its card.
                        let live = this.funlink.peers.iter().any(|peer| {
                            peer.announcement.id == id && peer.announcement.session == session
                        });
                        let current = live
                            && this.funlink.accepting.as_ref().is_some_and(|accepting| {
                                accepting.discovering
                                    && accepting.id == id
                                    && accepting.session == session
                            });
                        if !live {
                            this.funlink.accepting = None;
                        }
                        let start = current && this.session.is_none() && !this.connection.busy();
                        if current && !start {
                            this.funlink.accepting = None;
                        }
                        match found {
                            Ok(game) => {
                                let game = this.edi.insert(game);
                                this.prepare_edi_library(cx);
                                if start {
                                    if let Some(accepting) = &mut this.funlink.accepting {
                                        accepting.discovering = false;
                                    }
                                    this.select_edi_game(game, window, cx);
                                    this.activate_source(SourceKind::Edi.into(), window, cx);
                                }
                            }
                            Err(error) => {
                                if current {
                                    this.funlink.accepting = None;
                                }
                                this.errors.report(error.into());
                            }
                        }
                        cx.notify();
                    });
                })
                .detach();
            }
        }
        cx.notify();
    }

    /// The source of `kind` that plays an offer of `endpoint` from the
    /// application `name`: a listed one already set to it, else the first
    /// source of the kind if it is not listed. Otherwise the service gets a
    /// new source named after the application, so each service keeps its
    /// own entry.
    fn ofs_source_for(
        &mut self,
        kind: SourceKind,
        endpoint: &str,
        name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> SourceId {
        let listed = self
            .source_tabs
            .iter()
            .copied()
            .filter(|source| source.kind == kind)
            .find(|source| {
                self.ofs.get(source).is_some_and(|panel| {
                    panel
                        .endpoint(cx)
                        .is_ok_and(|current| funlink::same_endpoint(&current, endpoint))
                })
            });
        let primary = SourceId::from(kind);
        if let Some(source) = listed {
            return source;
        }
        if !self.source_is_visible(primary) {
            return primary;
        }
        let Some(source) = self.add_source(kind, window, cx) else {
            return primary;
        };
        let name = service_name(name, endpoint, |label| {
            self.source_tabs
                .iter()
                .any(|&listed| self.source_label(listed) == label)
        });
        if let Some(name) = name {
            self.rename_source(source, &name, cx);
        }
        source
    }

    /// The VLC or MPC source to follow the player at `endpoint` in: one
    /// started from the Source page, else a listed one already set to it,
    /// else the first source of the kind.
    fn web_source_for(&self, kind: SourceKind, endpoint: &str, cx: &gpui::App) -> SourceId {
        let set_to = |source: SourceId| {
            let current = match kind {
                SourceKind::Vlc => self
                    .vlc
                    .get(&source.index)
                    .and_then(|panel| panel.endpoint(cx).ok()),
                _ => self.tcp_panel(source).and_then(|panel| panel.endpoint(cx)),
            };
            current.is_some_and(|current| {
                funlink::same_endpoint(
                    &format!("http://{current}/"),
                    &format!("http://{endpoint}/"),
                )
            })
        };
        self.launched_source(kind)
            .or_else(|| {
                self.source_tabs
                    .iter()
                    .copied()
                    .filter(|source| source.kind == kind)
                    .find(|source| set_to(*source))
            })
            .unwrap_or_else(|| kind.into())
    }

    /// Shows the icon `peer` announces on the tile of `source`, which keeps
    /// it in a file of its own. An icon the user chose stays.
    fn adopt_announced_icon(&mut self, source: SourceId, peer: &Peer, cx: &mut Context<Self>) {
        let (Some(png), Some(image)) = (peer.announcement.icon_png(), self.funlink.icon(peer))
        else {
            return;
        };
        let folder = self.edi.data().join("source-icons");
        if self
            .source_icons
            .get(&source)
            .is_some_and(|icon| !icon.starts_with(&folder))
        {
            return;
        }
        let name = peer.announcement.name.clone();
        let path = folder.join(format!("{}.png", source.key().replace(':', "-")));
        self.edi.remember_icon(path.clone(), image);
        let write = cx.background_executor().spawn({
            let path = path.clone();
            async move {
                std::fs::create_dir_all(&folder)?;
                std::fs::write(&path, png)
            }
        });
        cx.spawn(async move |this, cx| {
            let written = write.await;
            let _ = this.update(cx, |this, cx| match written {
                Ok(()) => {
                    // The user may have chosen an icon meanwhile.
                    if this
                        .source_icons
                        .get(&source)
                        .is_none_or(|icon| icon == &path)
                    {
                        this.source_icons.insert(source, path);
                        cx.notify();
                    }
                }
                Err(error) => {
                    let message = tr().msg_funlink_icon_failed(&name, error.to_string());
                    this.errors.report(message.into());
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Lists `source` and connects it, replacing a connected source.
    fn activate_source(&mut self, source: SourceId, window: &mut Window, cx: &mut Context<Self>) {
        if self.connection.busy() {
            self.funlink.accepting = None;
            return;
        }
        self.list_source(source, cx);
        if self.session.is_some() {
            self.disconnect_source(Some(source), window, cx);
        } else {
            self.connect_source(source, false, window, cx);
        }
    }

    /// The card that offers the first announced peer.
    pub(super) fn funlink_prompt(&mut self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let (peer, offer) = self.funlink_offer()?;
        if self.funlink.waiting.as_ref() == Some(&offer_key(&peer, &offer)) {
            return None;
        }
        let announcement = &peer.announcement;
        let kind = offer.kind();
        let theme = cx.theme();
        let (background, border, foreground, muted) = (
            theme.popover,
            theme.border,
            theme.popover_foreground,
            theme.muted_foreground,
        );
        let icon = match &offer {
            Offer::Edi { root, config, .. } => self
                .edi
                .game_in(root, config)
                .cloned()
                .map(|game| self.edi_icon(&game, 48.0, cx)),
            Offer::Ofs { .. }
            | Offer::Mpv { .. }
            | Offer::Serial { .. }
            | Offer::Vlc { .. }
            | Offer::Mpc { .. }
            | Offer::Intiface { .. }
            | Offer::Network { .. } => None,
        };
        let icon = icon.unwrap_or_else(|| match self.funlink.icon(&peer) {
            Some(image) => img(image)
                .size(px(48.0))
                .rounded(px(10.0))
                .into_any_element(),
            None => div()
                .size(px(48.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(10.0))
                .bg(border)
                .child(
                    Icon::default()
                        .path(match kind {
                            OfferKind::Game => "rfp/microsoft-xbox-controller.svg",
                            OfferKind::Device if !matches!(offer, Offer::Network { .. }) => {
                                "rfp/usb.svg"
                            }
                            OfferKind::App | OfferKind::Device | OfferKind::DeviceServer => {
                                "rfp/link-variant.svg"
                            }
                        })
                        .size(px(28.0)),
                )
                .into_any_element(),
        });
        let title = announcement.name.clone();
        let detail = self.offer_detail(&peer, &offer);
        let switching = self.session.is_some() && !kind.plays_beside_source();
        let id = announcement.id.clone();
        let entrance = gpui::ElementId::Name(
            format!(
                "funlink-enter-{}-{}",
                offer_key(&peer, &offer),
                announcement.session
            )
            .into(),
        );
        let animate = self.funlink.settings.animate && !cx.reduce_motion();
        let glow = theme.primary;
        let accept = {
            let (peer, offer) = (peer.clone(), offer.clone());
            cx.listener(move |player, _, window, cx| {
                cx.stop_propagation();
                player.remember_connect(&peer, &offer);
                player.accept_offer(peer.clone(), offer.clone(), window, cx);
            })
        };
        let later = {
            let (peer, offer) = (peer.clone(), offer.clone());
            cx.listener(move |player, _, _, cx| {
                cx.stop_propagation();
                player.decline_offer(&peer, &offer, false, cx);
            })
        };
        let never = {
            let offer = offer.clone();
            cx.listener(move |player, _, _, cx| {
                cx.stop_propagation();
                player.decline_offer(&peer, &offer, true, cx);
            })
        };
        let raised = self.errors.showing_snackbar();
        let card = div()
            .id(gpui::ElementId::Name(format!("funlink-offer-{id}").into()))
            .role(gpui::Role::Dialog)
            .aria_label(tr().msg_funlink_available(&title))
            .occlude()
            // The modern mixer's moving parts stay below the card.
            .relative()
            .child(self.live_cover())
            .w_full()
            .max_w(px(420.0))
            .p(px(16.0))
            .flex()
            .flex_col()
            .gap(px(12.0))
            .rounded(px(16.0))
            .border_1()
            .border_color(border)
            .shadow_lg()
            .bg(background)
            .text_color(foreground)
            .child(
                div().flex().items_center().gap(px(12.0)).child(icon).child(
                    div()
                        .flex()
                        .flex_col()
                        .min_w_0()
                        .gap(px(2.0))
                        .child(
                            div()
                                .text_size(px(16.0))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .truncate()
                                .child(title),
                        )
                        .child(div().text_size(px(13.0)).text_color(muted).child(detail)),
                ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        action(
                            "funlink-never",
                            ButtonKind::Text,
                            match kind {
                                OfferKind::Game => tr().msg_funlink_never_game(),
                                OfferKind::Device => tr().msg_funlink_never_device(),
                                OfferKind::App | OfferKind::DeviceServer => {
                                    tr().msg_funlink_never_app()
                                }
                            },
                            cx,
                        )
                        .on_click(never),
                    )
                    .child(div().flex_1())
                    .child(
                        action(
                            "funlink-later",
                            ButtonKind::Text,
                            tr().msg_funlink_not_now(),
                            cx,
                        )
                        .on_click(later),
                    )
                    .child(
                        action(
                            "funlink-connect",
                            ButtonKind::Filled,
                            accept_label(kind, switching),
                            cx,
                        )
                        .on_click(accept),
                    ),
            );
        // The card springs up from below, overshooting a little, while its
        // border glows in the accent color and fades to its usual one.
        let card = if animate {
            card.with_animation(
                entrance,
                gpui::Animation::new(CARD_ENTER),
                move |card, progress| {
                    let rise = overshoot((progress * 2.0).min(1.0));
                    let fade = 1.0 - (1.0 - progress).powi(3);
                    card.relative()
                        .top(px(32.0 * (1.0 - rise)))
                        .opacity((progress * 4.0).min(1.0))
                        .border_color(border.blend(glow.opacity(1.0 - fade)))
                },
            )
            .into_any_element()
        } else {
            card.into_any_element()
        };
        Some(
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom(px(if raised { 60.0 } else { 16.0 }))
                .flex()
                .justify_center()
                .px(px(12.0))
                .child(card),
        )
    }
}

impl Player {
    /// What the card and the notification say after the offered name. While
    /// another source plays, an app or game asks to switch from that one; a
    /// device plays along with it.
    fn offer_detail(&self, peer: &Peer, offer: &Offer) -> String {
        let tr = tr();
        let kind = offer.kind();
        let version = &peer.announcement.version;
        // A peer on the local network names its address, since anyone there
        // can announce any name.
        let running = match (kind, version, peer.address) {
            (OfferKind::Device, _, Some(address)) => tr.msg_funlink_device_at(address.to_string()),
            (_, Some(version), Some(address)) => {
                tr.msg_funlink_running_version_at(version, address.to_string())
            }
            (_, None, Some(address)) => tr.msg_funlink_running_at(address.to_string()),
            _ => Self::local_running(kind, offer, version.as_deref()),
        };
        let question = match self.current_source.filter(|_| self.session.is_some()) {
            _ if kind == OfferKind::Device => tr.msg_funlink_ask_device(),
            _ if kind == OfferKind::DeviceServer => tr.msg_funlink_ask_device_server(),
            Some(source) => tr.msg_funlink_ask_switch(self.source_label(source)),
            None if kind == OfferKind::Game => tr.msg_funlink_ask_play(),
            None => tr.msg_funlink_ask_connect(),
        };
        tr.msg_funlink_offer_detail(running, question)
    }

    /// What runs on this machine, for the card.
    fn local_running(kind: OfferKind, offer: &Offer, version: Option<&str>) -> String {
        let tr = tr();
        match (kind, version) {
            (OfferKind::Game, _) => tr.msg_funlink_running_edi(),
            (OfferKind::Device, _) if matches!(offer, Offer::Network { .. }) => {
                tr.msg_funlink_running()
            }
            (OfferKind::Device, _) => tr.msg_funlink_plugged_in(),
            (OfferKind::App | OfferKind::DeviceServer, Some(version)) => {
                tr.msg_funlink_running_version(version)
            }
            (OfferKind::App | OfferKind::DeviceServer, None) => tr.msg_funlink_running(),
        }
    }
}

/// The card's and the notification's accept action.
fn accept_label(kind: OfferKind, switching: bool) -> String {
    match (kind, switching) {
        (OfferKind::Device | OfferKind::DeviceServer, _) | (OfferKind::App, false) => {
            tr().msg_common_connect()
        }
        (_, true) => tr().msg_funlink_switch(),
        (OfferKind::Game, false) => tr().msg_common_play(),
    }
}

/// Whether two paths name one IPC socket, with mpv's `~/` expanded.
fn same_socket(first: &Path, second: &Path) -> bool {
    let resolve = |path: &Path| {
        let path = match path.strip_prefix("~") {
            Ok(rest) => std::env::var_os("HOME")
                .map_or_else(|| path.to_path_buf(), |home| PathBuf::from(home).join(rest)),
            Err(_) => path.to_path_buf(),
        };
        std::fs::canonicalize(&path).unwrap_or(path)
    };
    resolve(first) == resolve(second)
}

/// Eases out past the end and settles back, like a spring.
fn overshoot(progress: f32) -> f32 {
    const PULL: f32 = 1.70158;
    let from_end = progress - 1.0;
    1.0 + (PULL + 1.0) * from_end.powi(3) + PULL * from_end.powi(2)
}

/// The card's buttons: Material buttons in the mixer, the original flat
/// buttons with a blue-grey default action in the classic interface.
pub(super) fn action(
    id: &'static str,
    kind: ButtonKind,
    label: impl Into<gpui::SharedString>,
    cx: &gpui::App,
) -> Button {
    if super::ui::Interface::modern(cx) {
        return material::button(id, kind, label, None, cx);
    }
    let button = Button::new(id).small().label(label);
    match kind {
        ButtonKind::Filled => button
            .bg(gpui::rgb(colors::BLUE_GREY_500))
            .text_color(gpui::white())
            .px(px(12.0)),
        _ => button.ghost(),
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use rfp_adapters::sources::funlink::{Announcement, Service};
    use serde_json::json;

    use super::*;

    fn noted(peers: &[Peer]) -> Launches {
        let mut launches = Launches::default();
        for peer in peers {
            if let Some(offer) = offer(peer, true) {
                launches.note(peer, &offer_key(peer, &offer));
            }
        }
        launches
    }

    fn game(root: &str, executable: &str, config: &str, endpoint: &str) -> Peer {
        let mut ext = serde_json::Map::new();
        ext.insert(
            EDI_EXTENSION.into(),
            json!({"root": root, "executable": executable, "config": config}),
        );
        Peer {
            announcement: Announcement {
                id: "edi-1".into(),
                session: "abcdefgh".into(),
                name: "Game".into(),
                version: None,
                icon: None,
                services: vec![Service {
                    protocol: EDI_PROTOCOL.into(),
                    endpoint: endpoint.into(),
                    features: Vec::new(),
                }],
                ext,
            },
            seen: Instant::now(),
            address: None,
        }
    }

    #[test]
    fn game_offers_carry_their_port_and_stay_inside_the_game_folder() {
        let valid = game(
            "/games/Castle",
            "/games/Castle/Castle.exe",
            "/games/Castle/Edi/EdiConfig.json",
            "http://127.0.0.1:5001/",
        );
        assert_eq!(
            offer(&valid, true),
            Some(Offer::Edi {
                root: "/games/Castle".into(),
                executable: "/games/Castle/Castle.exe".into(),
                config: "/games/Castle/Edi/EdiConfig.json".into(),
                port: Some(5001),
            })
        );
        // The detector only echoes the app's own port, so it never changes it.
        let mut detected = valid.clone();
        detected.announcement.ext[EDI_EXTENSION]["detected"] = json!(true);
        assert!(matches!(
            offer(&detected, true),
            Some(Offer::Edi { port: None, .. })
        ));
        // Turning detection off hides game offers.
        assert_eq!(offer(&valid, false), None);
        // A gallery without an EDI configuration is offered by its folder.
        for config in [
            "/games/Castle/Edi/Gallery",
            "/games/Castle/edi",
            "/games/Castle/Gallery",
        ] {
            let peer = game(
                "/games/Castle",
                "/games/Castle/Castle.exe",
                config,
                "http://127.0.0.1:5000/",
            );
            assert!(offer(&peer, true).is_some(), "{config}");
        }
        for (executable, config) in [
            ("/usr/bin/evil", "/games/Castle/Edi/EdiConfig.json"),
            (
                "/games/Castle/../../usr/bin/evil",
                "/games/Castle/Edi/EdiConfig.json",
            ),
            ("/games/Castle/Castle.exe", "/games/Castle/Edi/other.json"),
            ("/games/Castle/Castle.exe", "/games/Castle/Data/Gallery"),
            (
                "/games/Castle/Castle.exe",
                "/games/Castle/Edi/Gallery/../..",
            ),
            ("/usr/bin/evil", "/games/Castle/Edi/Gallery"),
            ("Castle.exe", "/games/Castle/Edi/EdiConfig.json"),
        ] {
            let peer = game(
                "/games/Castle",
                executable,
                config,
                "http://127.0.0.1:5000/",
            );
            assert_eq!(offer(&peer, true), None, "{executable} {config}");
        }
    }

    #[test]
    fn peers_played_now_count_as_answered() {
        let castle = game(
            "/games/Castle",
            "/games/Castle/Castle.exe",
            "/games/Castle/Edi/EdiConfig.json",
            "http://127.0.0.1:5000/",
        );
        let mut other = castle.clone();
        other.announcement.id = "edi-2".into();
        other.announcement.ext[EDI_EXTENSION]["root"] = json!("/games/Other");
        other.announcement.ext[EDI_EXTENSION]["executable"] = json!("/games/Other/Other.exe");
        other.announcement.ext[EDI_EXTENSION]["config"] = json!("/games/Other/EdiConfig.json");
        let playing = |offer: &Offer| matches!(offer, Offer::Edi { root, .. } if root == std::path::Path::new("/games/Castle"));
        assert_eq!(
            connected_peers(
                &[castle.clone(), other],
                true,
                &Launches::default(),
                playing
            ),
            vec![(
                funlink::edi_game_id(std::path::Path::new("/games/Castle/Edi/EdiConfig.json")),
                "abcdefgh".to_owned()
            )]
        );
        assert!(connected_peers(&[castle], false, &Launches::default(), playing).is_empty());
    }

    #[test]
    fn the_detector_and_the_game_itself_share_one_answer_for_a_game() -> Result<(), &'static str> {
        let native = game(
            "/games/Castle",
            "/games/Castle/Castle.exe",
            "/games/Castle/Edi/EdiConfig.json",
            "http://127.0.0.1:5001/",
        );
        let mut detected = native.clone();
        detected.announcement.id =
            funlink::edi_game_id(std::path::Path::new("/games/Castle/Edi/EdiConfig.json"));
        detected.announcement.session = "detected1".into();
        detected.announcement.ext[EDI_EXTENSION]["detected"] = json!(true);
        let native_offer = offer(&native, true).ok_or("native offer")?;
        let detected_offer = offer(&detected, true).ok_or("detected offer")?;
        assert_eq!(
            offer_key(&native, &native_offer),
            offer_key(&detected, &detected_offer)
        );
        // The key is the detector's own ID, so never-ask entries stay valid.
        assert_eq!(
            offer_key(&detected, &detected_offer),
            detected.announcement.id
        );
        let connected = connected_peers(&[native, detected], true, &Launches::default(), |_| true);
        assert_eq!(connected.len(), 2);
        assert!(connected.iter().all(|(key, _)| key == &connected[0].0));
        Ok(())
    }

    #[test]
    fn a_late_announcement_of_a_dismissed_launch_stays_answered() {
        let detected = game(
            "/games/Castle",
            "/games/Castle/Castle.exe",
            "/games/Castle/Edi/EdiConfig.json",
            "http://127.0.0.1:5000/",
        );
        let key = funlink::edi_game_id(std::path::Path::new("/games/Castle/Edi/EdiConfig.json"));
        let dismissed = HashSet::from([(key.clone(), detected.announcement.session.clone())]);
        let mut own = detected.clone();
        own.announcement.id = "castle".into();
        own.announcement.session = "native1234".into();
        let native = (key.clone(), "native1234".to_owned());
        // While the detector's dismissed announcement lives, the game's own
        // first announcement belongs to the same launch.
        let played = HashSet::new();
        let launches = noted(&[detected.clone(), own]);
        assert!(answered(
            &dismissed,
            &played,
            &launches,
            &[detected],
            true,
            &native
        ));
        // After a relaunch only new sessions remain, and the game is offered.
        assert!(!answered(
            &dismissed,
            &played,
            &launches,
            &[],
            true,
            &native
        ));
    }

    #[test]
    fn a_dismissed_launch_stays_answered_until_an_announcer_restarts() {
        let detector = |session: &str| {
            let mut peer = game(
                "/games/Castle",
                "/games/Castle/Castle.exe",
                "/games/Castle/Edi/EdiConfig.json",
                "http://127.0.0.1:5000/",
            );
            peer.announcement.session = session.into();
            peer.announcement.ext[EDI_EXTENSION]["detected"] = json!(true);
            peer
        };
        let native = |session: &str| {
            let mut peer = detector(session);
            peer.announcement.id = "castle".into();
            peer.announcement.ext[EDI_EXTENSION]["detected"] = json!(false);
            peer
        };
        let key = game_key(std::path::Path::new("/games/Castle/Edi/EdiConfig.json"));
        let played = HashSet::new();
        let mut launches = Launches::default();
        let live = |launches: &mut Launches, peers: Vec<Peer>| {
            for peer in &peers {
                launches.note(peer, &key);
            }
            peers
        };
        let asks = |launches: &Launches, dismissed: &HashSet<_>, peers: &[Peer], session: &str| {
            !answered(
                dismissed,
                &played,
                launches,
                peers,
                true,
                &(key.clone(), session.to_owned()),
            )
        };
        let mut dismissed = HashSet::from([(key.clone(), "detector1".to_owned())]);
        let first = live(
            &mut launches,
            vec![detector("detector1"), native("native1")],
        );
        dismissed.extend(inherited_answers(&dismissed, &launches, &first, true));
        // The detector stops while the game keeps running.
        assert!(!asks(
            &launches,
            &dismissed,
            &[native("native1")],
            "native1"
        ));
        // The game is started again before the detector scans: its new
        // session replaced the old one, and the detector's is left over.
        let second = live(
            &mut launches,
            vec![detector("detector1"), native("native2")],
        );
        assert!(inherited_answers(&dismissed, &launches, &second, true).is_empty());
        assert!(asks(&launches, &dismissed, &second, "native2"));
        // The detector then sees the new launch too, and dismissing either
        // answers both.
        let second = live(
            &mut launches,
            vec![native("native2"), detector("detector2")],
        );
        assert!(asks(&launches, &dismissed, &second, "detector2"));
        dismissed.insert((key.clone(), "detector2".to_owned()));
        assert!(!asks(&launches, &dismissed, &second, "native2"));
        // Started again; this time the detector notices first. The game's
        // old announcement is left over, its new one belongs to the launch
        // the detector found.
        let third = live(
            &mut launches,
            vec![native("native2"), detector("detector3")],
        );
        assert!(asks(&launches, &dismissed, &third, "detector3"));
        dismissed.insert((key.clone(), "detector3".to_owned()));
        let third = live(
            &mut launches,
            vec![detector("detector3"), native("native3")],
        );
        assert!(!asks(&launches, &dismissed, &third, "native3"));
    }

    #[test]
    fn a_connection_found_by_hand_answers_only_its_own_announcement() {
        let detected = game(
            "/games/Castle",
            "/games/Castle/Castle.exe",
            "/games/Castle/Edi/EdiConfig.json",
            "http://127.0.0.1:5000/",
        );
        let key = game_key(std::path::Path::new("/games/Castle/Edi/EdiConfig.json"));
        let played = HashSet::from([(key.clone(), detected.announcement.session.clone())]);
        let native = (key, "native1234".to_owned());
        // EDI ran on a port the game did not ask for; its own announcement
        // stays offered for a retry.
        assert!(!answered(
            &HashSet::new(),
            &played,
            &Launches::default(),
            &[detected],
            true,
            &native
        ));
    }

    #[test]
    fn a_detector_offer_needs_the_port_its_game_asked_for() {
        let detected = |endpoint: &str| {
            let mut peer = game(
                "/games/Castle",
                "/games/Castle/Castle.exe",
                "/games/Castle/Edi/EdiConfig.json",
                endpoint,
            );
            peer.announcement.ext[EDI_EXTENSION]["detected"] = json!(true);
            peer
        };
        let mut native = detected("http://127.0.0.1:5001/");
        native.announcement.id = "castle".into();
        native.announcement.session = "native1234".into();
        native.announcement.ext[EDI_EXTENSION]["detected"] = json!(false);
        // EDI serves the game on port 5000.
        let serving = |offer: &Offer| matches!(offer, Offer::Edi { port, .. } if port.is_none_or(|port| port == 5000));
        let launches = noted(&[detected("http://127.0.0.1:5000/"), native.clone()]);
        assert_eq!(
            connected_peers(
                &[detected("http://127.0.0.1:5000/")],
                true,
                &launches,
                serving
            )
            .len(),
            1
        );
        assert!(
            connected_peers(
                &[detected("http://127.0.0.1:5000/"), native],
                true,
                &launches,
                serving
            )
            .is_empty()
        );
    }

    #[test]
    fn an_announcement_left_from_the_previous_launch_is_not_offered() {
        let detector = |session: &str| {
            let mut peer = game(
                "/games/Castle",
                "/games/Castle/Castle.exe",
                "/games/Castle/Edi/EdiConfig.json",
                "http://127.0.0.1:5000/",
            );
            peer.announcement.session = session.into();
            peer.announcement.ext[EDI_EXTENSION]["detected"] = json!(true);
            peer
        };
        let mut native = detector("native1234");
        native.announcement.id = "castle".into();
        native.announcement.services[0].endpoint = "http://127.0.0.1:5001/".into();
        native.announcement.ext[EDI_EXTENSION]["detected"] = json!(false);
        let key = game_key(std::path::Path::new("/games/Castle/Edi/EdiConfig.json"));
        let mut launches = noted(&[detector("detector1"), native.clone()]);
        // The game crashed and starts again on port 5000; the detector sees it
        // before the game's old announcement expires.
        let after = [native, detector("detector2")];
        for peer in &after {
            launches.note(peer, &key);
        }
        assert!(!launches.latest(&key, "native1234"));
        assert!(launches.latest(&key, "detector2"));
        assert!(!launches.same("native1234", "detector2"));
        // The old port no longer limits the new launch.
        let serving = |offer: &Offer| matches!(offer, Offer::Edi { port: None, .. });
        assert_eq!(
            connected_peers(&after, true, &launches, serving),
            vec![(key, "detector2".to_owned())]
        );
    }

    #[test]
    fn game_keys_resolve_links_to_one_folder() -> Result<(), Box<dyn std::error::Error>> {
        let folder = tempfile::tempdir()?;
        let real = folder.path().join("Castle");
        std::fs::create_dir_all(&real)?;
        std::os::unix::fs::symlink(&real, folder.path().join("Games"))?;
        assert_eq!(game_key(&real), game_key(&folder.path().join("Games")));
        Ok(())
    }

    #[test]
    fn library_entries_with_an_older_folder_still_match_by_configuration() {
        let saved = EdiGame {
            root: "/games".into(),
            gallery: "/games/A/EdiConfig.json".into(),
            ..EdiGame::default()
        };
        let config = std::path::Path::new("/games/A/EdiConfig.json");
        assert!(super::super::edi::same_game(
            &saved,
            std::path::Path::new("/games/A"),
            config
        ));
        assert!(!super::super::edi::same_game(
            &saved,
            std::path::Path::new("/games/B"),
            std::path::Path::new("/games/B/EdiConfig.json")
        ));
        // Two builds in one folder are two games.
        let build = EdiGame {
            root: "/games/Castle".into(),
            gallery: "/games/Castle/A/EdiConfig.json".into(),
            ..EdiGame::default()
        };
        assert!(!super::super::edi::same_game(
            &build,
            std::path::Path::new("/games/Castle"),
            std::path::Path::new("/games/Castle/B/EdiConfig.json")
        ));
    }

    #[test]
    fn a_gallery_folder_entry_matches_the_configuration_that_names_it()
    -> Result<(), Box<dyn std::error::Error>> {
        let folder = tempfile::tempdir()?;
        let root = folder.path().join("Castle");
        let config = root.join("Edi/EdiConfig.json");
        std::fs::create_dir_all(root.join("Edi/Gallery"))?;
        std::fs::create_dir_all(root.join("Edi/Gallery-old"))?;
        std::fs::create_dir_all(root.join("Gallery"))?;
        std::fs::write(&config, r#"{"Gallery": {"GalleryPath": ".\\Gallery"}}"#)?;
        let entry = |gallery: &str| EdiGame {
            root: root.clone(),
            gallery: root.join(gallery),
            ..EdiGame::default()
        };
        let same = |gallery: &str| super::super::edi::same_game(&entry(gallery), &root, &config);
        assert!(same("Edi/Gallery"));
        // An archived copy beside it, or another folder under the same root.
        assert!(!same("Edi/Gallery-old"));
        assert!(!same("Gallery"));
        Ok(())
    }

    #[test]
    fn service_sources_take_the_app_name_and_add_the_address_to_a_taken_one() {
        let endpoint = "ws://127.0.0.1:8091/ofs";
        assert_eq!(
            service_name("FapLand", endpoint, |_| false).as_deref(),
            Some("FapLand")
        );
        assert_eq!(
            service_name(" FapLand ", endpoint, |name| name == "FapLand").as_deref(),
            Some("FapLand (127.0.0.1:8091)")
        );
        assert_eq!(service_name("  ", endpoint, |_| false), None);
    }

    #[test]
    fn app_offers_use_the_normalized_ofs_endpoint() {
        let mut peer = game("/", "/a", "/EdiConfig.json", "http://127.0.0.1:5000/");
        // An announced URL without a path names the root.
        for (announced, used) in [
            ("ws://127.0.0.1:18080/ofs", "ws://127.0.0.1:18080/ofs"),
            ("ws://127.0.0.1:18080", "ws://127.0.0.1:18080/"),
            (
                "ws://127.0.0.1:18080?room=1",
                "ws://127.0.0.1:18080/?room=1",
            ),
            ("WS://127.0.0.1:18080/ofs", "ws://127.0.0.1:18080/ofs"),
        ] {
            peer.announcement.services = vec![Service {
                protocol: OFS_PROTOCOL.into(),
                endpoint: announced.into(),
                features: vec!["fapland-native".into()],
            }];
            assert_eq!(
                offer(&peer, false),
                Some(Offer::Ofs {
                    endpoint: used.into(),
                    kind: SourceKind::FapLand,
                })
            );
        }
    }

    fn announced(protocol: &str, endpoint: &str, features: &[&str]) -> Service {
        Service {
            protocol: protocol.into(),
            endpoint: endpoint.into(),
            features: features.iter().map(|&feature| feature.into()).collect(),
        }
    }

    /// FapLand plays in the FapLand source whether it announces the
    /// extension under its own name or, as older releases did, as a feature
    /// of `ofs-ws`; other apps with the extension and plain OFS servers play
    /// in the OFS source.
    #[test]
    fn extended_ofs_services_choose_the_source_by_their_fapland_marker() {
        let endpoint = "ws://127.0.0.1:8080/ofs";
        let mut peer = game("/", "/a", "/EdiConfig.json", "http://127.0.0.1:5000/");
        for (services, kind) in [
            (
                vec![
                    announced(OFS_FAPLAND_PROTOCOL, endpoint, &[]),
                    announced(OFS_PROTOCOL, endpoint, &[]),
                ],
                SourceKind::FapLand,
            ),
            (
                vec![announced(OFS_FAPLAND_PROTOCOL, endpoint, &[])],
                SourceKind::FapLand,
            ),
            (
                vec![announced(OFS_PROTOCOL, endpoint, &[FAPLAND_FEATURE])],
                SourceKind::FapLand,
            ),
            (
                vec![
                    announced(OFS_EXTENDED_PROTOCOL, endpoint, &[]),
                    announced(OFS_PROTOCOL, endpoint, &[FAPLAND_FEATURE]),
                ],
                SourceKind::FapLand,
            ),
            (
                vec![
                    announced(OFS_EXTENDED_PROTOCOL, endpoint, &[]),
                    announced(OFS_PROTOCOL, endpoint, &[]),
                ],
                SourceKind::Ofs,
            ),
            (
                vec![announced(OFS_EXTENDED_PROTOCOL, endpoint, &[])],
                SourceKind::Ofs,
            ),
            (
                vec![announced(OFS_PROTOCOL, endpoint, &[])],
                SourceKind::Ofs,
            ),
        ] {
            peer.announcement.services = services;
            assert_eq!(
                offer(&peer, false),
                Some(Offer::Ofs {
                    endpoint: endpoint.into(),
                    kind,
                }),
                "{:?}",
                peer.announcement.services
            );
        }
    }

    /// An app that announces its socket as `ofs-ws-extended` and as `ofs-ws`
    /// gets one card, for the extended service, under the same answer as
    /// when it announced only `ofs-ws`.
    #[test]
    fn an_extended_service_and_its_plain_twin_make_one_offer_under_one_answer() {
        let mut legacy = game("/", "/a", "/EdiConfig.json", "http://127.0.0.1:5000/");
        legacy.announcement.id = "fapland-1".into();
        legacy.announcement.services = vec![announced(
            OFS_PROTOCOL,
            "ws://127.0.0.1:8080/ofs",
            &[FAPLAND_FEATURE],
        )];
        let mut current = legacy.clone();
        current.announcement.session = "ijklmnop".into();
        // The plain service comes first, as the order is up to the app.
        current.announcement.services = vec![
            announced(OFS_PROTOCOL, "ws://127.0.0.1:8080/ofs", &[]),
            announced(OFS_FAPLAND_PROTOCOL, "ws://localhost:8080/ofs", &[]),
        ];
        let (Some(legacy_offer), Some(current_offer)) =
            (offer(&legacy, false), offer(&current, false))
        else {
            panic!("both announcements make an offer");
        };
        assert_eq!(
            current_offer,
            Offer::Ofs {
                endpoint: "ws://localhost:8080/ofs".into(),
                kind: SourceKind::FapLand,
            }
        );
        let (
            Offer::Ofs {
                endpoint: before, ..
            },
            Offer::Ofs {
                endpoint: after, ..
            },
        ) = (&legacy_offer, &current_offer)
        else {
            panic!("both are OFS offers");
        };
        assert!(funlink::same_endpoint(before, after));
        // An always-connect or never-ask answer given to the older
        // announcement keeps matching.
        assert_eq!(
            offer_key(&legacy, &legacy_offer),
            offer_key(&current, &current_offer)
        );
        // Both launches count as one app.
        let launches = noted(&[legacy.clone(), current.clone()]);
        let key = offer_key(&current, &current_offer);
        assert!(launches.latest(&key, &current.announcement.session));
        assert_eq!(
            connected_peers(&[current.clone()], false, &launches, |offer| offer
                == &current_offer)
            .len(),
            1
        );
    }

    /// The detector's IVE bridge is an OFS server, played by the IVE source.
    #[test]
    fn the_ive_bridge_is_offered_as_the_ive_source() {
        let mut peer = game("/", "/a", "/EdiConfig.json", "http://127.0.0.1:5000/");
        peer.announcement.name = "IVE".into();
        peer.announcement.services = vec![Service {
            protocol: OFS_PROTOCOL.into(),
            endpoint: "ws://127.0.0.1:47278/ofs".into(),
            features: vec!["ive-bridge".into()],
        }];
        assert_eq!(
            offer(&peer, false),
            Some(Offer::Ofs {
                endpoint: "ws://127.0.0.1:47278/ofs".into(),
                kind: SourceKind::Ive,
            })
        );
    }

    /// The detector's OpenFunscripter plays in the OFS source, and only
    /// while its detection is on.
    #[test]
    fn a_detected_openfunscripter_follows_its_setting() {
        let mut detected = game("/", "/a", "/EdiConfig.json", "http://127.0.0.1:5000/");
        detected.announcement.id = OFS_DETECTOR_ID.into();
        detected.announcement.name = "OpenFunscripter".into();
        detected.announcement.services = vec![Service {
            protocol: OFS_PROTOCOL.into(),
            endpoint: "ws://127.0.0.1:8080/ofs".into(),
            features: Vec::new(),
        }];
        assert_eq!(
            offer(&detected, false),
            Some(Offer::Ofs {
                endpoint: "ws://127.0.0.1:8080/ofs".into(),
                kind: SourceKind::Ofs,
            })
        );
        let other = game("/", "/a", "/EdiConfig.json", "http://127.0.0.1:5000/");
        let mut panel = FunlinkPanel::new(
            FunlinkSettings {
                detect_ofs: false,
                ..FunlinkSettings::default()
            },
            IveSettings::default(),
            None,
        );
        panel.hear(vec![detected.clone(), other.clone()]);
        assert_eq!(panel.peers, std::slice::from_ref(&other));
        panel.settings.detect_ofs = true;
        panel.hear(panel.heard.clone());
        assert_eq!(panel.peers, [detected, other]);
    }

    /// The detector's mpv plays in the mpv source and its USB device in a
    /// serial output, each only while its detection is on.
    #[test]
    fn detected_mpv_and_devices_follow_their_settings() {
        let detected = |protocol: &str, endpoint: &str, ext: serde_json::Value| {
            let mut peer = game("/", "/a", "/EdiConfig.json", "http://127.0.0.1:5000/");
            peer.announcement.id = format!("{protocol}-1");
            peer.announcement.services = vec![Service {
                protocol: protocol.into(),
                endpoint: endpoint.into(),
                features: Vec::new(),
            }];
            peer.announcement.ext = ext.as_object().cloned().unwrap_or_default();
            peer
        };
        let mpv = detected(
            MPV_PROTOCOL,
            "unix://127.0.0.1/run/user/1000/mpv%20socket",
            json!({}),
        );
        assert_eq!(
            offer(&mpv, false),
            Some(Offer::Mpv {
                socket: PathBuf::from("/run/user/1000/mpv socket")
            })
        );
        let device = detected(
            TCODE_SERIAL_PROTOCOL,
            "serial://127.0.0.1/dev/ttyUSB0",
            json!({SERIAL_EXTENSION: {"device_id": "USB 1a86:7523 / A1"}}),
        );
        assert_eq!(
            offer(&device, false),
            Some(Offer::Serial {
                device_id: "USB 1a86:7523 / A1".into()
            })
        );
        assert_eq!(
            offer(&device, false).map(|offer| offer.kind()),
            Some(OfferKind::Device)
        );
        // Without the extension the path names the device.
        let bare = detected(
            TCODE_SERIAL_PROTOCOL,
            "serial://127.0.0.1/dev/ttyACM0",
            json!({}),
        );
        assert_eq!(
            offer(&bare, false),
            Some(Offer::Serial {
                device_id: "/dev/ttyACM0".into()
            })
        );
        let mut panel = FunlinkPanel::new(
            FunlinkSettings {
                detect_mpv: false,
                detect_devices: false,
                ..FunlinkSettings::default()
            },
            IveSettings::default(),
            None,
        );
        panel.hear(vec![mpv.clone(), device.clone()]);
        assert!(panel.peers.is_empty());
        panel.settings.detect_devices = true;
        panel.hear(panel.heard.clone());
        assert_eq!(panel.peers, [device]);
    }

    /// The detector's VLC, MPC and Intiface Central offers reach their
    /// source or a Buttplug output, each only while its detection is on.
    #[test]
    fn detected_players_and_intiface_follow_their_settings() {
        let detected = |protocol: &str, endpoint: &str, ext: serde_json::Value| {
            let mut peer = game("/", "/a", "/EdiConfig.json", "http://127.0.0.1:5000/");
            peer.announcement.id = format!("{protocol}-1");
            peer.announcement.services = vec![Service {
                protocol: protocol.into(),
                endpoint: endpoint.into(),
                features: Vec::new(),
            }];
            peer.announcement.ext = ext.as_object().cloned().unwrap_or_default();
            peer
        };
        let vlc = detected(
            VLC_PROTOCOL,
            "http://127.0.0.1:8081/",
            json!({VLC_EXTENSION: {"pid": 401, "start": 4242}}),
        );
        assert_eq!(
            offer(&vlc, false),
            Some(Offer::Vlc {
                endpoint: "127.0.0.1:8081".into(),
                pid: 401,
                start: 4242,
            })
        );
        // Without the process there is no password to read.
        let bare = detected(VLC_PROTOCOL, "http://127.0.0.1:8081/", json!({}));
        assert_eq!(offer(&bare, false), None);
        let mpc = detected(MPC_PROTOCOL, "http://127.0.0.1:13579/", json!({}));
        assert_eq!(
            offer(&mpc, false),
            Some(Offer::Mpc {
                endpoint: "127.0.0.1:13579".into()
            })
        );
        let intiface = detected(BUTTPLUG_PROTOCOL, "ws://127.0.0.1:12345/", json!({}));
        let offered = offer(&intiface, false);
        assert_eq!(
            offered,
            Some(Offer::Intiface {
                endpoint: "ws://127.0.0.1:12345".into()
            })
        );
        // Intiface's devices play beside the source, as a device does.
        assert!(offered.is_some_and(|offer| offer.kind().plays_beside_source()));
        assert!(offer(&vlc, false).is_some_and(|offer| !offer.kind().plays_beside_source()));

        let mut panel = FunlinkPanel::new(
            FunlinkSettings {
                detect_players: false,
                detect_intiface: false,
                ..FunlinkSettings::default()
            },
            IveSettings::default(),
            None,
        );
        panel.hear(vec![vlc.clone(), mpc.clone(), intiface.clone()]);
        assert!(panel.peers.is_empty());
        panel.settings.detect_players = true;
        panel.hear(panel.heard.clone());
        assert_eq!(panel.peers, [vlc.clone(), mpc.clone()]);
        panel.settings.detect_players = false;
        panel.settings.detect_intiface = true;
        panel.hear(panel.heard.clone());
        assert_eq!(panel.peers, [intiface]);
    }

    #[test]
    fn never_ask_answers_survive_another_instance_saving_its_profile()
    -> Result<(), Box<dyn std::error::Error>> {
        let folder = tempfile::tempdir()?;
        let profile = folder.path().join("settings.json");
        let never = |id: &str| NeverAsk {
            id: id.into(),
            name: id.into(),
            address: None,
        };
        let settings = FunlinkSettings {
            never_ask: vec![never("nix")],
            ..FunlinkSettings::default()
        };
        let mut first = FunlinkPanel::new(settings.clone(), IveSettings::default(), Some(&profile));
        let second = FunlinkPanel::new(settings.clone(), IveSettings::default(), Some(&profile));
        first.settings.never_ask.push(never("fapland"));
        first.change_never_ask(|changes, supplied| changes.add(never("fapland"), supplied));
        // Both save their profile on exit; neither drops the answer.
        assert_eq!(first.saved_settings().never_ask, [never("nix")]);
        assert_eq!(second.saved_settings().never_ask, [never("nix")]);
        let restarted = FunlinkPanel::new(
            second.saved_settings(),
            IveSettings::default(),
            Some(&profile),
        );
        assert_eq!(
            restarted.settings.never_ask,
            [never("nix"), never("fapland")]
        );
        Ok(())
    }

    #[test]
    fn accepted_offers_are_remembered_unless_the_settings_ask_each_time()
    -> Result<(), serde_json::Error> {
        assert!(serde_json::from_str::<FunlinkSettings>("{}")?.remember);
        let asking: FunlinkSettings = serde_json::from_str(r#"{"remember":false}"#)?;
        assert!(!asking.remember && asking.enabled);
        Ok(())
    }

    #[test]
    fn always_connect_answers_are_kept_beside_the_profile() -> Result<(), Box<dyn std::error::Error>>
    {
        let folder = tempfile::tempdir()?;
        let profile = folder.path().join("settings.json");
        let app = |id: &str| NeverAsk {
            id: id.into(),
            name: id.into(),
            address: None,
        };
        let settings = FunlinkSettings {
            always_connect: vec![app("nix")],
            ..FunlinkSettings::default()
        };
        let mut first = FunlinkPanel::new(settings.clone(), IveSettings::default(), Some(&profile));
        first.settings.always_connect.push(app("ive-bridge"));
        first.change_always_connect(|changes, supplied| changes.add(app("ive-bridge"), supplied));
        assert!(first.always("ive-bridge") && first.always("nix"));
        // The never-ask list stays apart.
        assert!(!first.never("ive-bridge"));
        assert_eq!(first.saved_settings().always_connect, [app("nix")]);
        let restarted = FunlinkPanel::new(
            first.saved_settings(),
            IveSettings::default(),
            Some(&profile),
        );
        assert_eq!(
            restarted.settings.always_connect,
            [app("nix"), app("ive-bridge")]
        );
        Ok(())
    }

    #[test]
    fn a_launcher_handing_over_keeps_the_game_offered() -> Result<(), &'static str> {
        // The launcher beside the configuration runs first; the game the
        // launcher starts lies outside the Edi folder, which widens the root.
        let mut launcher = game(
            "/games/Castle/Edi",
            "/games/Castle/Edi/launcher",
            "/games/Castle/Edi/EdiConfig.json",
            "http://127.0.0.1:5000/",
        );
        launcher.announcement.ext[EDI_EXTENSION]["detected"] = json!(true);
        let mut handed = launcher.clone();
        handed.announcement.ext[EDI_EXTENSION]["root"] = json!("/games/Castle");
        handed.announcement.ext[EDI_EXTENSION]["executable"] = json!("/games/Castle/bin/game");
        let before = offer(&launcher, true).ok_or("launcher offer")?;
        let after = offer(&handed, true).ok_or("game offer")?;
        let key = offer_key(&launcher, &before);
        assert_eq!(key, offer_key(&handed, &after));
        // The session stays in the latest launch, so the card stays.
        let mut launches = noted(&[launcher]);
        launches.note(&handed, &key);
        assert!(launches.latest(&key, &handed.announcement.session));
        Ok(())
    }

    /// A peer with `services`, on the local network at `address` or, with
    /// none, on this machine.
    fn peer_with(services: Vec<Service>, address: Option<&str>) -> Peer {
        let mut peer = game("/", "/a", "/EdiConfig.json", "http://127.0.0.1:5000/");
        peer.announcement.id = "device".into();
        peer.announcement.services = services;
        peer.address = address.and_then(|address| address.parse().ok());
        peer
    }

    /// TCode services on the network add a network output of their
    /// transport, on this machine and on the local network alike, in the
    /// order the peer lists them.
    #[test]
    fn tcode_services_offer_a_network_output() {
        let cases = [
            (
                announced(TCODE_UDP_PROTOCOL, "udp://192.168.1.20:8000", &[]),
                Transport::Udp,
                NetworkAddress::Socket {
                    host: "192.168.1.20".into(),
                    port: 8000,
                },
            ),
            (
                announced(TCODE_TCP_PROTOCOL, "tcp://[fd00::5]:8001", &[]),
                Transport::Tcp,
                NetworkAddress::Socket {
                    host: "fd00::5".into(),
                    port: 8001,
                },
            ),
            (
                announced(TCODE_WS_PROTOCOL, "ws://192.168.1.20:81/tcode", &[]),
                Transport::WebSocket,
                NetworkAddress::WebSocket {
                    uri: "ws://192.168.1.20:81/tcode".into(),
                },
            ),
        ];
        for (service, transport, address) in cases {
            for from in [None, Some("192.168.1.20")] {
                let peer = peer_with(vec![service.clone()], from);
                let offered = offer(&peer, true);
                assert_eq!(
                    offered,
                    Some(Offer::Network {
                        transport,
                        address: address.clone(),
                    }),
                    "{service:?} from {from:?}"
                );
                assert_eq!(offered.map(|offer| offer.kind()), Some(OfferKind::Device));
            }
        }
        let local = peer_with(
            vec![
                announced(TCODE_TCP_PROTOCOL, "tcp://127.0.0.1:8001", &[]),
                announced(TCODE_UDP_PROTOCOL, "udp://127.0.0.1:8000", &[]),
            ],
            None,
        );
        assert!(matches!(
            offer(&local, false),
            Some(Offer::Network {
                transport: Transport::Tcp,
                ..
            })
        ));
        // A TCP endpoint without a port names no socket.
        let portless = peer_with(
            vec![announced(TCODE_TCP_PROTOCOL, "tcp://127.0.0.1", &[])],
            None,
        );
        assert_eq!(offer(&portless, false), None);
    }

    /// A peer on the local network describes another machine: only its OFS,
    /// Buttplug and TCode network services are offered, never what names a
    /// path, a process or a game there, and never the IVE bridge.
    #[test]
    fn peers_on_the_local_network_offer_only_network_services() {
        let lan = Some("192.168.1.20");
        let ofs = peer_with(
            vec![announced(
                OFS_PROTOCOL,
                "ws://192.168.1.20:8080/ofs",
                &[IVE_FEATURE],
            )],
            lan,
        );
        assert_eq!(
            offer(&ofs, true),
            Some(Offer::Ofs {
                endpoint: "ws://192.168.1.20:8080/ofs".into(),
                kind: SourceKind::Ofs,
            })
        );
        let fapland = peer_with(
            vec![announced(
                OFS_FAPLAND_PROTOCOL,
                "ws://192.168.1.20:8080/ofs",
                &[],
            )],
            lan,
        );
        assert!(matches!(
            offer(&fapland, true),
            Some(Offer::Ofs {
                kind: SourceKind::FapLand,
                ..
            })
        ));
        let intiface = peer_with(
            vec![announced(BUTTPLUG_PROTOCOL, "ws://192.168.1.20:12345", &[])],
            lan,
        );
        assert_eq!(
            offer(&intiface, true),
            Some(Offer::Intiface {
                endpoint: "ws://192.168.1.20:12345".into(),
            })
        );
        let mut vlc = peer_with(
            vec![announced(VLC_PROTOCOL, "http://192.168.1.20:8080/", &[])],
            lan,
        );
        vlc.announcement
            .ext
            .insert(VLC_EXTENSION.into(), json!({"pid": 1, "start": 2}));
        let mut game = game(
            "/games/Castle",
            "/games/Castle/game",
            "/games/Castle/EdiConfig.json",
            "http://192.168.1.20:5000/",
        );
        game.address = lan.and_then(|address| address.parse().ok());
        let mut serial = peer_with(
            vec![announced(
                TCODE_SERIAL_PROTOCOL,
                "serial://127.0.0.1/dev/ttyUSB0",
                &[],
            )],
            lan,
        );
        serial
            .announcement
            .ext
            .insert(SERIAL_EXTENSION.into(), json!({"device_id": "usb-1"}));
        let refused = [
            vlc,
            game,
            serial,
            peer_with(
                vec![announced(MPC_PROTOCOL, "http://192.168.1.20:13579/", &[])],
                lan,
            ),
            peer_with(
                vec![announced(
                    MPV_PROTOCOL,
                    "unix://127.0.0.1/run/mpv.sock",
                    &[],
                )],
                lan,
            ),
        ];
        for peer in refused {
            assert_eq!(offer(&peer, true), None, "{:?}", peer.announcement.services);
        }
        // The same peer on this machine is offered as before.
        let local = peer_with(
            vec![announced(
                OFS_PROTOCOL,
                "ws://127.0.0.1:8080/ofs",
                &[IVE_FEATURE],
            )],
            None,
        );
        assert!(matches!(
            offer(&local, true),
            Some(Offer::Ofs {
                kind: SourceKind::Ive,
                ..
            })
        ));
    }

    /// Answers about a peer on the local network are kept by its ID and
    /// address, so another machine announcing the same ID still asks, and
    /// the detection settings, which are about this machine, do not hide it.
    #[test]
    fn answers_about_the_local_network_are_kept_per_address() -> Result<(), &'static str> {
        let service = announced(TCODE_UDP_PROTOCOL, "udp://192.168.1.20:8000", &[]);
        let first = peer_with(vec![service.clone()], Some("192.168.1.20"));
        let mut second = peer_with(vec![service.clone()], Some("192.168.1.21"));
        second.announcement.session = "ijklmnop".into();
        let local = peer_with(
            vec![announced(TCODE_UDP_PROTOCOL, "udp://127.0.0.1:8000", &[])],
            None,
        );
        let key = |peer: &Peer| offer(peer, false).map(|offer| offer_key(peer, &offer));
        assert_eq!(key(&first).as_deref(), Some("device@192.168.1.20"));
        assert_eq!(key(&local).as_deref(), Some("device"));
        let offered = offer(&first, false).ok_or("no offer")?;
        let entry = answer_entry(&first, &offered);
        assert_eq!(entry.id, "device");
        assert_eq!(entry.address, first.address);
        let mut panel = FunlinkPanel::new(
            FunlinkSettings {
                never_ask: vec![entry],
                detect_devices: false,
                ..FunlinkSettings::default()
            },
            IveSettings::default(),
            None,
        );
        assert!(panel.never("device@192.168.1.20"));
        assert!(!panel.never("device@192.168.1.21"));
        assert!(!panel.never("device"));
        // Off, the local network is not offered; on, it is, whatever the
        // detection settings of this machine say.
        panel.hear(vec![first.clone(), second.clone()]);
        assert!(panel.peers.is_empty());
        panel.settings.lan = true;
        panel.hear(vec![first.clone(), second]);
        assert_eq!(panel.peers.len(), 2);
        Ok(())
    }

    /// "Always connect" for a device on the local network holds for its ID
    /// at that address only, and survives a restart of the app.
    #[test]
    fn always_connecting_a_funlink_peer_on_the_local_network_is_kept_per_address()
    -> Result<(), Box<dyn std::error::Error>> {
        let service = announced(TCODE_TCP_PROTOCOL, "tcp://192.168.1.20:8001", &[]);
        let first = peer_with(vec![service.clone()], Some("192.168.1.20"));
        let moved = peer_with(vec![service], Some("192.168.1.21"));
        let offered = offer(&first, false).ok_or("no offer")?;
        let entry = answer_entry(&first, &offered);
        let folder = tempfile::tempdir()?;
        let profile = folder.path().join("settings.json");
        let mut panel = FunlinkPanel::new(
            FunlinkSettings::default(),
            IveSettings::default(),
            Some(&profile),
        );
        panel.settings.always_connect.push(entry.clone());
        panel.change_always_connect(|changes, supplied| changes.add(entry.clone(), supplied));
        let key = |peer: &Peer| offer(peer, false).map(|offer| offer_key(peer, &offer));
        assert!(panel.always(&key(&first).ok_or("no key")?));
        assert!(!panel.always(&key(&moved).ok_or("no key")?));
        assert!(!panel.always("device"));
        assert!(!panel.never(&entry.key()));
        let restarted = FunlinkPanel::new(
            panel.saved_settings(),
            IveSettings::default(),
            Some(&profile),
        );
        assert_eq!(restarted.settings.always_connect, [entry]);
        assert!(restarted.always("device@192.168.1.20"));
        Ok(())
    }

    #[test]
    fn typed_addresses_are_split() {
        assert_eq!(
            parse_lan_hosts(" 192.168.2.40,10.0.0.7 ; fd00::1\n"),
            ["192.168.2.40", "10.0.0.7", "fd00::1"]
        );
    }
}
