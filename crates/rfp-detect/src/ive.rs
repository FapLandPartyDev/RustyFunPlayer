//! Runs the IVE bridge while IVE is installed and the settings leave it on,
//! and announces it over Funlink while IVE's extension is connected through
//! it. It moves the IVE Companion off the extension's port, restarting a
//! Companion that still holds it, and moves it back when the bridge is
//! turned off.

use std::{
    collections::HashMap,
    sync::Arc,
    time::{Duration, Instant},
};

use rfp_adapters::{
    inputs::web_pages::PageGate,
    sources::{
        funlink::{self, ANNOUNCE_INTERVAL, Announcement, Announcer, OFS_PROTOCOL, Service},
        ive::{Bridge, BridgeSettings, companion::Handoff},
    },
};
use serde_json::Value;

use crate::{
    companion::{self, Running},
    pages::PageNotices,
};

/// The Funlink ID of the bridge.
pub const ID: &str = "iveplay-bridge";
/// Tells RustyFunPlayer that the OFS service relays IVE.
pub const FEATURE: &str = "ive-bridge";
/// How often a bridge that could not take its ports tries again.
const RETRY: Duration = Duration::from_secs(5);
/// How long a Companion may start before it must listen on its port.
const STARTING: Duration = Duration::from_secs(10);
/// The least time between two restarts of the Companion.
const RESTART_EVERY: Duration = Duration::from_secs(60);

/// The bridge the settings ask for, if any. It is on unless turned off.
pub fn from_settings(settings: &Value) -> Option<BridgeSettings> {
    (settings["ive"]["enabled"].as_bool() != Some(false)).then(|| ports(settings))
}

/// The bridge's ports, whether or not it is on.
pub fn ports(settings: &Value) -> BridgeSettings {
    let ive = &settings["ive"];
    let defaults = BridgeSettings::default();
    let port = |key: &str, default: u16| {
        ive[key]
            .as_u64()
            .and_then(|port| u16::try_from(port).ok())
            .filter(|port| *port != 0)
            .unwrap_or(default)
    };
    BridgeSettings {
        extension_port: port("extension_port", defaults.extension_port),
        companion_port: port("companion_port", defaults.companion_port),
        feed_port: port("feed_port", defaults.feed_port),
    }
}

/// Command line choices that replace the profile's.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Overrides {
    pub enabled: Option<bool>,
    pub extension_port: Option<u16>,
    pub companion_port: Option<u16>,
    pub feed_port: Option<u16>,
}

impl Overrides {
    pub fn apply(&self, profile: Option<BridgeSettings>) -> Option<BridgeSettings> {
        let enabled = self.enabled.unwrap_or(profile.is_some());
        if !enabled {
            return None;
        }
        let settings = profile.unwrap_or_default();
        Some(BridgeSettings {
            extension_port: self.extension_port.unwrap_or(settings.extension_port),
            companion_port: self.companion_port.unwrap_or(settings.companion_port),
            feed_port: self.feed_port.unwrap_or(settings.feed_port),
        })
    }
}

#[derive(Debug)]
pub struct Ive {
    running: Option<(BridgeSettings, Bridge)>,
    /// The settings that could not start, and when they last tried.
    failed: Option<(BridgeSettings, Instant)>,
    /// When each running Companion was first seen.
    companions: HashMap<u32, Instant>,
    restarted: Option<Instant>,
    session: String,
    /// The announcement while the extension is connected.
    announced: Option<(Announcement, Option<Instant>)>,
    pub rounds: u32,
    pub hub_seen: bool,
    pub notified: bool,
    /// Asks about web pages that connect to the bridge.
    pages: Arc<dyn PageGate>,
}

impl Default for Ive {
    fn default() -> Self {
        Self {
            running: None,
            failed: None,
            companions: HashMap::new(),
            restarted: None,
            session: funlink::new_session(),
            announced: None,
            rounds: 0,
            hub_seen: false,
            notified: false,
            pages: Arc::new(PageNotices::user()),
        }
    }
}

impl Ive {
    /// Starts, restarts or stops the bridge to match `wanted`, and points
    /// the Companion at the bridge or back at the extension.
    pub async fn update(
        &mut self,
        wanted: Option<BridgeSettings>,
        handoff: &Handoff,
        announcer: &Announcer,
    ) {
        if self.running.as_ref().map(|(settings, _)| *settings) != wanted
            && let Some((_, bridge)) = self.running.take()
        {
            self.withdraw(announcer).await;
            bridge.shutdown().await;
            eprintln!("stopped the IVE bridge");
        }
        let Some(wanted) = wanted else {
            self.failed = None;
            if let Some(port) = handoff.release() {
                eprintln!("moved the IVE Companion back from port {port}");
                // A Companion still on the bridge's port reads the old one again.
                if companion::listening(port) {
                    let companions = companion::running();
                    self.stop_companions(&companions).await;
                    launch(&companions);
                }
            }
            return;
        };
        if handoff.adopt(wanted.extension_port, wanted.companion_port) {
            eprintln!("moved the IVE Companion to port {}", wanted.companion_port);
        }
        if self.running.is_some() {
            self.repair(wanted).await;
            return;
        }
        if self
            .failed
            .is_some_and(|(failed, at)| failed == wanted && at.elapsed() < RETRY)
        {
            return;
        }
        let mut started = Bridge::start(wanted, self.pages.clone()).await;
        // A Companion started before the move holds the extension's port.
        if started
            .as_ref()
            .is_err_and(|error| error.kind() == std::io::ErrorKind::AddrInUse)
            && !companion::listening(wanted.companion_port)
            && self.may_restart()
        {
            let companions = companion::running();
            if !companions.is_empty() {
                eprintln!(
                    "restarting the IVE Companion, so it moves to port {}",
                    wanted.companion_port
                );
                self.stop_companions(&companions).await;
                started = Bridge::start(wanted, self.pages.clone()).await;
                launch(&companions);
            }
        }
        match started {
            Ok(bridge) => {
                eprintln!(
                    "relaying IVE from port {} to the Companion on port {}",
                    wanted.extension_port, wanted.companion_port
                );
                self.failed = None;
                self.running = Some((wanted, bridge));
            }
            Err(error) => {
                // Reported once per setting, such as while another program
                // holds the extension's port.
                if self.failed.is_none_or(|(failed, _)| failed != wanted) {
                    eprintln!(
                        "cannot start the IVE bridge on ports {} and {}: {error}",
                        wanted.extension_port, wanted.feed_port
                    );
                }
                self.failed = Some((wanted, Instant::now()));
            }
        }
    }

    /// Restarts a Companion that started while the bridge held its port and
    /// so does not listen at all.
    async fn repair(&mut self, wanted: BridgeSettings) {
        if companion::listening(wanted.companion_port) {
            self.companions.clear();
            return;
        }
        let companions = companion::running();
        self.companions
            .retain(|pid, _| companions.iter().any(|running| running.pid == *pid));
        for running in &companions {
            self.companions
                .entry(running.pid)
                .or_insert_with(Instant::now);
        }
        let stuck = self
            .companions
            .values()
            .any(|seen| seen.elapsed() >= STARTING);
        if stuck && self.may_restart() {
            eprintln!(
                "restarting the IVE Companion, which does not listen on port {}",
                wanted.companion_port
            );
            self.stop_companions(&companions).await;
            launch(&companions);
        }
    }

    fn may_restart(&self) -> bool {
        self.restarted
            .is_none_or(|at| at.elapsed() >= RESTART_EVERY)
    }

    async fn stop_companions(&mut self, companions: &[Running]) {
        self.restarted = Some(Instant::now());
        self.companions.clear();
        for running in companions {
            running.stop().await;
        }
    }

    /// Announces the bridge while the extension is connected through it.
    /// When it announced, tells whether a hub answered.
    pub async fn announce(&mut self, announcer: &Announcer) -> Option<bool> {
        let status = self
            .running
            .as_ref()
            .map(|(_, bridge)| bridge.status().borrow().clone())
            .filter(|status| status.extensions > 0);
        let Some(status) = status else {
            self.withdraw(announcer).await;
            return None;
        };
        let (_, bridge) = self.running.as_ref()?;
        let announcement = announcement(&self.session, bridge, status.companion.as_deref());
        let due = match &self.announced {
            Some((known, Some(at))) => *known != announcement || at.elapsed() >= ANNOUNCE_INTERVAL,
            _ => true,
        };
        if !due {
            return None;
        }
        let mut answered = false;
        for port in funlink::ports() {
            answered |= announcer.announce(port, &announcement).await.is_some();
        }
        self.announced = Some((announcement, Some(Instant::now())));
        self.rounds += 1;
        self.hub_seen |= answered;
        Some(answered)
    }

    async fn withdraw(&mut self, announcer: &Announcer) {
        if let Some((announcement, _)) = self.announced.take() {
            for port in funlink::ports() {
                announcer.bye(port, &announcement).await;
            }
            // The next connection of the extension is a new offer.
            self.session = funlink::new_session();
        }
    }

    /// Stops the bridge and leaves the Companion where it is, for the next
    /// detector to relay.
    pub async fn stop(&mut self, announcer: &Announcer) {
        if let Some((_, bridge)) = self.running.take() {
            self.withdraw(announcer).await;
            bridge.shutdown().await;
        }
    }
}

fn launch(companions: &[Running]) {
    for running in companions {
        running.launch();
    }
}

fn announcement(session: &str, bridge: &Bridge, version: Option<&str>) -> Announcement {
    Announcement {
        id: ID.into(),
        session: session.into(),
        name: "IVE".into(),
        version: version.map(|version| {
            version
                .chars()
                .filter(|c| !c.is_control())
                .take(32)
                .collect()
        }),
        icon: None,
        services: vec![Service {
            protocol: OFS_PROTOCOL.into(),
            endpoint: bridge.feed_endpoint(),
            features: vec![FEATURE.into()],
        }],
        ext: serde_json::Map::new(),
    }
}

#[cfg(test)]
mod tests {
    use rfp_adapters::inputs::web_pages::RefusePages;
    use serde_json::json;

    use super::*;

    #[test]
    fn the_profile_enables_the_bridge_and_names_its_ports() {
        assert_eq!(from_settings(&Value::Null), Some(BridgeSettings::default()));
        assert_eq!(from_settings(&json!({"ive": {"enabled": false}})), None);
        assert_eq!(
            from_settings(&json!({"ive": {"enabled": true}})),
            Some(BridgeSettings::default())
        );
        let chosen = json!({"ive": {"enabled": true, "companion_port": 48000, "feed_port": 0, "extension_port": 70000}});
        assert_eq!(
            from_settings(&chosen),
            Some(BridgeSettings {
                companion_port: 48000,
                ..BridgeSettings::default()
            })
        );
        let off = Overrides {
            enabled: Some(false),
            ..Overrides::default()
        };
        assert_eq!(off.apply(Some(BridgeSettings::default())), None);
        let on = Overrides {
            enabled: Some(true),
            feed_port: Some(47300),
            ..Overrides::default()
        };
        assert_eq!(
            on.apply(None),
            Some(BridgeSettings {
                feed_port: 47300,
                ..BridgeSettings::default()
            })
        );
        assert_eq!(Overrides::default().apply(None), None);
    }

    #[tokio::test]
    async fn the_announcement_offers_the_feed_as_ofs() -> std::io::Result<()> {
        let bridge = Bridge::start(
            BridgeSettings {
                extension_port: 0,
                companion_port: 1,
                feed_port: 0,
            },
            Arc::new(RefusePages),
        )
        .await?;
        let announcement = announcement("abcdefgh12", &bridge, Some("2.7.3"));
        assert_eq!(announcement.validate(), Ok(()));
        assert_eq!(announcement.services[0].features, [FEATURE]);
        assert!(announcement.services[0].endpoint.ends_with("/ofs"));
        bridge.shutdown().await;
        Ok(())
    }
}
