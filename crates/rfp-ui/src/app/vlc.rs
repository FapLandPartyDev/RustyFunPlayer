//! The compact VLC source card. Transport and playlist parsing stay off GPUI.

use std::path::PathBuf;

use gpui::{App, Context, Entity, IntoElement, Subscription, Window, div, prelude::*, px};

use crate::i18n::tr;
use gpui_component::{
    Sizable,
    input::{Input, InputContentType, InputEvent, InputState},
};
use rfp_adapters::{
    sources::vlc::{DEFAULT_ENDPOINT, VlcError, VlcSession, normalize_endpoint},
    storage::credentials::CredentialSlot,
};

use super::{
    Connection, Player, SourceKind, SourceSession,
    credentials::{Detached, PasswordUpdate, credential_slot},
    settings::SourceId,
    settings::VlcSettings,
    source::EndpointFields,
    task_result,
};

#[derive(Debug)]
pub(super) struct VlcPanel {
    pub settings: VlcSettings,
    index: usize,
    address: EndpointFields,
    password: Entity<InputState>,
    password_dirty: bool,
    password_loading: bool,
    active_endpoint: Option<String>,
    profile: PathBuf,
}

impl VlcPanel {
    pub fn new(
        index: usize,
        mut settings: VlcSettings,
        profile: PathBuf,
        window: &mut Window,
        cx: &mut Context<Player>,
    ) -> Self {
        if let Ok(endpoint) = normalize_endpoint(&settings.endpoint) {
            settings.endpoint = endpoint;
        } else {
            settings.endpoint = DEFAULT_ENDPOINT.into();
            settings.saved_password = false;
        }
        let active_endpoint = Some(settings.endpoint.clone());
        Self {
            index,
            address: EndpointFields::new(&settings.endpoint, window, cx),
            password: cx.new(|cx| InputState::new(window, cx).masked(true)),
            password_dirty: false,
            password_loading: false,
            active_endpoint,
            profile,
            settings,
        }
    }

    pub fn subscribe(&self, window: &mut Window, cx: &mut Context<Player>) -> [Subscription; 3] {
        let index = self.index;
        let [host, port] = [&self.address.host, &self.address.port].map(|input| {
            cx.subscribe_in(
                input,
                window,
                move |player, _, event: &InputEvent, window, cx| {
                    if matches!(event, InputEvent::Change) {
                        player.refresh_vlc_endpoint(index, window, cx);
                    }
                },
            )
        });
        [
            host,
            port,
            cx.subscribe_in(
                &self.password,
                window,
                move |player, _, event: &InputEvent, _, cx| {
                    if matches!(event, InputEvent::Change)
                        && let Some(panel) = player.vlc.get_mut(&index)
                    {
                        panel.password_dirty = true;
                        cx.notify();
                    }
                },
            ),
        ]
    }

    pub fn endpoint(&self, cx: &App) -> Result<String, VlcError> {
        let authority = self
            .address
            .authority(cx)
            .ok_or(VlcError::InvalidEndpoint)?;
        normalize_endpoint(&authority)
    }

    /// The password of VLC's web interface, for starting VLC with it.
    pub fn password(&self, cx: &App) -> String {
        self.password.read(cx).value().to_string()
    }

    pub fn has_password(&self, cx: &App) -> bool {
        !self.password.read(cx).value().is_empty()
    }

    pub fn saved_settings(&self, cx: &App) -> VlcSettings {
        let mut settings = self.settings.clone();
        if let Ok(endpoint) = self.endpoint(cx)
            && endpoint != settings.endpoint
        {
            settings.endpoint = endpoint;
            settings.saved_password = false;
        }
        settings
    }

    fn credential_slot(&self, endpoint: &str) -> CredentialSlot {
        credential_slot("vlc", &self.profile, endpoint)
    }

    pub fn password_update(&self, cx: &App) -> Option<PasswordUpdate> {
        if !self.password_dirty {
            return None;
        }
        let endpoint = self.endpoint(cx).ok()?;
        let password = self.password.read(cx).value().to_string();
        if password.is_empty()
            && (!self.settings.saved_password || endpoint != self.settings.endpoint)
        {
            return None;
        }
        Some(PasswordUpdate::new(
            self.credential_slot(&endpoint),
            password,
        ))
    }

    pub fn controls(
        &self,
        disabled: bool,
        narrow: bool,
        window: &Window,
        cx: &App,
    ) -> impl IntoElement {
        div()
            .flex()
            .items_center()
            .gap(px(10.0))
            .px(px(20.0))
            .map(|row| {
                if narrow {
                    row.flex_col().items_stretch().py(px(20.0))
                } else {
                    row.h(px(66.0))
                }
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .child(crate::app::widgets::field_label(
                        tr().msg_source_endpoint_label(),
                        cx,
                    ))
                    .child(self.address.render(
                        [
                            tr().msg_source_endpoint_host("VLC"),
                            tr().msg_source_endpoint_port("VLC"),
                        ],
                        self.endpoint(cx).is_ok(),
                        disabled,
                        window,
                        cx,
                    )),
            )
            .child(
                div()
                    .flex()
                    .min_w_0()
                    .items_center()
                    .gap(px(10.0))
                    .when(!narrow, |row| row.flex_1().pl(px(20.0)))
                    .child(crate::app::widgets::field_label(
                        tr().msg_source_vlc_password_label(),
                        cx,
                    ))
                    .child(
                        div().flex_1().min_w_0().child(
                            Input::new(&self.password)
                                .small()
                                .cleanable(true)
                                .mask_toggle()
                                .content_type(InputContentType::Password)
                                .aria_label(tr().msg_source_vlc_password())
                                .disabled(disabled),
                        ),
                    ),
            )
    }
}

impl Player {
    pub(super) fn set_vlc_endpoint(
        &mut self,
        index: usize,
        endpoint: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(panel) = self.vlc.get(&index) else {
            return;
        };
        panel.address.set(endpoint, window, cx);
        self.refresh_vlc_endpoint(index, window, cx);
    }

    fn refresh_vlc_endpoint(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(panel) = self.vlc.get_mut(&index) else {
            return;
        };
        let endpoint = panel.endpoint(cx).ok();
        if endpoint != panel.active_endpoint {
            panel.active_endpoint = endpoint;
            panel.password_dirty = false;
            // Programmatic clearing preserves the credential in its own vault slot.
            panel
                .password
                .update(cx, |field, cx| field.set_value("", window, cx));
            self.restore_vlc_password(index, window, cx);
        }
        cx.notify();
    }

    pub(super) fn restore_vlc_password(
        &mut self,
        index: usize,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let Some(panel) = self.vlc.get_mut(&index) else {
            return;
        };
        if !panel.settings.saved_password
            || panel.password_loading
            || panel.active_endpoint.as_deref() != Some(&panel.settings.endpoint)
        {
            return;
        }
        let endpoint = panel.settings.endpoint.clone();
        let credential = panel.credential_slot(&endpoint);
        let result = match Detached::spawn("vlc-credential-load", move || credential.load()) {
            Ok(result) => result,
            Err(error) => {
                self.errors.report(
                    tr().msg_source_vlc_credential_start_error(error.to_string())
                        .into(),
                );
                return;
            }
        };
        panel.password_loading = true;
        cx.spawn_in(window, async move |this, cx| {
            let password = result
                .finish()
                .await
                // The text of the receiver's own error.
                .map_err(|_| "channel closed".to_owned())
                .and_then(|outcome| outcome.map_err(|error| error.to_string()));
            let _ = Self::update_desktop(&this, cx, |this, window, cx| {
                let Some(panel) = this.vlc.get_mut(&index) else {
                    return;
                };
                panel.password_loading = false;
                if panel.password_dirty || panel.active_endpoint.as_deref() != Some(&endpoint) {
                    return;
                }
                match password {
                    Ok(Some(password)) => panel
                        .password
                        .update(cx, |input, cx| input.set_value(password, window, cx)),
                    Ok(None) => panel.settings.saved_password = false,
                    Err(error) => this
                        .errors
                        .report(tr().msg_source_vlc_credential_read_error(error).into()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn connect_vlc(
        &mut self,
        index: usize,
        generation: u64,
        automatic: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let panel = self.vlc.get(&index);
        let endpoint = panel.map_or(Err(VlcError::InvalidEndpoint), |panel| panel.endpoint(cx));
        let password = panel.map_or_else(String::new, |panel| {
            panel.password.read(cx).value().to_string()
        });
        let address = endpoint.as_ref().ok().cloned();
        let task = self
            .runtime
            .spawn(async move { VlcSession::connect(&endpoint?, &password, automatic).await });
        cx.spawn_in(window, async move |this, cx| {
            let result = task_result(task.await)
                .map(|(session, events)| (SourceSession::Vlc(session), events));
            let _ = Self::update_desktop(&this, cx, |this, window, cx| {
                if result.is_ok() && this.generation == generation {
                    this.web_connected = address;
                }
                this.finish_network_connection(result, generation, automatic, window, cx);
            });
        })
        .detach();
    }

    /// Fills in the password of the VLC source `index`, as typed by the user,
    /// so it is kept with the source.
    pub(super) fn set_vlc_password(
        &mut self,
        index: usize,
        password: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(panel) = self.vlc.get_mut(&index) else {
            return;
        };
        panel.password_dirty = true;
        panel.password.update(cx, |field, cx| {
            field.set_value(password.to_owned(), window, cx)
        });
        cx.notify();
    }

    pub(super) fn vlc_connect_available(&self, index: usize, cx: &App) -> bool {
        (self.current_source == Some(SourceId::new(SourceKind::Vlc, index))
            && self.connection == Connection::Connected)
            || self
                .vlc
                .get(&index)
                .is_some_and(|panel| panel.has_password(cx) && panel.endpoint(cx).is_ok())
    }
}
