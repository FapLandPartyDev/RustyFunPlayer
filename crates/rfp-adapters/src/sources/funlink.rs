//! Funlink: local applications announce themselves so a hub can offer a
//! one-click connection. See `docs/FUNLINK.md` for the protocol.
//!
//! Peers repeat a complete announcement every few seconds and the hub
//! forgets them when the announcements stop, so neither side keeps state
//! about the other beyond that window.

use std::{
    net::{IpAddr, Ipv4Addr},
    time::Duration,
};

use base64::Engine;
use http_body_util::Full;
use hyper::{Request, body::Bytes, header};
use hyper_util::client::legacy::connect::HttpConnector;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::http::{HttpClient, HttpError};

mod hub;
mod lan;
#[cfg(test)]
mod tests;

pub use hub::{Hub, HubInfo, Peer};
pub use lan::{LAN_PORT, LAN_PORT_VARIABLE, LanOptions, LanPorts, MDNS_PORT, lan_host};

/// An app or game the user answered for good, by its offer key: never to
/// offer it, or, for an app, always to connect it. An app on the local
/// network is answered per address, since anyone there can announce its ID.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NeverAsk {
    pub id: String,
    pub name: String,
    /// The address of an app on the local network; `None` for one on this
    /// machine.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub address: Option<IpAddr>,
}

impl NeverAsk {
    /// What the entry is matched by: see [`answer_key`].
    pub fn key(&self) -> String {
        answer_key(&self.id, self.address)
    }
}

/// The key an answer about `id` heard from `address` is matched by: the ID,
/// followed for an app on the local network by an `@` and its address. IDs
/// never contain an `@`.
pub fn answer_key(id: &str, address: Option<IpAddr>) -> String {
    match address {
        Some(address) => format!("{id}@{address}"),
        None => id.to_owned(),
    }
}

/// The never-ask answers given in the app while a managed profile supplies
/// the settings. The app does not write a managed profile, so these are kept
/// beside the profile it would write, and the app and the detector both apply
/// them over the managed list.
#[derive(Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NeverAskChanges {
    /// Entries added in the app.
    #[serde(default)]
    pub added: Vec<NeverAsk>,
    /// Managed entries removed in the app, by [`NeverAsk::key`].
    #[serde(default)]
    pub removed: Vec<String>,
}

impl NeverAskChanges {
    /// The file beside `settings`, the profile the app writes when unmanaged.
    pub fn path(settings: &std::path::Path) -> std::path::PathBuf {
        settings.with_file_name("never-ask.json")
    }

    /// The file beside `settings` that holds the apps to connect without
    /// asking, kept the same way as the never-ask answers.
    pub fn always_connect_path(settings: &std::path::Path) -> std::path::PathBuf {
        settings.with_file_name("always-connect.json")
    }

    /// The managed list with the app's answers applied.
    pub fn apply(&self, managed: &[NeverAsk]) -> Vec<NeverAsk> {
        let mut list: Vec<NeverAsk> = managed
            .iter()
            .filter(|never| !self.removed.contains(&never.key()))
            .cloned()
            .collect();
        for added in &self.added {
            if !list.iter().any(|never| never.key() == added.key()) {
                list.push(added.clone());
            }
        }
        list
    }

    /// The answers saved at `path`, or none.
    pub fn load(path: &std::path::Path) -> Self {
        crate::storage::SettingsFile::new(path.to_owned())
            .load()
            .ok()
            .flatten()
            .unwrap_or_default()
    }

    /// Applies `change` to the answers saved at `path` as they are now, so
    /// app instances sharing the profile keep each other's answers.
    pub fn update(path: &std::path::Path, change: impl FnOnce(&mut Self)) -> std::io::Result<Self> {
        let file = crate::storage::SettingsFile::new(path.to_owned());
        let _lock = file.exclusive_lock()?;
        let mut changes = Self::load(path);
        change(&mut changes);
        file.save(&changes)?;
        Ok(changes)
    }

    /// Never asks about `never` again; `managed` is the list the profile
    /// supplies.
    pub fn add(&mut self, never: NeverAsk, managed: &[NeverAsk]) {
        let key = never.key();
        self.removed.retain(|removed| *removed != key);
        let supplied = managed.iter().any(|entry| entry.key() == key);
        if !supplied && !self.added.iter().any(|added| added.key() == key) {
            self.added.push(never);
        }
    }

    /// Removing an entry the profile supplies keeps it removed; one added
    /// in the app is forgotten, so the profile may still supply it later.
    /// `key` is the entry's [`NeverAsk::key`].
    pub fn remove(&mut self, key: &str, managed: &[NeverAsk]) {
        self.added.retain(|never| never.key() != key);
        let supplied = managed.iter().any(|entry| entry.key() == key);
        if supplied && !self.removed.iter().any(|removed| removed == key) {
            self.removed.push(key.to_owned());
        }
    }
}

pub const FIRST_PORT: u16 = 37420;
pub const PORT_COUNT: u16 = 10;
/// Overrides the port range with one port, for tests and unusual setups.
pub const PORT_VARIABLE: &str = "FUNLINK_PORT";
/// Peers repeat their announcement at this interval.
pub const ANNOUNCE_INTERVAL: Duration = Duration::from_secs(5);
/// Hubs forget a peer this long after its last announcement.
pub const EXPIRY: Duration = Duration::from_secs(15);
/// The largest request body a hub reads.
pub const MAX_BODY: usize = 96 * 1024;
const MAX_ICON: usize = 64 * 1024;
const MAX_ICON_SIDE: u32 = 512;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(1);

/// The OFS WebSocket API. With the feature [`FAPLAND_FEATURE`] it is the
/// earlier name of [`OFS_FAPLAND_PROTOCOL`].
pub const OFS_PROTOCOL: &str = "ofs-ws";
/// The OFS WebSocket API with device state and range edits,
/// `ofs-ws-extended`. Announced beside an [`OFS_PROTOCOL`] service with the
/// same endpoint.
pub const OFS_EXTENDED_PROTOCOL: &str = "ofs-ws-extended";
/// The alias of [`OFS_EXTENDED_PROTOCOL`] that FapLand announces.
pub const OFS_FAPLAND_PROTOCOL: &str = "ofs-ws-fapland";
/// The [`OFS_PROTOCOL`] feature that FapLand announced before
/// [`OFS_FAPLAND_PROTOCOL`], and still announces for older hubs.
pub const FAPLAND_FEATURE: &str = "fapland-native";
/// A game that expects an EDI server at the endpoint.
pub const EDI_PROTOCOL: &str = "edi";
/// An mpv player's JSON IPC socket, named by the endpoint's path.
pub const MPV_PROTOCOL: &str = "mpv-ipc";
/// A TCode device on a serial port of this machine, named by the endpoint's
/// path.
pub const TCODE_SERIAL_PROTOCOL: &str = "tcode-serial";
/// A Buttplug server, such as Intiface Central.
pub const BUTTPLUG_PROTOCOL: &str = "buttplug-ws";
/// VLC's web interface.
pub const VLC_PROTOCOL: &str = "vlc-http";
/// MPC-HC's or MPC-BE's web interface.
pub const MPC_PROTOCOL: &str = "mpc-http";
/// A TCode device over UDP.
pub const TCODE_UDP_PROTOCOL: &str = "tcode-udp";
/// A TCode device over TCP.
pub const TCODE_TCP_PROTOCOL: &str = "tcode-tcp";
/// A TCode device over WebSocket.
pub const TCODE_WS_PROTOCOL: &str = "tcode-ws";

/// The ports a hub may listen on, or only the override when it is valid.
pub fn ports() -> Vec<u16> {
    ports_from(std::env::var(PORT_VARIABLE).ok().as_deref())
}

fn ports_from(variable: Option<&str>) -> Vec<u16> {
    match variable.and_then(|port| port.trim().parse::<u16>().ok()) {
        Some(port) if port != 0 => vec![port],
        _ => (FIRST_PORT..FIRST_PORT + PORT_COUNT).collect(),
    }
}

/// One complete announcement.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Announcement {
    pub id: String,
    pub session: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    pub services: Vec<Service>,
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub ext: Map<String, Value>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Service {
    pub protocol: String,
    pub endpoint: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub features: Vec<String>,
}

impl Announcement {
    /// Checks every rule of the record, naming the first field that breaks one.
    pub fn validate(&self) -> Result<(), String> {
        self.validate_hosts(true)
    }

    /// Checks the record like [`Self::validate`]; with `loopback` off, any
    /// endpoint host passes, as for a local network record whose hosts the
    /// hub replaced.
    pub(crate) fn validate_hosts(&self, loopback: bool) -> Result<(), String> {
        let identifier =
            |byte: u8| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-');
        if !(1..=64).contains(&self.id.len()) || !self.id.bytes().all(identifier) {
            return Err("id must be 1 to 64 characters from A-Z a-z 0-9 . _ -".into());
        }
        if !(8..=32).contains(&self.session.len())
            || !self
                .session
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric())
        {
            return Err("session must be 8 to 32 characters from A-Z a-z 0-9".into());
        }
        text("name", &self.name, 1, 64)?;
        if let Some(version) = &self.version {
            text("version", version, 0, 32)?;
        }
        if let Some(icon) = &self.icon {
            let data = icon
                .strip_prefix("data:image/png;base64,")
                .ok_or("icon must be a data:image/png;base64 URI")?;
            if icon.len() > MAX_ICON {
                return Err("icon must be at most 64 KiB".into());
            }
            let png = base64::engine::general_purpose::STANDARD
                .decode(data)
                .map_err(|_| "icon is not valid base64")?;
            // The header gives the size before any pixel is decoded.
            let (width, height) = png_size(&png).ok_or("icon is not a PNG image")?;
            if !(1..=MAX_ICON_SIDE).contains(&width) || !(1..=MAX_ICON_SIDE).contains(&height) {
                return Err(format!(
                    "icon must be at most {MAX_ICON_SIDE} pixels wide and high"
                ));
            }
        }
        if !(1..=8).contains(&self.services.len()) {
            return Err("services must list 1 to 8 services".into());
        }
        for (index, service) in self.services.iter().enumerate() {
            service
                .validate(loopback)
                .map_err(|error| format!("services[{index}].{error}"))?;
        }
        Ok(())
    }

    /// The decoded PNG of a valid icon.
    pub fn icon_png(&self) -> Option<Vec<u8>> {
        let data = self.icon.as_ref()?.strip_prefix("data:image/png;base64,")?;
        base64::engine::general_purpose::STANDARD.decode(data).ok()
    }

    /// The first service with `protocol`.
    pub fn service(&self, protocol: &str) -> Option<&Service> {
        self.services
            .iter()
            .find(|service| service.protocol == protocol)
    }
}

impl Service {
    /// The endpoint's port, or its scheme's default.
    pub fn port(&self) -> Option<u16> {
        url::Url::parse(&self.endpoint)
            .ok()?
            .port_or_known_default()
    }

    fn validate(&self, loopback_only: bool) -> Result<(), String> {
        if !(1..=64).contains(&self.protocol.len())
            || !self
                .protocol
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
        {
            return Err("protocol must be 1 to 64 characters from a-z 0-9 -".into());
        }
        let endpoint =
            url::Url::parse(&self.endpoint).map_err(|_| "endpoint must be an absolute URL")?;
        if let Some(schemes) = schemes(&self.protocol)
            && !schemes.contains(&endpoint.scheme())
        {
            return Err(format!(
                "endpoint must use {} for {}",
                schemes.join(" or "),
                self.protocol
            ));
        }
        // Schemes the URL standard does not know, such as tcp, keep IP hosts
        // as text.
        let loopback = match endpoint.host() {
            Some(url::Host::Ipv4(address)) => address.is_loopback(),
            Some(url::Host::Ipv6(address)) => address.is_loopback(),
            Some(url::Host::Domain(name)) => name
                .trim_start_matches('[')
                .trim_end_matches(']')
                .parse::<IpAddr>()
                .is_ok_and(|address| address.is_loopback()),
            None => false,
        };
        if loopback_only && !loopback {
            return Err("endpoint must use a loopback host such as 127.0.0.1".into());
        }
        if self.features.len() > 16 {
            return Err("features must list at most 16 features".into());
        }
        for feature in &self.features {
            text("features", feature, 1, 64)?;
        }
        Ok(())
    }
}

/// The width and height in a PNG's header.
fn png_size(png: &[u8]) -> Option<(u32, u32)> {
    if !png.starts_with(b"\x89PNG\r\n\x1a\n") || png.get(12..16) != Some(b"IHDR") {
        return None;
    }
    let number = |at: usize| Some(u32::from_be_bytes(png.get(at..at + 4)?.try_into().ok()?));
    Some((number(16)?, number(20)?))
}

/// The endpoint schemes of registered protocols; others are not checked.
fn schemes(protocol: &str) -> Option<&'static [&'static str]> {
    Some(match protocol {
        OFS_PROTOCOL
        | OFS_EXTENDED_PROTOCOL
        | OFS_FAPLAND_PROTOCOL
        | BUTTPLUG_PROTOCOL
        | TCODE_WS_PROTOCOL => &["ws", "wss"],
        EDI_PROTOCOL | VLC_PROTOCOL | MPC_PROTOCOL => &["http"],
        "whirligig-tcp" | TCODE_TCP_PROTOCOL => &["tcp"],
        TCODE_UDP_PROTOCOL => &["udp"],
        MPV_PROTOCOL => &["unix"],
        TCODE_SERIAL_PROTOCOL => &["serial"],
        _ => return None,
    })
}

fn text(field: &str, value: &str, minimum: usize, maximum: usize) -> Result<(), String> {
    let length = value.chars().count();
    if length < minimum || length > maximum || value.chars().any(char::is_control) {
        return Err(format!(
            "{field} must be {minimum} to {maximum} characters without control characters"
        ));
    }
    if minimum > 0 && value.trim().is_empty() {
        return Err(format!("{field} must not be blank"));
    }
    Ok(())
}

/// What a hub reports about a peer.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PeerState {
    #[default]
    Available,
    Connected,
    Dismissed,
    Unsupported,
    /// A state from a newer hub; peers ignore it.
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HubReply {
    pub hub: HubInfo,
    #[serde(default)]
    pub supported: Vec<String>,
    #[serde(default)]
    pub state: PeerState,
}

#[derive(Debug, Serialize)]
struct Bye<'a> {
    id: &'a str,
    session: &'a str,
}

/// Sends announcements as a peer. Errors are expected: most ports have no hub.
#[derive(Clone, Debug)]
pub struct Announcer {
    client: HttpClient<Full<Bytes>, HttpConnector>,
}

impl Default for Announcer {
    fn default() -> Self {
        Self {
            client: HttpClient::http(),
        }
    }
}

impl Announcer {
    /// Announces to one port; `None` when no hub answered there.
    pub async fn announce(&self, port: u16, announcement: &Announcement) -> Option<HubReply> {
        let body = serde_json::to_vec(announcement).ok()?;
        let reply = self.post(port, "announce", body).await.ok()?;
        serde_json::from_slice(&reply).ok()
    }

    pub async fn bye(&self, port: u16, announcement: &Announcement) {
        let bye = Bye {
            id: &announcement.id,
            session: &announcement.session,
        };
        if let Ok(body) = serde_json::to_vec(&bye) {
            let _ = self.post(port, "bye", body).await;
        }
    }

    async fn post(&self, port: u16, path: &str, body: Vec<u8>) -> Result<Bytes, HttpError> {
        let address = IpAddr::V4(Ipv4Addr::LOCALHOST);
        let request = Request::post(format!("http://{address}:{port}/funlink/v1/{path}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Full::new(Bytes::from(body)))
            .map_err(|_| HttpError::Status(hyper::StatusCode::BAD_REQUEST))?;
        self.client.send(request, MAX_BODY, REQUEST_TIMEOUT).await
    }
}

/// The ID of the EDI game at `root`, given its `EdiConfig.json`: the same
/// for every peer that announces it, through whichever links, and stable
/// without revealing the path. The configuration stays put while the folder
/// around it may be worked out anew, as when a launcher hands over.
pub fn edi_game_id(root: &std::path::Path) -> String {
    let resolved = std::fs::canonicalize(root);
    let hash = resolved
        .as_deref()
        .unwrap_or(root)
        .as_os_str()
        .as_encoded_bytes()
        .iter()
        .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
        });
    format!("edi-{hash:016x}")
}

/// Whether two endpoints reach the same service. `localhost` names the
/// standard loopback addresses, so it matches `127.0.0.1` and `[::1]`; any two
/// addresses can be separate listeners.
pub fn same_endpoint(first: &str, second: &str) -> bool {
    let (Ok(first), Ok(second)) = (url::Url::parse(first), url::Url::parse(second)) else {
        return false;
    };
    let named = |url: &url::Url| matches!(url.host(), Some(url::Host::Domain(name)) if name.eq_ignore_ascii_case("localhost"));
    let local = |url: &url::Url| match url.host() {
        Some(url::Host::Domain(name)) => name.eq_ignore_ascii_case("localhost"),
        Some(url::Host::Ipv4(address)) => address == std::net::Ipv4Addr::LOCALHOST,
        Some(url::Host::Ipv6(address)) => address == std::net::Ipv6Addr::LOCALHOST,
        None => false,
    };
    first.scheme() == second.scheme()
        && first.port_or_known_default() == second.port_or_known_default()
        && first.path() == second.path()
        && first.query() == second.query()
        && (first.host() == second.host()
            || (local(&first) && local(&second) && (named(&first) || named(&second))))
}

/// The host, without brackets, and the port of an endpoint that names a
/// network socket, such as `udp://192.168.1.20:8000`.
pub fn endpoint_socket(endpoint: &str) -> Option<(String, u16)> {
    let url = url::Url::parse(endpoint).ok()?;
    let host = match url.host()? {
        url::Host::Ipv4(address) => address.to_string(),
        url::Host::Ipv6(address) => address.to_string(),
        url::Host::Domain(name) => name
            .trim_start_matches('[')
            .trim_end_matches(']')
            .to_owned(),
    };
    Some((host, url.port_or_known_default()?)).filter(|(host, _)| !host.is_empty())
}

/// An endpoint of `scheme` that names a file of this machine, such as a
/// socket or a device: the path on the loopback host. `None` for a path
/// that is not absolute UTF-8.
pub fn path_endpoint(scheme: &str, path: &std::path::Path) -> Option<String> {
    let path = path.to_str().filter(|_| path.is_absolute())?;
    let mut url = url::Url::parse(&format!("{scheme}://127.0.0.1/")).ok()?;
    url.set_path(path);
    Some(url.into())
}

/// The path an endpoint made by [`path_endpoint`] names.
pub fn endpoint_path(endpoint: &str) -> Option<std::path::PathBuf> {
    let url = url::Url::parse(endpoint).ok()?;
    let path = percent_encoding::percent_decode_str(url.path())
        .decode_utf8()
        .ok()?;
    let path = std::path::PathBuf::from(path.as_ref());
    let plain = path.is_absolute()
        && path
            .components()
            .all(|part| !matches!(part, std::path::Component::ParentDir));
    plain.then_some(path)
}

/// A stable ID for `prefix` and the text `key`, which it does not reveal.
pub fn hashed_id(prefix: &str, key: &[u8]) -> String {
    let hash = key.iter().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
    });
    format!("{prefix}-{hash:016x}")
}

/// A random session for one launch of a peer.
pub fn new_session() -> String {
    let mut bytes = [0_u8; 8];
    let _ = getrandom::fill(&mut bytes);
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}
