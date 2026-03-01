//! What the desktop lets RustyFunPlayer do, and how to allow what it blocks.
//! The checks only read the system; only the actions they offer change it.

use std::path::PathBuf;

use crate::i18n::tr;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub(in crate::app) use linux::add_menu_entry;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::app) enum State {
    Ready,
    /// Works, with restrictions the desktop sets.
    Limited,
    /// Does not work until the user changes a permission.
    Blocked,
    /// Nothing to check yet, such as no device being connected.
    Idle,
}

/// One instruction of a check's guidance.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(in crate::app) enum Step {
    Text(String),
    /// A command or configuration line the user copies.
    Command(String),
}

#[derive(Clone, Debug, Eq, PartialEq)]
#[cfg_attr(
    not(target_os = "linux"),
    allow(dead_code, reason = "polkit and AppImage menu entries are Linux-only")
)]
pub(in crate::app) enum Action {
    /// Ask polkit for access to this serial port until it is unplugged.
    GrantSerial(PathBuf),
    /// Add a menu entry that starts this AppImage.
    AddMenuEntry(PathBuf),
}

#[derive(Clone, Debug)]
pub(in crate::app) struct Check {
    pub title: String,
    pub detail: String,
    pub state: State,
    pub status: String,
    /// What does not work while the check is not ready.
    pub impact: Option<String>,
    pub steps: Vec<Step>,
    pub action: Option<Action>,
}

impl Check {
    pub(in crate::app) fn new(
        title: impl Into<String>,
        detail: impl Into<String>,
        state: State,
    ) -> Self {
        let tr = tr();
        Self {
            title: title.into(),
            detail: detail.into(),
            state,
            status: match state {
                State::Ready => tr.msg_compat_state_ready(),
                State::Limited => tr.msg_compat_state_limited(),
                State::Blocked => tr.msg_compat_state_blocked(),
                State::Idle => tr.msg_compat_state_idle(),
            },
            impact: None,
            steps: Vec::new(),
            action: None,
        }
    }

    fn status(mut self, status: impl Into<String>) -> Self {
        self.status = status.into();
        self
    }

    fn impact(mut self, impact: impl Into<String>) -> Self {
        self.impact = Some(impact.into());
        self
    }

    pub(in crate::app) fn steps(mut self, steps: impl IntoIterator<Item = Step>) -> Self {
        self.steps.extend(steps);
        self
    }
}

/// What the checks cannot find out from the system itself.
#[derive(Clone, Debug, Default)]
#[cfg_attr(
    not(target_os = "linux"),
    allow(dead_code, reason = "the Linux checks read the whole session")
)]
pub(in crate::app) struct Session {
    pub wayland: bool,
    /// The settings file the app writes.
    pub profile: Option<PathBuf>,
    /// Settings come from the Nix configuration.
    pub managed: bool,
    /// The Funlink hub's port: `None` while Funlink is off, `Some(None)` when
    /// it does not listen.
    pub funlink: Option<Option<u16>>,
    /// Funlink on the local network: `None` while it is off.
    pub funlink_lan: Option<Lan>,
    pub detect_games: bool,
    /// The detector looks for OpenFunscripter, mpv or USB devices.
    pub detect_apps: bool,
    /// The game detector RustyFunPlayer started still runs.
    pub detector_child: bool,
    pub edi_port: u16,
    /// RustyFunPlayer's EDI server listens on `edi_port`.
    pub edi_listening: bool,
    /// The tray icon is turned on.
    pub tray: bool,
    pub runtime_checks: Vec<Check>,
}

/// How Funlink listens on the local network.
#[derive(Clone, Debug)]
#[cfg_attr(
    not(target_os = "linux"),
    allow(dead_code, reason = "the Linux checks report the local network")
)]
pub(in crate::app) struct Lan {
    /// The ports it bound, or why it could not listen.
    pub ports: Result<rfp_adapters::sources::funlink::LanPorts, String>,
    /// How many addresses the settings ask directly.
    pub hosts: usize,
    /// How many apps and devices on the network it hears now.
    pub peers: usize,
}

/// Session bus names that own a service now, and those D-Bus can start.
#[cfg(target_os = "linux")]
#[derive(Clone, Debug, Default)]
pub(in crate::app) struct BusNames {
    pub running: std::collections::BTreeSet<String>,
    pub activatable: std::collections::BTreeSet<String>,
}

/// Runs every check, grouped under section names. Reads the file system and
/// asks D-Bus, so call it on the I/O runtime.
#[cfg(target_os = "linux")]
pub(in crate::app) async fn probe(session: Session) -> Vec<(String, Vec<Check>)> {
    let portal = if session.wayland {
        Some(
            crate::app::shortcuts::portal_version()
                .await
                .map_err(|error| error.to_string()),
        )
    } else {
        None
    };
    let bus = tokio::time::timeout(std::time::Duration::from_secs(10), bus_names())
        .await
        .map_err(|_| tr().msg_compat_bus_timeout())
        .and_then(|names| names.map_err(|error| error.to_string()));
    tokio::task::spawn_blocking(move || {
        let mut checks = linux::checks(&session, portal, bus);
        checks.insert(
            0,
            (tr().msg_compat_section_session(), session.runtime_checks),
        );
        checks
    })
    .await
    .unwrap_or_default()
}

#[cfg(target_os = "linux")]
async fn bus_names() -> zbus::Result<BusNames> {
    let connection = zbus::Connection::session().await?;
    let bus = zbus::fdo::DBusProxy::new(&connection).await?;
    let names = |list: Vec<zbus::names::OwnedBusName>| {
        list.into_iter().map(|name| name.to_string()).collect()
    };
    Ok(BusNames {
        running: names(bus.list_names().await?),
        activatable: names(bus.list_activatable_names().await?),
    })
}

#[cfg(target_os = "macos")]
mod macos;

/// Runs every check, grouped under section names.
#[cfg(target_os = "macos")]
pub(in crate::app) async fn probe(session: Session) -> Vec<(String, Vec<Check>)> {
    tokio::task::spawn_blocking(move || {
        let mut checks = macos::checks(&session);
        checks.insert(
            0,
            (tr().msg_compat_section_session(), session.runtime_checks),
        );
        checks
    })
    .await
    .unwrap_or_default()
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
pub(in crate::app) async fn probe(session: Session) -> Vec<(String, Vec<Check>)> {
    vec![(tr().msg_compat_section_session(), session.runtime_checks)]
}

impl super::Player {
    pub(in crate::app) fn doctor_checks(&self, cx: &gpui::App) -> Vec<Check> {
        use super::Connection;
        let tr = tr();
        let connection = |title: String, detail: String, state| {
            let (health, status) = match state {
                Connection::Connected => (State::Ready, tr.msg_common_connected()),
                Connection::Connecting => (State::Limited, tr.msg_compat_status_connecting()),
                Connection::Disconnecting => (State::Limited, tr.msg_compat_status_disconnecting()),
                Connection::Disconnected => (State::Idle, tr.msg_common_disconnected()),
            };
            Check::new(title, detail, health).status(status)
        };
        let source = self.current_source.unwrap_or(self.selected_source);
        let mut checks = vec![
            connection(
                tr.msg_compat_source_title(),
                self.source_label(source).to_string(),
                self.connection,
            )
            .steps([Step::Text(tr.msg_compat_source_step())]),
        ];
        checks.extend(self.inputs.doctor_checks(
            self.source_is_visible(super::settings::SourceKind::IntifaceRelay.into()),
        ));
        let connected = self
            .output_order
            .iter()
            .filter(|id| self.output_connection(**id) == Connection::Connected)
            .count();
        checks.push(
            Check::new(
                tr.msg_compat_outputs_title(),
                tr.msg_compat_outputs_detail(
                    tr.integer(i64::try_from(connected).unwrap_or(i64::MAX)),
                    tr.integer(i64::try_from(self.output_order.len()).unwrap_or(i64::MAX)),
                ),
                if connected > 0 {
                    State::Ready
                } else {
                    State::Limited
                },
            )
            .steps([Step::Text(tr.msg_compat_outputs_step())]),
        );
        for id in &self.output_order {
            let output = self.output_summary(*id, cx);
            let name = output.id.kind.display_name();
            let target = output
                .detail
                .as_ref()
                .map_or_else(|| tr.msg_compat_output_no_target(), ToString::to_string);
            let detail = match output.rate {
                Some(rate) => tr.msg_compat_output_detail_rate(name, target, tr.integer(rate)),
                None => tr.msg_compat_output_detail(name, target),
            };
            checks.push(connection(
                tr.msg_compat_output_title(),
                detail,
                output.connection,
            ));
        }
        let loaded = self
            .axes
            .iter()
            .filter(|axis| axis.resource.is_some())
            .count();
        checks.push(
            Check::new(
                tr.msg_compat_scripts_title(),
                tr.msg_compat_scripts_detail(
                    tr.integer(i64::try_from(loaded).unwrap_or(i64::MAX)),
                    tr.integer(i64::try_from(self.axes.len()).unwrap_or(i64::MAX)),
                ),
                if loaded > 0 {
                    State::Ready
                } else {
                    State::Idle
                },
            )
            .steps([Step::Text(tr.msg_compat_scripts_step())]),
        );
        let speed = tr.number(self.media.speed, 2);
        let offset = tr.number(self.global_offset, 2);
        checks.push(Check::new(
            tr.msg_compat_playback_title(),
            if self.media.paused {
                tr.msg_compat_playback_paused(speed, offset)
            } else {
                tr.msg_compat_playback_playing(speed, offset)
            },
            if self.connection == Connection::Connected {
                State::Ready
            } else {
                State::Idle
            },
        ));
        if self.playback.device_recovery() {
            checks.push(
                Check::new(
                    tr.msg_compat_device_config_title(),
                    tr.msg_compat_device_config_detail(),
                    State::Limited,
                )
                .steps([Step::Text(tr.msg_compat_device_config_step())]),
            );
        }
        let errors: Vec<_> = self
            .errors
            .history()
            .map(|(_, message)| message.to_string())
            .collect();
        checks.push(
            Check::new(
                tr.msg_compat_errors_title(),
                if errors.is_empty() {
                    tr.msg_compat_errors_none()
                } else {
                    errors.join("\n")
                },
                if errors.is_empty() {
                    State::Ready
                } else {
                    State::Limited
                },
            )
            .steps([Step::Text(tr.msg_compat_errors_step())]),
        );
        let on_off = |on: bool| {
            if on {
                tr.msg_common_on()
            } else {
                tr.msg_common_off()
            }
        };
        checks.push(
            Check::new(
                tr.msg_compat_logging_title(),
                tr.msg_compat_logging_detail(
                    format!("{:?}", self.logging.level),
                    on_off(self.logging.ui),
                    on_off(self.logging.json),
                    crate::logging::directory().map_or_else(
                        || tr.msg_compat_logging_unavailable(),
                        |path| path.display().to_string(),
                    ),
                ),
                if self.logging.level == crate::logging::LogLevel::Off {
                    State::Limited
                } else {
                    State::Ready
                },
            )
            .steps([Step::Text(tr.msg_compat_logging_step())]),
        );
        checks
    }
}
