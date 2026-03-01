//! Server source configuration, device discovery and native credential slots.

use std::path::PathBuf;

use gpui::{
    App, Context, Entity, FontWeight, IntoElement, Subscription, Task, Window, div, prelude::*, px,
    rgb,
};
use gpui_component::{
    Disableable, Icon, Sizable,
    button::{Button, ButtonVariants},
    input::{Input, InputContentType, InputEvent, InputState},
    menu::{DropdownMenu, PopupMenuItem},
};
use rfp_adapters::sources::media_server::{
    DEFAULT_ENDPOINT, Device, ServerApi, ServerKind, ServerSession, normalize_endpoint,
    valid_plex_controller_id,
};
use serde::{Deserialize, Serialize};
use tokio::task::AbortHandle;

use crate::i18n::tr;

use super::{
    Connection, Player, SourceSession,
    credentials::{CREDENTIAL_TIMEOUT, Detached, Interrupted, PasswordUpdate, credential_slot},
    settings::SourceId,
    shortcuts::ShortcutKeyRef,
    task_result,
    widgets::{all_small_caps, toolbar_button},
};

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default)]
pub(super) struct ServerSettings {
    pub visible: bool,
    pub auto_connect: bool,
    endpoint: String,
    device_id: Option<String>,
    controller_id: Option<String>,
    pub saved_key: bool,
}

impl Default for ServerSettings {
    fn default() -> Self {
        Self {
            visible: false,
            auto_connect: false,
            endpoint: DEFAULT_ENDPOINT.into(),
            device_id: None,
            controller_id: None,
            saved_key: false,
        }
    }
}

impl ServerSettings {
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    pub(super) fn valid_endpoint(&self) -> bool {
        normalize_endpoint(&self.endpoint).is_ok()
    }

    pub(super) fn plex_default() -> Self {
        Self {
            endpoint: ServerKind::Plex.endpoint().into(),
            ..Self::default()
        }
    }

    pub(super) fn import_original(
        &mut self,
        endpoint: Option<String>,
        auto_connect: Option<bool>,
        device_id: Option<String>,
        controller_id: Option<String>,
    ) {
        if let Some(auto_connect) = auto_connect {
            self.auto_connect = auto_connect;
        }
        self.controller_id = controller_id.filter(|id| valid_plex_controller_id(id));
        if let Some(endpoint) = endpoint {
            let Ok(address) = normalize_endpoint(&endpoint) else {
                return;
            };
            self.endpoint = address.to_string();
        }
        self.device_id =
            device_id.filter(|id| !id.trim().is_empty() && !id.chars().any(char::is_control));
    }
}

#[derive(Debug)]
pub(super) struct ServerPanel {
    pub settings: ServerSettings,
    id: SourceId,
    kind: ServerKind,
    endpoint: Entity<InputState>,
    key: Entity<InputState>,
    profile: PathBuf,
    // An attached ServerSession retains its own endpoint, credential and device.
    desired_endpoint: Option<String>,
    key_dirty: bool,
    key_loading: bool,
    devices: Vec<Device>,
    revision: u64,
    refresh: Option<AbortHandle>,
}

impl ServerPanel {
    /// A panel for the server source `id`, which must name a server kind.
    pub fn new(
        id: SourceId,
        mut settings: ServerSettings,
        profile: PathBuf,
        window: &mut Window,
        cx: &mut Context<Player>,
    ) -> Self {
        let kind = id.kind.server().unwrap_or(ServerKind::Emby);
        match normalize_endpoint(&settings.endpoint) {
            Ok(address) => settings.endpoint = address.to_string(),
            Err(_) => {
                settings.endpoint = kind.endpoint().into();
                settings.device_id = None;
                settings.saved_key = false;
            }
        }
        let value = settings.endpoint.clone();
        Self {
            settings,
            id,
            kind,
            endpoint: cx.new(|cx| InputState::new(window, cx).default_value(value.clone())),
            key: cx.new(|cx| {
                InputState::new(window, cx)
                    .masked(true)
                    .placeholder(if kind == ServerKind::Plex {
                        tr().msg_source_server_plex_token()
                    } else {
                        tr().msg_source_server_api_key_placeholder()
                    })
            }),
            profile,
            desired_endpoint: normalize_endpoint(&value)
                .ok()
                .map(|address| address.to_string()),
            key_dirty: false,
            key_loading: false,
            devices: Vec::new(),
            revision: 0,
            refresh: None,
        }
    }

    pub fn subscribe(&self, window: &mut Window, cx: &mut Context<Player>) -> [Subscription; 2] {
        let id = self.id;
        [
            cx.subscribe_in(
                &self.endpoint,
                window,
                move |this, _, event: &InputEvent, window, cx| {
                    if matches!(event, InputEvent::Change) {
                        this.update_server_endpoint(id, window, cx);
                    }
                },
            ),
            cx.subscribe_in(
                &self.key,
                window,
                move |this, _, event: &InputEvent, _, cx| {
                    if matches!(event, InputEvent::Change) {
                        let Some(panel) = this.servers.get_mut(&id) else {
                            return;
                        };
                        panel.key_dirty = true;
                        panel.clear_clients();
                        cx.notify();
                    }
                },
            ),
        ]
    }

    fn clear_clients(&mut self) {
        self.invalidate_requests();
        self.devices.clear();
    }

    pub(super) fn invalidate_requests(&mut self) {
        self.revision = self.revision.wrapping_add(1);
        self.key_loading = false;
        if let Some(refresh) = self.refresh.take() {
            refresh.abort();
        }
    }

    fn can_refresh(&self, cx: &App) -> bool {
        self.refresh.is_none()
            && !self.key_loading
            && self.has_key(cx)
            && self.desired_endpoint.is_some()
    }

    /// The server's address as typed, such as `http://127.0.0.1:8096`.
    pub fn address(&self) -> Option<&str> {
        self.desired_endpoint.as_deref()
    }

    pub fn settings(&self) -> ServerSettings {
        let mut settings = self.settings.clone();
        if let Some(endpoint) = &self.desired_endpoint
            && *endpoint != settings.endpoint
        {
            settings.endpoint.clone_from(endpoint);
            settings.saved_key = false;
        }
        settings
    }

    pub fn secret(&self, cx: &App) -> Option<PasswordUpdate> {
        let endpoint = self
            .desired_endpoint
            .as_deref()
            .filter(|_| self.key_dirty)?;
        Some(PasswordUpdate::new(
            credential_slot(self.kind.id(), &self.profile, endpoint),
            self.key.read(cx).value().to_string(),
        ))
    }

    fn has_key(&self, cx: &App) -> bool {
        !self.key.read(cx).value().trim().is_empty()
    }

    pub fn can_connect(&self, cx: &App) -> bool {
        !self.key_loading
            && self.settings.device_id.is_some()
            && self.desired_endpoint.is_some()
            && self.has_key(cx)
    }

    pub fn auto_available(&self, cx: &App) -> bool {
        self.settings.auto_connect && self.can_connect(cx)
    }

    fn controller_id(&mut self) -> Result<String, String> {
        if let Some(id) = &self.settings.controller_id
            && valid_plex_controller_id(id)
            && (id.len() == 32 || self.kind == ServerKind::Plex)
        {
            return Ok(id.clone());
        }
        let mut bytes = [0; 16];
        getrandom::fill(&mut bytes).map_err(|error| error.to_string())?;
        let id = format!("{:032x}", u128::from_be_bytes(bytes));
        self.settings.controller_id = Some(id.clone());
        Ok(id)
    }

    pub fn controls(&self, disabled: bool, narrow: bool, cx: &Context<Player>) -> impl IntoElement {
        let (id, kind) = (self.id, self.kind);
        let can_refresh = !disabled && self.can_refresh(cx);
        let is_plex = kind == ServerKind::Plex;
        let tr = tr();
        let title = if is_plex {
            tr.msg_source_server_account()
        } else {
            tr.msg_source_server_client()
        };
        let placeholder = if is_plex && self.settings.device_id.is_none() {
            tr.msg_source_server_select_account()
        } else {
            title.clone()
        };
        let selected = self
            .devices
            .iter()
            .find(|device| Some(&device.id) == self.settings.device_id.as_ref())
            .map_or(placeholder.as_str(), |device| &device.name);
        let devices = self.devices.clone();
        let view = cx.entity().downgrade();
        let select_id = format!("{}-server-client-{}", kind.id(), id.index);
        let refresh_id = format!("{}-server-refresh-{}", kind.id(), id.index);
        div()
            .p(px(20.0))
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(
                div()
                    .flex()
                    .when(narrow, |row| row.flex_wrap())
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex()
                            .flex_1()
                            .min_w_0()
                            .items_center()
                            .gap(px(8.0))
                            .when(narrow, |row| row.flex_none().w_full())
                            .child(crate::app::widgets::field_label(
                                tr.msg_source_endpoint_label(),
                                cx,
                            ))
                            .child(
                                div().flex_1().min_w_0().child(
                                    Input::new(&self.endpoint)
                                        .small()
                                        .aria_label(tr.msg_source_server_endpoint(kind.label()))
                                        .disabled(disabled),
                                ),
                            ),
                    )
                    .child(
                        Button::new(select_id)
                            .ghost()
                            .small()
                            .w(px(184.0))
                            .label(selected.to_owned())
                            .accessibility_label(title)
                            .disabled(
                                disabled
                                    || self.refresh.is_some()
                                    || devices.is_empty()
                                    || !self.has_key(cx),
                            )
                            .dropdown_menu(move |mut menu, _, _| {
                                for device in &devices {
                                    let (source, device_id) = (id, device.id.clone());
                                    let name = device.name.clone();
                                    let description =
                                        format!("{}/{}", device.app_name, device.app_version);
                                    let view = view.clone();
                                    menu =
                                        menu.item(
                                            PopupMenuItem::element(move |_, _| {
                                                div()
                                                    .flex()
                                                    .flex_col()
                                                    .child(
                                                        div()
                                                            .font_weight(FontWeight::BOLD)
                                                            .child(name.clone()),
                                                    )
                                                    .children((!is_plex).then(|| {
                                                        div()
                                                            .text_size(px(10.0))
                                                            .font_features(all_small_caps())
                                                            .child(description.clone())
                                                    }))
                                            })
                                            .element_accessibility_label(device.name.clone())
                                            .on_click(move |_, _, cx| {
                                                let _ = view.update(cx, |this, cx| {
                                                    this.select_server_device(
                                                        source, &device_id, cx,
                                                    );
                                                });
                                            }),
                                        );
                                }
                                menu
                            }),
                    )
                    .child(
                        toolbar_button(
                            "clear-server-client",
                            Icon::default().path("rfp/close.svg"),
                            13.0,
                        )
                        .size(px(22.0))
                        .tooltip(if is_plex {
                            tr.msg_source_server_clear_account()
                        } else {
                            tr.msg_source_server_clear_client()
                        })
                        .disabled(disabled || self.settings.device_id.is_none())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(panel) = this.servers.get_mut(&id) {
                                panel.settings.device_id = None;
                            }
                            cx.notify();
                        })),
                    )
                    .child(
                        toolbar_button(refresh_id, Icon::default().path("rfp/refresh.svg"), 16.0)
                            .size(px(22.0))
                            .rounded_full()
                            .bg(rgb(0xe0e5e8))
                            .tooltip(match (is_plex, self.refresh.is_some()) {
                                (true, true) => tr.msg_source_server_refreshing_accounts(),
                                (true, false) => tr.msg_source_server_refresh_accounts(),
                                (false, true) => tr.msg_source_server_refreshing_clients(),
                                (false, false) => tr.msg_source_server_refresh(),
                            })
                            .loading(self.refresh.is_some())
                            .disabled(!can_refresh)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.refresh_server_devices(id, cx).detach();
                            })),
                    ),
            )
            .child(
                div().w(px(250.0)).child(
                    Input::new(&self.key)
                        .small()
                        .cleanable(true)
                        .mask_toggle()
                        .content_type(InputContentType::Password)
                        .aria_label(if is_plex {
                            tr.msg_source_server_plex_token()
                        } else {
                            tr.msg_source_server_api_key(kind.label())
                        })
                        .disabled(disabled),
                ),
            )
    }
}

impl Player {
    fn server_source_idle(&self, id: SourceId) -> bool {
        self.current_source != Some(id) || self.connection == Connection::Disconnected
    }

    fn change_server_endpoint(
        &mut self,
        id: SourceId,
        address: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(panel) = self.servers.get_mut(&id) else {
            return false;
        };
        if address == panel.desired_endpoint {
            return false;
        }
        panel.desired_endpoint = address;
        panel.clear_clients();
        panel.settings.device_id = None;
        panel.key_dirty = false;
        panel
            .key
            .update(cx, |input, cx| input.set_value("", window, cx));
        true
    }

    fn update_server_endpoint(
        &mut self,
        id: SourceId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(panel) = self.servers.get(&id) else {
            return;
        };
        let address = normalize_endpoint(panel.endpoint.read(cx).value().as_str())
            .ok()
            .map(|address| address.to_string());
        if self.change_server_endpoint(id, address, window, cx) {
            self.restore_server_key(id, window, cx);
        }
        cx.notify();
    }

    pub(super) fn set_server_shortcut_endpoint(
        &mut self,
        id: SourceId,
        value: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<Result<(), String>> {
        let Some(value) = value else {
            return Task::ready(Ok(()));
        };
        let Ok(address) = normalize_endpoint(value) else {
            return Task::ready(Ok(()));
        };
        let Some(panel) = self.servers.get(&id) else {
            return Task::ready(Ok(()));
        };
        let address = address.to_string();
        panel.endpoint.update(cx, |input, cx| {
            input.set_value(address.clone(), window, cx);
        });
        let changed = self.change_server_endpoint(id, Some(address), window, cx);
        cx.notify();
        if changed {
            // An explicit refresh later in the shortcut uses the restored key.
            self.load_server_key(id, false, window, cx)
        } else {
            Task::ready(Ok(()))
        }
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    /// Applies saved settings to the server source `id`. The device ID is
    /// kept as given, as if read from the settings file. The key stays with
    /// the credential store.
    pub(super) fn apply_server_settings(
        &mut self,
        id: SourceId,
        settings: ServerSettings,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.set_server_shortcut_endpoint(id, Some(&settings.endpoint), window, cx)
            .detach();
        let Some(panel) = self.servers.get_mut(&id) else {
            return;
        };
        panel.settings.auto_connect = settings.auto_connect;
        panel.settings.device_id = settings.device_id;
        cx.notify();
    }

    pub(super) fn apply_server_shortcut_key(
        &mut self,
        id: SourceId,
        name: &str,
        reference: Option<ShortcutKeyRef>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<Result<(), String>> {
        let Some(reference @ ShortcutKeyRef::Server(_)) = reference else {
            return Task::ready(Err(tr().msg_source_server_shortcut_no_credential()));
        };
        let Some(panel) = self.servers.get(&id) else {
            return Task::ready(Err(tr().msg_source_server_shortcut_no_source()));
        };
        let Some(endpoint) = panel.desired_endpoint.clone() else {
            return Task::ready(Err(tr().msg_source_server_shortcut_no_endpoint()));
        };
        let revision = panel.revision;
        let shortcuts = self.shortcuts.read(cx);
        if let Some(key) = shortcuts.staged_shortcut_key(name, reference) {
            self.set_server_shortcut_key(id, key, window, cx);
            return Task::ready(Ok(()));
        }
        let read = shortcuts
            .begin_shortcut_key_read(reference)
            .and_then(|permit| reference.start_read(&panel.profile, name, permit, &self.runtime));
        let read = match read {
            Ok(read) => read,
            Err(error) => return Task::ready(Err(error)),
        };
        cx.spawn_in(window, async move |this, cx| {
            let key = task_result(read.await)?;
            Self::update_desktop(&this, cx, |this, window, cx| {
                if this.servers.get(&id).is_none_or(|panel| {
                    panel.revision != revision
                        || panel.desired_endpoint.as_deref() != Some(endpoint.as_str())
                }) {
                    return Err(tr().msg_source_server_shortcut_changed());
                }
                this.set_server_shortcut_key(id, key, window, cx);
                Ok(())
            })
            .ok_or_else(|| tr().msg_source_server_shortcut_closed())??;
            Ok(())
        })
    }

    fn set_server_shortcut_key(
        &mut self,
        id: SourceId,
        key: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(panel) = self.servers.get_mut(&id) else {
            return;
        };
        if panel.key.read(cx).value().as_str() == key {
            return;
        }
        panel.clear_clients();
        panel.key_dirty = true;
        panel.key.update(cx, |input, cx| {
            input.set_masked(true, window, cx);
            input.set_value(key, window, cx);
        });
        cx.notify();
    }

    fn select_server_device(&mut self, source: SourceId, id: &str, cx: &mut Context<Self>) {
        if !self.server_source_idle(source) {
            return;
        }
        let Some(panel) = self.servers.get_mut(&source) else {
            return;
        };
        if panel.can_refresh(cx) && panel.devices.iter().any(|device| device.id == id) {
            panel.settings.device_id = Some(id.to_owned());
            cx.notify();
        }
    }

    pub(super) fn select_server_device_by_name(
        &mut self,
        id: SourceId,
        name: &str,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let Some(panel) = self.servers.get_mut(&id) else {
            return Ok(());
        };
        if panel.can_refresh(cx)
            && let Some(device) = device_id_by_name(panel.kind, &panel.devices, name)?
        {
            panel.settings.device_id = Some(device);
            cx.notify();
        }
        Ok(())
    }

    pub(super) fn restore_server_key(
        &mut self,
        id: SourceId,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        self.load_server_key(id, true, window, cx).detach();
    }

    fn load_server_key(
        &mut self,
        id: SourceId,
        discover: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Task<Result<(), String>> {
        let Some(panel) = self.servers.get_mut(&id) else {
            return Task::ready(Ok(()));
        };
        if panel.key_loading || panel.key_dirty || panel.has_key(cx) {
            return Task::ready(Ok(()));
        }
        let Some(endpoint) = panel
            .desired_endpoint
            .as_deref()
            .filter(|&endpoint| panel.settings.saved_key && panel.settings.endpoint == endpoint)
        else {
            return Task::ready(Ok(()));
        };
        let revision = panel.revision;
        let slot = credential_slot(panel.kind.id(), &panel.profile, endpoint);
        let Ok(result) = Detached::spawn("server-api-key-load", move || slot.load()) else {
            let error = tr().msg_source_server_credential_start_error();
            self.errors.report(error.clone().into());
            return Task::ready(Err(error));
        };
        panel.key_loading = true;
        let (unreadable, stopped, timed_out) = {
            let tr = tr();
            (
                tr.msg_source_server_credential_read_error(),
                tr.msg_source_server_credential_stopped(),
                tr.msg_source_server_credential_timed_out(),
            )
        };
        let result = self.runtime.spawn(async move {
            match result.within(CREDENTIAL_TIMEOUT).await {
                Ok(Ok(key)) => Ok(key),
                Ok(Err(_)) => Err(unreadable),
                Err(Interrupted::Stopped) => Err(stopped),
                Err(Interrupted::TimedOut) => Err(timed_out),
            }
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = task_result(result.await);
            let discovery = Self::update_desktop(&this, cx, |this, window, cx| {
                let Some(panel) = this
                    .servers
                    .get_mut(&id)
                    .filter(|panel| panel.revision == revision && !panel.key_dirty)
                else {
                    return Err(tr().msg_source_server_credential_changed());
                };
                panel.key_loading = false;
                let mut discovery = None;
                match result {
                    Ok(Some(key)) => {
                        panel
                            .key
                            .update(cx, |input, cx| input.set_value(key, window, cx));
                        if discover && this.source_is_visible(id) {
                            discovery = Some(this.refresh_server_devices(id, cx));
                        }
                    }
                    Ok(None) => panel.settings.saved_key = false,
                    Err(error) => {
                        this.errors.report(error.clone().into());
                        cx.notify();
                        return Err(error);
                    }
                }
                cx.notify();
                Ok(discovery)
            })
            .ok_or_else(|| tr().msg_source_server_credential_closed())??;
            if let Some(discovery) = discovery {
                discovery.await?;
            }
            Ok(())
        })
    }

    pub(super) fn refresh_server_devices(
        &mut self,
        id: SourceId,
        cx: &mut Context<Self>,
    ) -> Task<Result<(), String>> {
        if !self.server_source_idle(id) {
            return Task::ready(Ok(()));
        }
        let Some(panel) = self.servers.get_mut(&id) else {
            return Task::ready(Ok(()));
        };
        if !panel.can_refresh(cx) {
            return Task::ready(Ok(()));
        }
        let kind = panel.kind;
        let address = panel.desired_endpoint.clone().unwrap_or_default();
        let token = panel.key.read(cx).value().to_string();
        let controller = match panel.controller_id() {
            Ok(controller) => controller,
            Err(error) => {
                self.errors.report(error.into());
                cx.notify();
                return Task::ready(Ok(()));
            }
        };
        let revision = panel.revision;
        let task = self.runtime.spawn(async move {
            ServerApi::new(kind, normalize_endpoint(&address)?, &token, &controller)?
                .devices()
                .await
        });
        panel.refresh = Some(task.abort_handle());
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = task_result(task.await);
            this.update(cx, |this, cx| {
                let Some(panel) = this
                    .servers
                    .get_mut(&id)
                    .filter(|panel| panel.revision == revision)
                else {
                    return Err(tr().msg_source_server_refresh_changed());
                };
                panel.refresh = None;
                match result {
                    Ok(devices) => panel.devices = devices,
                    // Upstream handles refresh failures before returning to its shortcut runner.
                    Err(error) => this.errors.report(error.into()),
                }
                cx.notify();
                Ok(())
            })
            .map_err(|_| tr().msg_source_server_shortcut_closed())?
        })
    }

    pub(super) fn connect_media_server(
        &mut self,
        id: SourceId,
        generation: u64,
        automatic: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let Some(panel) = self.servers.get_mut(&id) else {
            self.finish_network_connection(
                Err(tr().msg_source_server_removed()),
                generation,
                automatic,
                window,
                cx,
            );
            return;
        };
        panel.invalidate_requests();
        let kind = panel.kind;
        let address = panel.desired_endpoint.clone().unwrap_or_default();
        let device = panel.settings.device_id.clone().unwrap_or_default();
        let token = panel.key.read(cx).value().to_string();
        let controller = match panel.controller_id() {
            Ok(controller) => controller,
            Err(error) => {
                self.finish_network_connection(Err(error), generation, automatic, window, cx);
                return;
            }
        };
        let task = self.runtime.spawn(async move {
            let api = ServerApi::new(kind, normalize_endpoint(&address)?, &token, &controller)?;
            ServerSession::connect(api, device, automatic).await
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = task_result(task.await)
                .map(|(session, events)| (SourceSession::Server(session), events));
            let _ = Self::update_desktop(&this, cx, |this, window, cx| {
                this.finish_network_connection(result, generation, automatic, window, cx);
            });
        })
        .detach();
    }
}

fn device_id_by_name(
    kind: ServerKind,
    devices: &[Device],
    name: &str,
) -> Result<Option<String>, String> {
    let mut matches = devices.iter().filter(|device| device.name == name);
    let first = matches.next();
    if kind == ServerKind::Plex && matches.next().is_some() {
        return Err(tr().msg_source_server_plex_ambiguous());
    }
    Ok(first.map(|device| device.id.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn devices_use_exact_names_and_plex_requires_an_unambiguous_account() {
        let device = |id: &str| Device {
            id: id.into(),
            name: "Living room".into(),
            app_name: String::new(),
            app_version: String::new(),
        };
        let devices = [device("1"), device("2")];
        for kind in [ServerKind::Emby, ServerKind::Jellyfin] {
            assert_eq!(
                device_id_by_name(kind, &devices, "Living room"),
                Ok(Some("1".into()))
            );
            assert_eq!(device_id_by_name(kind, &devices, "living room"), Ok(None));
        }
        assert!(device_id_by_name(ServerKind::Plex, &devices, "Living room").is_err());
        assert_eq!(
            device_id_by_name(ServerKind::Plex, &devices[..1], "Living room"),
            Ok(Some("1".into()))
        );
    }
}
