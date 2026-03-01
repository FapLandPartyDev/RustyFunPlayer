//! Global shortcuts granted by the compositor through xdg-desktop-portal.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    error::Error,
    time::Duration,
};

use futures_util::StreamExt;
use tokio::{runtime::Handle, sync::watch, time::timeout};
use xkeysym::{Keysym, key};
use zbus::{
    Connection, ObjectPath, OwnedObjectPath, OwnedVariant, Proxy, Variant,
    connection::Builder as ConnectionBuilder,
    fdo::{DBusProxy, NameOwnerChangedStream},
    names::UniqueName,
    proxy::{Builder, CacheProperties, SignalStream},
};

use super::{GestureValue, InputOwner, ShortcutInput};
use crate::{APP_ID, i18n::tr};

const DESKTOP: &str = "org.freedesktop.portal.Desktop";
const DESKTOP_PATH: &str = "/org/freedesktop/portal/desktop";
const SHORTCUTS: &str = "org.freedesktop.portal.GlobalShortcuts";
const SESSION: &str = "org.freedesktop.portal.Session";
const REQUEST: &str = "org.freedesktop.portal.Request";
const REGISTRY: &str = "org.freedesktop.host.portal.Registry";
// Each session has a dedicated bus peer. Older KDE backends use the token
// for persistent assignments when the frontend supplies no desktop ID.
const SESSION_TOKEN: &str = "rustyfunplayer";

type Dict = HashMap<String, OwnedVariant>;
type ShortcutList = Vec<(String, Dict)>;
type Result<T> = std::result::Result<T, Box<dyn Error + Send + Sync>>;

#[derive(Clone, Debug, Default)]
pub(super) enum Status {
    #[default]
    Idle,
    Connecting,
    Unavailable(String),
    Connected {
        shortcuts: BTreeMap<String, String>,
        can_configure: bool,
        notice: Option<String>,
    },
}

#[derive(Debug)]
pub(super) struct Monitor {
    registration: watch::Sender<BTreeSet<String>>,
    configure: watch::Sender<()>,
}

impl Monitor {
    pub(super) fn start(
        input: &ShortcutInput,
        runtime: &Handle,
    ) -> (Self, watch::Receiver<Status>) {
        let (registration, desired) = watch::channel(BTreeSet::new());
        let (configure, commands) = watch::channel(());
        let (status, updates) = watch::channel(Status::Idle);
        runtime.spawn(monitor(input.clone(), desired, commands, status));
        (
            Self {
                registration,
                configure,
            },
            updates,
        )
    }

    pub(super) fn register(&self, triggers: BTreeSet<String>, retry: bool) {
        self.registration.send_if_modified(|desired| {
            if *desired == triggers && !retry {
                return false;
            }
            *desired = triggers;
            true
        });
    }

    pub(super) fn configure(&self) {
        self.configure.send_replace(());
    }
}

// Portal chords have a single base keysym and don't distinguish modifier sides.
pub(super) fn preferred_trigger(chord: &str) -> Option<String> {
    let mut modifiers = BTreeSet::new();
    let mut base = None;
    for symbol in chord.split(',') {
        let symbol = Keysym::new(symbol.parse().ok()?);
        match symbol.raw() {
            key::Control_L | key::Control_R => modifiers.insert("CTRL"),
            key::Alt_L | key::Alt_R => modifiers.insert("ALT"),
            key::Shift_L | key::Shift_R => modifiers.insert("SHIFT"),
            key::Super_L | key::Super_R => modifiers.insert("LOGO"),
            _ if base.is_some() || symbol.is_modifier_key() || symbol.raw() == 0 => return None,
            _ => {
                let name = symbol.name()?;
                base = Some(if let Some(name) = name.strip_prefix("XK_") {
                    name.to_owned()
                } else {
                    format!("XF86{}", name.strip_prefix("XF86XK_")?)
                });
                continue;
            }
        };
    }
    let base = base?;
    Some(
        modifiers
            .into_iter()
            .chain([base.as_str()])
            .collect::<Vec<_>>()
            .join("+"),
    )
}

pub(super) fn id(trigger: &str) -> String {
    format!("key-{}", trigger.replace('+', "-"))
}

pub(super) fn is_hyprland_session() -> bool {
    std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|desktop| {
        desktop
            .split(':')
            .any(|name| name.eq_ignore_ascii_case("Hyprland"))
    })
}

pub(super) fn valid_trigger(trigger: &str) -> bool {
    let mut parts = trigger.rsplit('+');
    let Some(key) = parts.next() else {
        return false;
    };
    !key.is_empty()
        && key
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
        && parts
            .try_fold("ZZZ", |previous, modifier| {
                (matches!(modifier, "ALT" | "CTRL" | "LOGO" | "SHIFT") && modifier < previous)
                    .then_some(modifier)
            })
            .is_some()
}

async fn monitor(
    input: ShortcutInput,
    mut desired: watch::Receiver<BTreeSet<String>>,
    mut configure: watch::Receiver<()>,
    updates: watch::Sender<Status>,
) {
    loop {
        let current = desired.borrow_and_update().clone();
        if current.is_empty() {
            updates.send_replace(Status::Idle);
        } else {
            updates.send_replace(Status::Connecting);
            let connection = tokio::select! {
                biased;
                changed = desired.changed() => {
                    if changed.is_err() { return; }
                    continue;
                }
                connection = connect() => connection,
            };
            match connection {
                Ok(connection) => {
                    let session = object_path(&connection, "session", SESSION_TOKEN);
                    configure.borrow_and_update();
                    let result = tokio::select! {
                        biased;
                        _ = desired.changed() => None,
                        result = run(&connection, &session, &current, &input, &mut configure, &updates) => Some(result),
                    };
                    input.send(
                        InputOwner::WaylandGlobal,
                        String::new(),
                        GestureValue::SourceDisconnected,
                    );
                    // Close even if a bind is waiting for consent. Disconnecting the
                    // dedicated bus peer also withdraws any outstanding request.
                    if let Ok(session) = session {
                        let _ = timeout(
                            Duration::from_secs(2),
                            connection.call_method(
                                Some(DESKTOP),
                                session,
                                Some(SESSION),
                                "Close",
                                &(),
                            ),
                        )
                        .await;
                    }
                    let _ = connection.close().await;
                    match result {
                        None => {
                            if desired.has_changed().is_err() {
                                return;
                            }
                            continue;
                        }
                        Some(Ok(true)) => continue,
                        Some(Ok(false)) => {
                            error_status(&updates, tr().msg_shortcut_wayland_session_closed())
                        }
                        Some(Err(error)) => error_status(&updates, error),
                    }
                }
                Err(error) => error_status(&updates, error),
            }
        }
        if desired.changed().await.is_err() {
            return;
        }
    }
}

/// The version of the desktop's GlobalShortcuts portal. Fails when no portal
/// backend of the session offers one.
pub(in crate::app) async fn portal_version() -> Result<u32> {
    let connection = connect().await?;
    let portal = Builder::<Proxy<'_>>::new(&connection)
        .destination(DESKTOP)
        .path(DESKTOP_PATH)
        .interface(SHORTCUTS)
        .cache_properties(CacheProperties::No)
        .build()
        .await?;
    Ok(timeout(
        Duration::from_secs(10),
        portal.get_property::<u32>("version"),
    )
    .await??)
}

async fn connect() -> Result<Connection> {
    let builder = ConnectionBuilder::session().method_timeout(Duration::from_secs(30));
    Ok(timeout(Duration::from_secs(10), builder.build()).await??)
}

fn error_status(updates: &watch::Sender<Status>, error: impl std::fmt::Display) {
    log::debug!("Wayland global shortcuts: {error}");
    updates.send_replace(Status::Unavailable(error.to_string()));
}

async fn run(
    connection: &Connection,
    session: &zbus::Result<OwnedObjectPath>,
    triggers: &BTreeSet<String>,
    input: &ShortcutInput,
    configure: &mut watch::Receiver<()>,
    updates: &watch::Sender<Status>,
) -> Result<bool> {
    let path = session.as_ref().map_err(Clone::clone)?;
    let bus = DBusProxy::new(connection).await?;
    let mut owners = bus
        .receive_name_owner_changed_with_args(&[(0, DESKTOP)])
        .await?;
    let owner = match bus.get_name_owner(DESKTOP.try_into()?).await {
        Err(zbus::fdo::Error::NameHasNoOwner(_)) => {
            bus.start_service_by_name(DESKTOP.try_into()?, 0)
                .await
                .map_err(|error| tr().msg_shortcut_wayland_portal_unavailable(error.to_string()))?;
            bus.get_name_owner(DESKTOP.try_into()?).await?
        }
        result => result?,
    };
    let portal = Builder::new(connection)
        .destination(owner.as_str())
        .path(DESKTOP_PATH)
        .interface(SHORTCUTS)
        .cache_properties(CacheProperties::No)
        .build()
        .await?;
    let session = Proxy::new(connection, owner.as_str(), path.as_str(), SESSION).await?;
    let registration = PortalSession {
        portal,
        session,
        input,
        updates,
    };
    tokio::select! {
        biased;
        _ = owner_lost(&mut owners, &owner) => Ok(true),
        result = registration.listen(triggers, configure) => result.map(|()| false),
    }
}

async fn owner_lost(owners: &mut NameOwnerChangedStream, owner: &UniqueName<'_>) {
    while let Some(signal) = owners.next().await {
        if signal
            .args()
            .is_ok_and(|args| args.old_owner.as_ref() == Some(owner))
        {
            return;
        }
    }
    // If the session bus itself stopped, let the portal call report that error.
    std::future::pending::<()>().await;
}

struct PortalSession<'a> {
    portal: Proxy<'a>,
    session: Proxy<'a>,
    input: &'a ShortcutInput,
    updates: &'a watch::Sender<Status>,
}

impl PortalSession<'_> {
    async fn listen(
        &self,
        triggers: &BTreeSet<String>,
        configure: &mut watch::Receiver<()>,
    ) -> Result<()> {
        let connection = self.portal.connection();
        let owner = self.portal.destination().as_str();
        let registry = Proxy::new(connection, owner, DESKTOP_PATH, REGISTRY).await?;
        // Older frontends lack Registry. Current frontends require the desktop ID
        // on the very same connection before its first portal call.
        if let Err(error) = registry
            .call::<_, _, ()>("Register", &(APP_ID, Dict::new()))
            .await
            && !unknown_interface(&error)
        {
            return Err(tr()
                .msg_shortcut_wayland_register_failed(error.to_string())
                .into());
        }
        let version: u32 = self
            .portal
            .get_property("version")
            .await
            .map_err(|error| tr().msg_shortcut_wayland_portal_unavailable(error.to_string()))?;
        let path = self.session.path();
        let mut events = self.portal.receive_all_signals().await?;
        let mut closed = self.session.receive_signal("Closed").await?;
        let create = self.request_signal("create").await?;
        let mut create_options = options("create");
        create_options.insert("session_handle_token", Variant::from(SESSION_TOKEN));
        let handle = self.portal.call("CreateSession", &create_options).await?;
        let (code, result) = response(create, handle).await?;
        if code != 0 {
            return Err(tr().msg_shortcut_wayland_session_denied().into());
        }
        // This particular response historically carries the object path as a string.
        let returned = result
            .get("session_handle")
            .ok_or_else(|| tr().msg_shortcut_wayland_missing_session())?;
        if !returned
            .downcast_ref::<&str>()
            .is_ok_and(|name| name == path.as_str())
            && !returned
                .downcast_ref::<ObjectPath<'_>>()
                .is_ok_and(|name| name == *path)
        {
            return Err(tr().msg_shortcut_wayland_unexpected_session().into());
        }

        let names: BTreeMap<_, _> = triggers
            .iter()
            .map(|trigger| (id(trigger), trigger))
            .collect();
        let shortcuts: Vec<_> = names
            .iter()
            .map(|(id, trigger)| {
                let description = tr().msg_shortcut_wayland_description(trigger.as_str());
                (
                    id.as_str(),
                    HashMap::from([
                        ("description", Variant::from(description)),
                        ("preferred_trigger", Variant::from(trigger.as_str())),
                    ]),
                )
            })
            .collect();
        let bind = self.request_signal("bind").await?;
        // An empty parent is valid when no exported Wayland window handle is available.
        let handle = self
            .portal
            .call("BindShortcuts", &(path, shortcuts, "", options("bind")))
            .await?;
        let bind_result = tokio::select! {
            biased;
            _ = closed.next() => return Ok(()),
            result = response(bind, handle) => result?,
        };
        let (code, result) = bind_result;
        let notice = match code {
            0 => None,
            1 => Some(tr().msg_shortcut_wayland_denied()),
            _ => Some(tr().msg_shortcut_wayland_failed()),
        };
        let mut shortcuts = if code == 0 {
            assigned_shortcuts(
                result
                    .get("shortcuts")
                    .ok_or_else(|| tr().msg_shortcut_wayland_missing_assignments())?
                    .try_clone()?
                    .try_into()?,
                &names,
            )
        } else {
            BTreeMap::new()
        };
        let can_configure = version >= 2;
        self.publish_status(&shortcuts, can_configure, notice.as_deref());
        let mut pressed = BTreeMap::new();
        loop {
            let signal = tokio::select! {
                biased;
                _ = closed.next() => return Ok(()),
                command = configure.changed() => {
                    command?;
                    if can_configure {
                        let result = self.portal.call::<_, _, ()>("ConfigureShortcuts", &(path, "", Dict::new())).await;
                        if let Err(error) = result {
                            let notice = tr().msg_shortcut_wayland_open_failed(error.to_string());
                            self.publish_status(&shortcuts, can_configure, Some(&notice));
                        }
                    }
                    continue;
                }
                signal = events.next() => {
                    signal.ok_or_else(|| tr().msg_shortcut_wayland_stopped())?
                }
            };
            let header = signal.header();
            let Some(member) = header.member().map(|member| member.as_str()) else {
                continue;
            };
            let body = signal.body();
            match member {
                "Activated" | "Deactivated" => {
                    let (session, shortcut, _, _) =
                        body.deserialize::<(ObjectPath<'_>, &str, u64, Dict)>()?;
                    if session == *path
                        && shortcuts.contains_key(shortcut)
                        && let Some(trigger) = names.get(shortcut)
                    {
                        let generation = self.input.generation();
                        let active = member == "Activated";
                        if active {
                            if pressed.contains_key(shortcut) {
                                continue;
                            }
                            pressed.insert(shortcut.to_owned(), generation);
                        } else if pressed.remove(shortcut) != Some(generation) {
                            continue;
                        }
                        self.input.send_at_generation(
                            InputOwner::WaylandGlobal,
                            (*trigger).clone(),
                            GestureValue::Button(active),
                            generation,
                        );
                    }
                }
                "ShortcutsChanged" => {
                    let (session, changed) =
                        body.deserialize::<(ObjectPath<'_>, ShortcutList)>()?;
                    if session != *path {
                        continue;
                    }
                    let assignments = assigned_shortcuts(changed, &names);
                    pressed.retain(|id, generation| {
                        if assignments.get(id) == shortcuts.get(id) && assignments.contains_key(id)
                        {
                            return true;
                        }
                        if let Some(trigger) = names.get(id) {
                            self.input.send_at_generation(
                                InputOwner::WaylandGlobal,
                                (*trigger).clone(),
                                GestureValue::ButtonCanceled,
                                *generation,
                            );
                        }
                        false
                    });
                    shortcuts = assignments;
                    self.publish_status(&shortcuts, can_configure, None);
                }
                _ => {}
            }
        }
    }

    async fn request_signal(&self, token: &str) -> Result<SignalStream<'static>> {
        let connection = self.portal.connection();
        let path = object_path(connection, "request", token)?;
        let request = Proxy::new_owned(
            connection.clone(),
            self.portal.destination().to_owned(),
            path,
            REQUEST,
        )
        .await?;
        Ok(request.receive_signal("Response").await?)
    }

    fn publish_status(
        &self,
        shortcuts: &BTreeMap<String, String>,
        can_configure: bool,
        notice: Option<&str>,
    ) {
        self.updates.send_replace(Status::Connected {
            shortcuts: shortcuts.clone(),
            can_configure,
            notice: notice.map(str::to_owned),
        });
    }
}

fn options(token: &str) -> HashMap<&'static str, Variant<'_>> {
    HashMap::from([("handle_token", Variant::from(token))])
}

fn object_path(
    connection: &Connection,
    object: &str,
    token: &str,
) -> zbus::Result<OwnedObjectPath> {
    let sender = connection.unique_name().ok_or(zbus::Error::MissingField)?;
    let sender = sender.as_str().trim_start_matches(':').replace('.', "_");
    OwnedObjectPath::try_from(format!(
        "/org/freedesktop/portal/desktop/{object}/{sender}/{token}"
    ))
}

async fn response(mut signal: SignalStream<'_>, handle: OwnedObjectPath) -> Result<(u32, Dict)> {
    let message = timeout(Duration::from_secs(180), signal.next())
        .await?
        .ok_or_else(|| tr().msg_shortcut_wayland_request_closed())?;
    if message.header().path() != Some(&*handle) {
        return Err(tr().msg_shortcut_wayland_unexpected_request().into());
    }
    Ok(message.body().deserialize()?)
}

fn assigned_shortcuts(
    shortcuts: ShortcutList,
    names: &BTreeMap<String, &String>,
) -> BTreeMap<String, String> {
    shortcuts
        .into_iter()
        .filter(|(id, _)| names.contains_key(id))
        .map(|(id, properties)| {
            let trigger = properties
                .get("trigger_description")
                .and_then(|value| value.downcast_ref::<&str>().ok())
                .unwrap_or_default()
                .to_owned();
            (id, trigger)
        })
        .collect()
}

fn unknown_interface(error: &zbus::Error) -> bool {
    matches!(
        error,
        zbus::Error::FDO(error) if matches!(
            error.as_ref(),
            zbus::fdo::Error::UnknownInterface(_) | zbus::fdo::Error::UnknownMethod(_)
        )
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portal_triggers_use_one_base_keysym_and_unsided_modifiers() {
        let chord = |symbols: &[u32]| {
            symbols
                .iter()
                .map(u32::to_string)
                .collect::<Vec<_>>()
                .join(",")
        };
        let left = preferred_trigger(&chord(&[key::F9, key::Control_L, key::Alt_R]));
        let right = preferred_trigger(&chord(&[key::F9, key::Control_R, key::Alt_L]));
        assert_eq!(left.as_deref(), Some("ALT+CTRL+F9"));
        assert_eq!(left, right);
        assert_eq!(id("ALT+CTRL+F9"), "key-ALT-CTRL-F9");
        assert!(valid_trigger("ALT+CTRL+F9"));
        assert!(!valid_trigger("ALT+CTRL+CTRL+F9"));
        assert!(!valid_trigger("F9+F10"));
        assert!(preferred_trigger(&chord(&[key::Control_L])).is_none());
        assert!(preferred_trigger(&chord(&[key::F9, key::F10])).is_none());
    }
}
