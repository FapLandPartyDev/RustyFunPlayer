//! Source membership and expansion are independent. Hiding an active source
//! waits for disconnect; settings survive removal and subsequent selection.

use crate::app::theme::Palette;
use crate::app::theme::colors;
use crate::app::widgets::modal::Modal;
use std::net::Ipv6Addr;

use gpui::{
    App, AppContext, Context, Entity, Focusable, FontWeight, IntoElement, KeyDownEvent, Pixels,
    Rgba, SharedString, Subscription, Task, Window, div, prelude::*, px, rgb,
};
use gpui_component::{
    ActiveTheme, Disableable, FocusableExt, Icon, Selectable, Sizable,
    button::{Button, ButtonCustomVariant, ButtonVariants},
    input::{Input, InputEvent, InputState, NumberInput},
    menu::{DropdownMenu, PopupMenuItem},
};
use rfp_core::text::is_regex_decimal;

use tokio::sync::oneshot;

use crate::i18n::tr;

use super::{
    Connection, NARROW_PANE_WIDTH, Player, TcpSource,
    settings::{ScanSettings, SourceId, SourceKind},
    widgets::{
        connect::{AutoConnectMark, auto_connect_button, connection_button},
        motion::Disclosure,
        popup_toolbar_button, toggle_switch, toolbar_button,
    },
};

/// Toolbar actions of the selected media source, before and after the
/// flexible space of a toolbar.
pub(super) struct SourceActions {
    /// Connects or disconnects; the mixer's top bar has its own.
    pub connect: gpui::AnyElement,
    pub leading: Vec<gpui::AnyElement>,
    pub trailing: Vec<gpui::AnyElement>,
}

#[derive(Debug)]
pub(super) struct ScanEditor {
    delay: Entity<InputState>,
    interval: Entity<InputState>,
    initial: ScanSettings,
}

impl ScanEditor {
    pub fn new(settings: ScanSettings, window: &mut Window, cx: &mut Context<Player>) -> Self {
        let mut field = |value: u32| {
            cx.new(|cx| {
                InputState::new(window, cx)
                    .default_value(value.to_string())
                    .validate(|text, _| text.is_empty() || text.parse::<u32>().is_ok())
                    .min(0.0)
                    .max(f64::from(u32::MAX))
                    .step(100.0)
            })
        };
        Self {
            delay: field(settings.delay_ms),
            interval: field(settings.interval_ms),
            initial: settings,
        }
    }

    pub fn settings(&self, cx: &App) -> ScanSettings {
        ScanSettings {
            delay_ms: self
                .delay
                .read(cx)
                .value()
                .parse()
                .unwrap_or(self.initial.delay_ms),
            interval_ms: self
                .interval
                .read(cx)
                .value()
                .parse()
                .unwrap_or(self.initial.interval_ms),
        }
    }

    /// The delay and interval fields, for the mixer's Source sheet.
    pub(super) fn fields(&self) -> [&Entity<InputState>; 2] {
        [&self.delay, &self.interval]
    }

    pub(super) fn open(&self, title: impl Into<SharedString>, window: &mut Window, cx: &mut App) {
        let title: SharedString = title.into();
        let delay = self.delay.clone();
        let interval = self.interval.clone();
        window.open_modal(cx, move |dialog, _, cx| {
            let tr = tr();
            let number = |field, label| {
                NumberInput::new(field)
                    .small()
                    .suffix("ms")
                    .accessibility_label(label)
            };
            dialog.centered().w(px(276.0)).title(title.clone()).child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(5.0))
                            .child(div().w(px(84.0)).flex_shrink_0().whitespace_nowrap().child(
                                crate::app::widgets::field_label(
                                    tr.msg_source_scan_delay_label(),
                                    cx,
                                ),
                            ))
                            .child(number(&delay, tr.msg_source_scan_delay()))
                            .child(super::widgets::help_badge(
                                cx,
                                "scan-delay-help",
                                tr.msg_source_scan_delay_help(),
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(5.0))
                            .child(div().w(px(84.0)).flex_shrink_0().whitespace_nowrap().child(
                                crate::app::widgets::field_label(
                                    tr.msg_source_scan_interval_label(),
                                    cx,
                                ),
                            ))
                            .child(number(&interval, tr.msg_source_scan_interval()))
                            .child(div().w(px(14.0))),
                    ),
            )
        });
    }
}

/// Endpoint fields size themselves to their text and share a focus border,
/// both drawn by the Player. Redraw for those changes, not for every cursor
/// blink that an observation of the input would also deliver.
pub(super) fn redraw_endpoint(
    input: &Entity<InputState>,
    cx: &mut Context<Player>,
) -> Subscription {
    cx.subscribe(input, |_, _, event: &InputEvent, cx| {
        if matches!(
            event,
            InputEvent::Change | InputEvent::Focus | InputEvent::Blur
        ) {
            cx.notify();
        }
    })
}

#[derive(Debug)]
pub(super) struct EndpointFields {
    pub host: Entity<InputState>,
    pub port: Entity<InputState>,
}

impl EndpointFields {
    pub fn new(endpoint: &str, window: &mut Window, cx: &mut Context<Player>) -> Self {
        let (host, port) = Self::split(endpoint);
        Self {
            host: cx.new(|cx| InputState::new(window, cx).default_value(host.to_owned())),
            port: cx.new(|cx| InputState::new(window, cx).default_value(port.to_owned())),
        }
    }

    fn split(endpoint: &str) -> (&str, &str) {
        let (host, port) = endpoint.rsplit_once(':').unwrap_or((endpoint, ""));
        (host.trim_start_matches('[').trim_end_matches(']'), port)
    }

    pub fn set(&self, endpoint: &str, window: &mut Window, cx: &mut Context<Player>) {
        let (host, port) = Self::split(endpoint);
        self.host
            .update(cx, |field, cx| field.set_value(host, window, cx));
        self.port
            .update(cx, |field, cx| field.set_value(port, window, cx));
        // Programmatic values emit no input event; see `redraw_endpoint`.
        cx.notify();
    }

    pub fn authority(&self, cx: &App) -> Option<String> {
        let host = self.host.read(cx).value();
        let host = host.trim();
        let port = endpoint_port(&self.port.read(cx).value())?;
        Some(if host.parse::<Ipv6Addr>().is_ok() {
            format!("[{host}]:{port}")
        } else {
            format!("{host}:{port}")
        })
    }

    pub fn render(
        &self,
        labels: [String; 2],
        valid: bool,
        disabled: bool,
        window: &Window,
        cx: &App,
    ) -> impl IntoElement {
        let focused = !disabled
            && [&self.host, &self.port]
                .into_iter()
                .any(|input| input.focus_handle(cx).is_focused(window));
        let border = endpoint_border(valid, focused);
        let [host_label, port_label] = labels;
        let field =
            |input: &Entity<InputState>, label: String, minimum: f32, maximum: f32, right: bool| {
                let value = input.read(cx).value();
                let width = endpoint_width(window, value.clone(), px(13.0), minimum, maximum);
                let field = div().w(width);
                if disabled {
                    // The editable field may still have a horizontal caret offset
                    // after its width changes. Paint the entire endpoint directly.
                    field.child(
                        div()
                            .flex()
                            .h(px(24.0))
                            .items_center()
                            .px_1()
                            .text_size(px(13.0))
                            .when(right, |text| text.justify_end())
                            .child(div().truncate().child(value)),
                    )
                } else {
                    field.child(
                        Input::new(input)
                            .small()
                            .appearance(false)
                            .px_1()
                            .text_size(px(13.0))
                            .when(right, |field| field.text_right())
                            .aria_label(label),
                    )
                }
            };
        div()
            .flex()
            .items_center()
            .border_b_1()
            .border_color(border)
            .when(disabled, |group| group.opacity(0.42))
            .child(field(&self.host, host_label, 50.0, 150.0, true))
            .child(div().px(px(5.0)).font_weight(FontWeight::BLACK).child(":"))
            .child(field(&self.port, port_label, 20.0, 52.0, false))
    }
}

fn endpoint_border(valid: bool, focused: bool) -> Rgba {
    rgb(match (valid, focused) {
        (false, _) => 0xa91212,
        (true, true) => colors::BLUE_GREY_400,
        (true, false) => 0xa0a0a0,
    })
}

fn endpoint_width(
    window: &Window,
    value: SharedString,
    font_size: Pixels,
    minimum: f32,
    maximum: f32,
) -> Pixels {
    let run = window.text_style().to_run(value.len());
    let width = window
        .text_system()
        .shape_line(value, font_size, &[run], None)
        .width;
    (width + px(12.0)).clamp(px(minimum), px(maximum))
}

fn endpoint_port(text: &str) -> Option<i32> {
    text.split(|character| !is_regex_decimal(character))
        .find(|part| !part.is_empty())?
        .parse::<i32>()
        .ok()
        .filter(|port| *port != 0)
        .map(|port| port.min(i32::from(u16::MAX)))
}

impl SourceKind {
    /// The name shown in the interface. Product names stay; [`Self::label`]
    /// is the stable English name that shortcut names and migration use.
    pub(super) fn title(self) -> SharedString {
        match self {
            Self::Internal => tr().msg_source_kind_internal().into(),
            #[cfg(unix)]
            Self::Web => tr().msg_source_kind_web().into(),
            Self::VirtualSerial => tr().msg_source_kind_virtual_serial().into(),
            Self::IntifaceRelay => tr().msg_source_kind_intiface_relay().into(),
            Self::TcodeNetwork => tr().msg_source_kind_tcode_network().into(),
            _ => self.label().into(),
        }
    }

    pub(super) const fn label(self) -> &'static str {
        match self {
            Self::Mpv => "MPV",
            Self::Ofs => "OFS",
            Self::FapLand => "FapLand",
            Self::Ive => "IVE",
            Self::Vlc => "VLC",
            Self::Mpc => "MPC-HC",
            Self::Whirligig => "Whirligig",
            Self::DeoVr => "DeoVR",
            Self::HereSphere => "HereSphere",
            Self::Internal => "Internal",
            Self::Emby => "Emby",
            Self::Jellyfin => "Jellyfin",
            Self::Plex => "Plex",
            #[cfg(unix)]
            Self::Web => "Web",
            Self::Edi => "EDI",
            Self::IntifaceRelay => "Intiface relay",
            Self::VirtualSerial => "Virtual serial",
            Self::TcodeNetwork => "TCode network",
        }
    }

    pub(super) const fn tcp_source(self) -> Option<TcpSource> {
        match self {
            Self::Mpc => Some(TcpSource::Mpc),
            Self::Whirligig => Some(TcpSource::Whirligig),
            Self::DeoVr => Some(TcpSource::Vr(rfp_adapters::sources::deovr::Player::DeoVr)),
            Self::HereSphere => Some(TcpSource::Vr(
                rfp_adapters::sources::deovr::Player::HereSphere,
            )),
            _ => None,
        }
    }

    pub(super) const fn supports_auto_connect(self) -> bool {
        if matches!(
            self,
            Self::IntifaceRelay | Self::VirtualSerial | Self::TcodeNetwork
        ) {
            return false;
        }
        #[cfg(unix)]
        {
            !matches!(
                self,
                Self::Web | Self::IntifaceRelay | Self::VirtualSerial | Self::TcodeNetwork
            )
        }
        #[cfg(not(unix))]
        {
            true
        }
    }
}

impl Player {
    pub(super) fn set_remote_endpoint(
        &mut self,
        source: SourceId,
        value: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(endpoint) = rfp_adapters::sources::media::legacy_tcp_endpoint(value) else {
            return;
        };
        if source.kind == SourceKind::Vlc {
            self.set_vlc_endpoint(source.index, &endpoint, window, cx);
        } else if let Some(panel) = self.tcp_panel(source) {
            panel.set_endpoint(&endpoint, window, cx);
            cx.notify();
        }
    }

    /// The automatic connection setting of `source`, if it has one.
    pub(super) fn source_auto_connect(&self, source: SourceId) -> Option<bool> {
        Some(match source.kind {
            SourceKind::Mpv => self.mpv_source.auto_connect,
            SourceKind::Ofs | SourceKind::FapLand | SourceKind::Ive => {
                self.ofs.get(&source)?.settings.auto_connect
            }
            SourceKind::Vlc => self.vlc.get(&source.index)?.settings.auto_connect,
            SourceKind::Mpc
            | SourceKind::Whirligig
            | SourceKind::DeoVr
            | SourceKind::HereSphere => self.tcp_sources.get(&source)?.settings.auto_connect,
            SourceKind::IntifaceRelay | SourceKind::VirtualSerial | SourceKind::TcodeNetwork => {
                return None;
            }
            SourceKind::Edi => self.edi.settings.auto_connect,
            SourceKind::Internal => self.internal.settings.auto_connect,
            SourceKind::Emby | SourceKind::Jellyfin | SourceKind::Plex => {
                self.servers.get(&source)?.settings.auto_connect
            }
            #[cfg(unix)]
            SourceKind::Web => return None,
        })
    }

    pub(super) fn change_source_auto_connect(
        &mut self,
        source: SourceId,
        enabled: Option<bool>,
        cx: &mut Context<Self>,
    ) {
        let setting = match source.kind {
            SourceKind::Mpv => &mut self.mpv_source.auto_connect,
            SourceKind::Ofs | SourceKind::FapLand | SourceKind::Ive => {
                match self.ofs.get_mut(&source) {
                    Some(panel) => &mut panel.settings.auto_connect,
                    None => return,
                }
            }
            SourceKind::Vlc => match self.vlc.get_mut(&source.index) {
                Some(panel) => &mut panel.settings.auto_connect,
                None => return,
            },
            SourceKind::Mpc
            | SourceKind::Whirligig
            | SourceKind::DeoVr
            | SourceKind::HereSphere => match self.tcp_sources.get_mut(&source) {
                Some(panel) => &mut panel.settings.auto_connect,
                None => return,
            },
            SourceKind::IntifaceRelay | SourceKind::VirtualSerial | SourceKind::TcodeNetwork => {
                return;
            }
            SourceKind::Edi => &mut self.edi.settings.auto_connect,
            SourceKind::Internal => &mut self.internal.settings.auto_connect,
            SourceKind::Emby | SourceKind::Jellyfin | SourceKind::Plex => {
                match self.servers.get_mut(&source) {
                    Some(panel) => &mut panel.settings.auto_connect,
                    None => return,
                }
            }
            #[cfg(unix)]
            SourceKind::Web => return,
        };
        *setting = enabled.unwrap_or(!*setting);
        cx.notify();
    }

    pub(super) fn apply_source_connection(
        &self,
        source: SourceId,
        command: super::ConnectionCommand,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Task<Result<(), String>> {
        use super::ConnectionCommand::{Connect, Disconnect, Toggle};

        let admission = self.source_admission.clone();
        cx.spawn_in(window, async move |this, cx| {
            let _admitted = admission.lock().await;
            loop {
                let (submitted, ready) = Self::update_desktop(&this, cx, |player, window, cx| {
                    let idle = !player.connection.busy();
                    if idle {
                        let active =
                            player.current_source == Some(source) && player.session.is_some();
                        match (command, active) {
                            (Connect, true) | (Disconnect, false) => {}
                            (Disconnect | Toggle, true) => {
                                player.disconnect_source(None, window, cx);
                            }
                            (Connect | Toggle, false) if player.session.is_some() => {
                                player.disconnect_source(Some(source), window, cx);
                            }
                            (Connect | Toggle, false) => {
                                player.connect_source(source, false, window, cx);
                            }
                        }
                    }
                    let ready = player.connection.busy().then(|| {
                        Self::observe_source_state(|player| !player.connection.busy(), cx)
                    });
                    (idle, ready)
                })
                .ok_or_else(|| tr().msg_source_window_closed())?;
                if let Some((_observer, ready)) = ready {
                    ready.await.map_err(|error| error.to_string())?;
                }
                if submitted {
                    return Ok(());
                }
            }
        })
    }

    pub(super) fn observe_source_state(
        ready: impl Fn(&Self) -> bool + 'static,
        cx: &mut Context<Self>,
    ) -> (Subscription, oneshot::Receiver<()>) {
        let (send, receive) = oneshot::channel();
        let mut send = Some(send);
        let observation = cx.observe_self(move |player, _| {
            if ready(player)
                && let Some(send) = send.take()
            {
                let _ = send.send(());
            }
        });
        (observation, receive)
    }

    pub(super) fn source(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let disclosure = Disclosure::new("source-disclosure", self.source_expanded, window, cx);
        let selected = self.selected_source;
        let connected =
            self.current_source == Some(selected) && self.connection == Connection::Connected;
        let visible = self.source_is_visible(selected);
        let view = cx.entity().downgrade();
        let restore_selection = (self.source_tabs_scroll.bounds().size.width == px(0.0))
            .then(|| {
                self.source_tabs
                    .iter()
                    .position(|&source| source == selected)
            })
            .flatten()
            .map(|position| (position, view.clone()));
        div()
            .id("media-sources")
            .rounded(px(2.0))
            .shadow_sm()
            .bg(cx.theme().background)
            .on_key_down(cx.listener(Self::source_key_down))
            .child(
                div()
                    .flex()
                    .h(px(36.0))
                    .items_center()
                    .bg(Palette::get(cx).toolbar())
                    .child(
                        div()
                            .when_some(restore_selection, |tabs, (position, view)| {
                                tabs.on_children_prepainted(move |_, window, _| {
                                    let view = view.clone();
                                    window.on_next_frame(move |_, cx| {
                                        let _ = view.update(cx, |this, cx| {
                                            if this.selected_source == selected
                                                && this.source_tabs.get(position) == Some(&selected)
                                            {
                                                this.source_tabs_scroll.scroll_to_item(position);
                                                cx.notify();
                                            }
                                        });
                                    });
                                })
                            })
                            .id("source-tabs")
                            .flex()
                            .flex_1()
                            .min_w_0()
                            .overflow_x_scroll()
                            .track_scroll(&self.source_tabs_scroll)
                            .children(
                                self.source_tabs
                                    .iter()
                                    .map(|&source| self.source_tab(source, cx)),
                            ),
                    )
                    .child(
                        self.source_membership_menu(
                            popup_toolbar_button(
                                "source-membership",
                                Icon::default().path("rfp/plus.svg"),
                                22.0,
                            )
                            .tooltip(tr().msg_source_toggle_tooltip()),
                            cx,
                        ),
                    )
                    .child(
                        toolbar_button(
                            "source-common-settings-trigger",
                            Icon::default().path("rfp/cog.svg"),
                            19.0,
                        )
                        .tooltip(tr().msg_source_common_settings())
                        .accessibility_label(tr().msg_source_settings_title())
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.source_scan
                                .open(tr().msg_source_settings_title(), window, cx)
                        })),
                    ),
            )
            .when(visible, |card| {
                let actions = self.source_actions(cx);
                card.child(
                    div()
                        .flex()
                        .h(px(36.0))
                        .items_center()
                        .bg(Palette::get(cx).toolbar())
                        .child(actions.connect)
                        .children(actions.leading)
                        .child(div().flex_1())
                        .children(actions.trailing)
                        .child(
                            toolbar_button("media-source-expand", disclosure.icon(), 24.0)
                                .tab_stop(false)
                                .disabled(selected.kind == SourceKind::Internal && !connected)
                                .tooltip(if self.source_expanded {
                                    tr().msg_common_close()
                                } else {
                                    tr().msg_common_open()
                                })
                                .accessibility_label(if self.source_expanded {
                                    tr().msg_source_details_close()
                                } else {
                                    tr().msg_source_details_open()
                                })
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.source_expanded = !this.source_expanded;
                                    cx.notify();
                                })),
                        ),
                )
                .children(disclosure.body(|| self.source_settings(window, cx)))
            })
    }

    /// Shows or hides the first source of each kind and removes further
    /// ones. Every interface offers this same menu, so a new [`SourceKind`]
    /// appears in all of them at once. Further sources come from service
    /// offers, or from "Add another" when adding them by hand is on.
    pub(super) fn source_membership_menu(
        &self,
        trigger: Button,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let choices = SourceKind::ALL.map(|kind| (kind, self.source_is_visible(kind.into())));
        let added: Vec<_> = self
            .source_tabs
            .iter()
            .filter(|source| source.index != 0)
            .map(|&source| (source, self.source_label(source)))
            .collect();
        let selected = self.source_is_visible(self.selected_source).then(|| {
            (
                self.selected_source,
                self.source_label(self.selected_source),
            )
        });
        let manual = self.funlink.settings.manual_services;
        let busy = self.connection.busy();
        let view = cx.entity().downgrade();
        trigger
            .accessibility_label(tr().msg_source_menu_label())
            .dropdown_menu(move |mut menu, window, cx| {
                for (kind, shown) in choices {
                    let view = view.clone();
                    menu = menu.item(
                        PopupMenuItem::new(kind.title())
                            .checked(shown)
                            .disabled(busy)
                            .on_click(move |_, window, cx| {
                                let _ = view.update(cx, |this, cx| {
                                    this.toggle_primary_source(kind, window, cx);
                                });
                            }),
                    );
                }
                if !added.is_empty() {
                    menu = menu.separator();
                }
                for (source, label) in &added {
                    let (source, view) = (*source, view.clone());
                    menu = menu.item(
                        PopupMenuItem::new(label.clone())
                            .checked(true)
                            .disabled(busy)
                            .on_click(move |_, window, cx| {
                                let _ = view.update(cx, |this, cx| {
                                    this.remove_source(source, window, cx);
                                });
                            }),
                    );
                }
                if manual || selected.is_some() {
                    menu = menu.separator();
                }
                if manual {
                    let add = view.clone();
                    menu = menu.submenu(
                        tr().msg_source_add_another(),
                        window,
                        cx,
                        move |mut menu, _, _| {
                            for kind in SourceKind::ALL
                                .into_iter()
                                .filter(|kind| kind.has_instances())
                            {
                                let view = add.clone();
                                menu = menu.item(PopupMenuItem::new(kind.title()).on_click(
                                    move |_, window, cx| {
                                        let _ = view.update(cx, |this, cx| {
                                            this.add_source(kind, window, cx);
                                        });
                                    },
                                ));
                            }
                            menu
                        },
                    );
                }
                if let Some((source, label)) = &selected {
                    let (source, rename) = (*source, view.clone());
                    menu = menu.item(
                        PopupMenuItem::new(tr().msg_source_rename_menu(label)).on_click(
                            move |_, window, cx| {
                                let _ = rename.update(cx, |this, cx| {
                                    this.open_rename_source(source, window, cx);
                                });
                            },
                        ),
                    );
                }
                menu
            })
    }

    /// Web startup can be canceled before a source session exists.
    pub(super) fn can_cancel_source_connection(&self) -> bool {
        #[cfg(unix)]
        {
            self.selected_source.kind == SourceKind::Web && self.web.pending.is_some()
        }
        #[cfg(not(unix))]
        {
            false
        }
    }

    /// Toolbar actions of the selected media source, independent of layout.
    pub(super) fn source_actions(&self, cx: &mut Context<Self>) -> SourceActions {
        let selected = self.selected_source;
        let connected =
            self.current_source == Some(selected) && self.connection == Connection::Connected;
        let busy = self.connection.busy();
        let can_cancel = self.can_cancel_source_connection();
        let auto_connect = self.source_auto_connect(selected);
        let source_label = self.source_label(selected);
        let tr = tr();
        let (connection_tooltip, connection_label) = if can_cancel {
            (
                tr.msg_source_cancel_connection(),
                tr.msg_source_cancel_connection_to(&source_label),
            )
        } else if connected {
            (
                tr.msg_common_disconnect(),
                tr.msg_source_disconnect_named(&source_label),
            )
        } else {
            (
                tr.msg_common_connect(),
                tr.msg_source_connect_named(&source_label),
            )
        };
        let connect = connection_button("mpv-connect", connected || can_cancel)
            .loading(busy && !can_cancel)
            .disabled(!can_cancel && !connected && !self.source_can_connect(selected, cx))
            .tooltip(connection_tooltip)
            .accessibility_label(connection_label)
            .on_click(cx.listener(|this, _, window, cx| this.toggle_connect(window, cx)))
            .into_any_element();
        let mut leading = Vec::new();
        if let Some(automatic) = auto_connect {
            leading.push(
                auto_connect_button(
                    gpui::ElementId::Name(
                        format!("{}-auto-connect", SourceId::from(selected.kind).key()).into(),
                    ),
                    automatic,
                    20.0,
                    AutoConnectMark::Toggled,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.change_source_auto_connect(selected, None, cx);
                }))
                .into_any_element(),
            );
        }
        let mut trailing = Vec::new();
        match selected.kind {
            SourceKind::Internal => {
                leading.extend(
                    self.internal_transport_buttons(connected, cx)
                        .map(IntoElement::into_any_element),
                );
                trailing.extend(
                    self.internal_playlist_buttons(connected, cx)
                        .map(IntoElement::into_any_element),
                );
            }
            SourceKind::Mpv => {
                let auto_start = self.mpv_source.auto_start();
                leading.push(
                    toolbar_button(
                        "mpv-auto-start",
                        Icon::default()
                            .path("rfp/auto-start.svg")
                            .opacity(if auto_start { 1.0 } else { 0.56 }),
                        20.0,
                    )
                    .toggled(auto_start)
                    .tooltip(tr.msg_source_mpv_auto_start())
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.mpv_source
                            .set_auto_start(!this.mpv_source.auto_start());
                        cx.notify();
                    }))
                    .into_any_element(),
                );
            }
            SourceKind::Ofs
            | SourceKind::FapLand
            | SourceKind::Ive
            | SourceKind::Vlc
            | SourceKind::Mpc
            | SourceKind::Whirligig
            | SourceKind::DeoVr
            | SourceKind::HereSphere
            | SourceKind::Edi
            | SourceKind::Emby
            | SourceKind::Jellyfin
            | SourceKind::Plex
            | SourceKind::IntifaceRelay
            | SourceKind::VirtualSerial
            | SourceKind::TcodeNetwork => {}
            #[cfg(unix)]
            SourceKind::Web => {}
        }
        SourceActions {
            connect,
            leading,
            trailing,
        }
    }

    /// Whether a disconnected source has an endpoint complete enough to connect.
    pub(super) fn source_can_connect(&self, source: SourceId, cx: &App) -> bool {
        match source.kind {
            SourceKind::IntifaceRelay | SourceKind::VirtualSerial | SourceKind::TcodeNetwork => {
                false
            }
            SourceKind::Vlc => self.vlc_connect_available(source.index, cx),
            SourceKind::Mpc
            | SourceKind::Whirligig
            | SourceKind::DeoVr
            | SourceKind::HereSphere => self
                .tcp_panel(source)
                .is_some_and(|panel| panel.endpoint(cx).is_some()),
            SourceKind::Emby | SourceKind::Jellyfin | SourceKind::Plex => self
                .servers
                .get(&source)
                .is_some_and(|panel| panel.can_connect(cx)),
            SourceKind::Ofs | SourceKind::FapLand | SourceKind::Ive => {
                self.ofs.contains_key(&source)
            }
            _ => true,
        }
    }

    /// Settings of the selected media source. Each [`SourceKind`] names its
    /// panel here, and every interface shows the panel from this one place.
    pub(super) fn source_settings(&self, window: &mut Window, cx: &mut Context<Self>) -> gpui::Div {
        let selected = self.selected_source;
        let connected =
            self.current_source == Some(selected) && self.connection == Connection::Connected;
        let narrow = self.pane_width(window) < NARROW_PANE_WIDTH;
        let active =
            self.current_source == Some(selected) && self.connection != Connection::Disconnected;
        let settings = match selected.kind {
            SourceKind::Internal => {
                connected.then(|| self.internal_playlist(cx).into_any_element())
            }
            SourceKind::Ofs | SourceKind::FapLand | SourceKind::Ive => self
                .ofs_controls(selected, window, cx)
                .map(IntoElement::into_any_element),
            SourceKind::VirtualSerial => {
                let input = self.virtual_serial_name_field(window, cx);
                Some(self.virtual_serial_controls(&input, cx).into_any_element())
            }
            SourceKind::IntifaceRelay => {
                Some(self.intiface_relay_controls(window, cx).into_any_element())
            }
            SourceKind::TcodeNetwork => {
                Some(self.tcode_network_controls(window, cx).into_any_element())
            }
            SourceKind::Edi => Some(self.edi_controls(window, cx).into_any_element()),
            SourceKind::Vlc => self.vlc.get(&selected.index).map(|panel| {
                panel
                    .controls(active, narrow, window, cx)
                    .into_any_element()
            }),
            #[cfg(unix)]
            SourceKind::Web => Some(self.web_controls(active, cx).into_any_element()),
            SourceKind::Mpc
            | SourceKind::Whirligig
            | SourceKind::DeoVr
            | SourceKind::HereSphere => self
                .tcp_panel(selected)
                .map(|panel| panel.controls(active, window, cx).into_any_element()),
            SourceKind::Emby | SourceKind::Jellyfin | SourceKind::Plex => self
                .servers
                .get(&selected)
                .map(|panel| panel.controls(active, narrow, cx).into_any_element()),
            SourceKind::Mpv => Some(self.mpv_controls(active, window, cx).into_any_element()),
        };
        div().children(settings)
    }

    fn mpv_controls(
        &self,
        disabled: bool,
        window: &Window,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let arguments_focused = !disabled && self.arguments.focus_handle(cx).is_focused(window);
        let palette = Palette::get(cx);
        // The mixer interface draws outlined fields, standard icon buttons
        // and one label column.
        let material = crate::app::ui::Interface::modern(cx);
        // Narrow windows put each label above its field.
        let compact = material && f32::from(window.viewport_size().width) < 760.0;
        let scheme = crate::app::ui::style::Style::get(cx).scheme;
        let field = |input: &Entity<InputState>, label, readonly, focused| {
            div()
                .flex_1()
                .min_w_0()
                .map(|field| {
                    if material {
                        field
                            .h(px(40.0))
                            .px(px(12.0))
                            .flex()
                            .items_center()
                            .rounded(px(4.0))
                            .border_1()
                            .border_color(if focused {
                                scheme.primary.hsla()
                            } else {
                                scheme.outline.hsla()
                            })
                    } else {
                        field.border_b_1().border_color(rgb(if focused {
                            0x718792
                        } else {
                            0x8a8a8a
                        }))
                    }
                })
                .child(
                    Input::new(input)
                        .small()
                        .appearance(false)
                        .readonly(readonly)
                        .disabled(disabled)
                        .px_0()
                        .text_size(px(if material { 14.0 } else { 13.0 }))
                        .aria_label(label),
                )
        };
        let label_column = |text: String| {
            div()
                .flex_shrink_0()
                .when(material, |label| label.w(px(96.0)))
                .when(compact, |label| label.w_full())
                .child(crate::app::widgets::field_label(text, cx))
        };
        let button = |id, icon, label: String| {
            if material {
                return Button::new(id)
                    .ghost()
                    .size(px(40.0))
                    .rounded_full()
                    .icon(
                        Icon::default()
                            .path(icon)
                            .text_color(scheme.on_surface_variant.hsla()),
                    )
                    .tooltip(label.clone())
                    .accessibility_label(label)
                    .disabled(disabled);
            }
            Button::new(id)
                .custom(
                    ButtonCustomVariant::new(cx)
                        .foreground(palette.tone(0x000000, 0xffffff).into())
                        .hover(palette.light)
                        .active(palette.dark),
                )
                .bg(palette.mid)
                .shadow_sm()
                .size(px(24.0))
                .rounded(px(12.0))
                .icon(Icon::default().path(icon))
                .tooltip(label.clone())
                .accessibility_label(label)
                .disabled(disabled)
        };
        let tr = tr();
        div()
            .when(!material, |form| form.h(px(101.0)).p(px(20.0)))
            .flex()
            .flex_col()
            .gap(px(if material { 12.0 } else { 10.0 }))
            .child(
                div()
                    .when(!compact, |row| {
                        row.h(px(if material { 40.0 } else { 24.0 }))
                    })
                    .flex()
                    .when(compact, |row| row.flex_wrap().gap_y(px(4.0)))
                    .items_center()
                    .when(material, |row| row.gap(px(8.0)))
                    .child(
                        label_column(tr.msg_source_mpv_executable_label())
                            .when(!material, |label| label.mr(px(15.0))),
                    )
                    .child(
                        field(
                            &self.executable,
                            tr.msg_source_mpv_executable(),
                            true,
                            false,
                        )
                        .id("mpv-executable-field")
                        .tooltip({
                            let path = self.executable.read(cx).value().to_string();
                            move |window, cx| {
                                gpui_component::tooltip::Tooltip::new(path.clone())
                                    .build(window, cx)
                            }
                        })
                        .when(!material, |field| field.mr(px(10.0)))
                        .when(compact, |field| field.flex_none().w_full()),
                    )
                    .child(
                        button(
                            "mpv-ipc-settings",
                            "rfp/cog.svg",
                            tr.msg_source_mpv_set_endpoint(),
                        )
                        .when(!material, |button| button.mr(px(5.0)))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.open_mpv_endpoint(window, cx);
                        })),
                    )
                    .child(
                        button(
                            "mpv-executable-path",
                            "rfp/file-download.svg",
                            tr.msg_source_mpv_set_path(),
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.choose_executable(window, cx);
                        })),
                    ),
            )
            .child(
                div()
                    .when(!compact, |row| {
                        row.h(px(if material { 40.0 } else { 24.0 }))
                    })
                    .flex()
                    .when(compact, |row| row.flex_wrap().gap_y(px(4.0)))
                    .items_center()
                    .gap(px(10.0))
                    .child(label_column(tr.msg_source_mpv_arguments_label()))
                    .child(field(
                        &self.arguments,
                        tr.msg_source_mpv_arguments(),
                        false,
                        arguments_focused,
                    )),
            )
    }

    fn open_mpv_endpoint(&self, window: &mut Window, cx: &mut App) {
        let endpoint = self.endpoint.clone();
        window.open_modal(cx, move |dialog, _, _| {
            dialog
                .centered()
                .w(px(360.0))
                .title(tr().msg_source_mpv_endpoint_title())
                .child(
                    Input::new(&endpoint)
                        .small()
                        .aria_label(tr().msg_source_mpv_endpoint()),
                )
        });
    }

    fn source_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let visible = &self.source_tabs;
        let Some(selected) = visible
            .iter()
            .position(|source| *source == self.selected_source)
        else {
            return;
        };
        let header_focused = self
            .source_focus
            .get(&self.selected_source)
            .is_some_and(|focus| focus.is_focused(window));
        let index = match event.keystroke.key.as_str() {
            "left" if header_focused => selected.saturating_sub(1),
            "right" if header_focused => (selected + 1).min(visible.len() - 1),
            "home" if header_focused => 0,
            "end" if header_focused => visible.len() - 1,
            "tab" if event.keystroke.modifiers.control => {
                let step = if event.keystroke.modifiers.shift {
                    visible.len() - 1
                } else {
                    1
                };
                (selected + step) % visible.len()
            }
            _ => return,
        };
        let next = visible[index];
        if next != self.selected_source {
            self.selected_source = next;
            self.source_tabs_scroll.scroll_to_item(index);
            if let Some(focus) = self.source_focus.get(&next) {
                focus.focus(window, cx);
            }
            cx.stop_propagation();
            cx.notify();
        }
    }

    fn source_tab(&self, source: SourceId, cx: &Context<Self>) -> impl IntoElement {
        let selected = self.selected_source == source;
        let status = if self.current_source == Some(source) {
            self.connection
        } else {
            Connection::Disconnected
        };
        let label = self.source_label(source);
        Button::new(source.element_id("media-source"))
            .ghost()
            .focus_ring(false)
            .role(gpui::Role::Tab)
            .accessibility_label(label.clone())
            .selected(selected)
            .when_some(self.source_focus.get(&source), |tab, focus| {
                tab.track_focus(focus)
            })
            .tab_stop(selected)
            .flex_shrink_0()
            .w(px(95.0))
            .h(px(36.0))
            .p_0()
            .rounded_none()
            .bg(Palette::get(cx).toolbar())
            .child(
                super::widgets::connection_tab::face(label, status, selected, Palette::get(cx))
                    .w(px(95.0))
                    .h(px(36.0))
                    .when(!selected, |tab| tab.opacity(0.82)),
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                this.selected_source = source;
                if let Some(focus) = this.source_focus.get(&source) {
                    focus.focus(window, cx);
                }
                cx.notify();
            }))
    }

    fn ofs_controls(
        &self,
        source: SourceId,
        window: &Window,
        cx: &Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let panel = self.ofs.get(&source)?;
        let endpoint_disabled =
            self.current_source == Some(source) && self.connection != Connection::Disconnected;
        let valid = panel.endpoint(cx).is_ok();
        let focused = [&panel.host, &panel.port]
            .into_iter()
            .any(|input| input.focus_handle(cx).is_focused(window));
        let border = endpoint_border(valid, focused);
        let field = |input: &Entity<InputState>, label, minimum: f32, maximum: f32| {
            let width = endpoint_width(window, input.read(cx).value(), px(12.0), minimum, maximum);
            div().w(width).child(
                Input::new(input)
                    .small()
                    .appearance(false)
                    .px_1()
                    .text_size(px(12.0))
                    .aria_label(label)
                    .disabled(endpoint_disabled),
            )
        };
        let view = cx.entity().downgrade();
        let peer = self
            .fapland_peer()
            .filter(|_| self.current_source == Some(source));
        Some(
            div()
                .flex()
                .items_center()
                .gap(px(10.0))
                .h(px(66.0))
                .px(px(20.0))
                .child(crate::app::widgets::field_label(
                    tr().msg_source_endpoint_label(),
                    cx,
                ))
                .child(
                    div()
                        .id("ofs-address")
                        .flex()
                        .min_w_0()
                        .items_center()
                        .border_b_1()
                        .border_color(border)
                        .when(endpoint_disabled, |address| address.opacity(0.42))
                        .child(
                            div()
                                .min_w(px(35.0))
                                .text_right()
                                .text_color(rgb(colors::SECONDARY_TEXT))
                                .child(panel.scheme.clone()),
                        )
                        .child(div().px_1().child("://"))
                        .child(field(&panel.host, tr().msg_source_host(), 40.0, 134.0))
                        .child(div().px_1().child(":"))
                        .child(field(&panel.port, tr().msg_source_port(), 24.0, 52.0))
                        .child(
                            div()
                                .max_w(px(92.0))
                                .truncate()
                                .text_color(rgb(colors::SECONDARY_TEXT))
                                .child(panel.path.clone()),
                        ),
                )
                .child(div().flex_1().min_w(px(10.0)))
                .children(self.ive_script_source(source).map(|site| {
                    div()
                        .id("ive-script-source")
                        .truncate()
                        .text_color(rgb(colors::SECONDARY_TEXT))
                        .child(tr().msg_source_ive_script_from(&site))
                }))
                .children(peer.map(|peer| {
                    let linked = match peer.version.as_deref() {
                        Some(version) => {
                            tr().msg_source_ofs_linked_version(&peer.application, version)
                        }
                        None => tr().msg_source_ofs_linked(&peer.application),
                    };
                    div()
                        .id("ofs-native-peer")
                        .truncate()
                        .text_color(rgb(colors::SECONDARY_TEXT))
                        .child(linked)
                }))
                .child(crate::app::widgets::field_label(
                    tr().msg_source_ofs_force_seek_label(),
                    cx,
                ))
                .child(
                    toggle_switch(
                        cx,
                        "ofs-force-seek",
                        tr().msg_source_ofs_force_seek(),
                        panel.settings.force_seek,
                    )
                    .on_change(move |checked, _, _, cx| {
                        let _ = view.update(cx, |this, cx| {
                            if let Some(panel) = this.ofs.get_mut(&source) {
                                panel.settings.force_seek = checked;
                            }
                            cx.notify();
                        });
                    }),
                )
                .child(super::widgets::help_badge(
                    cx,
                    "ofs-force-seek-help",
                    tr().msg_source_ofs_force_seek_help(),
                )),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::endpoint_port;

    #[test]
    fn port_entry_converts_the_first_decimal_run() {
        assert_eq!(endpoint_port("port 8080 (local 9000)"), Some(8080));
        assert_eq!(endpoint_port("65536"), Some(65535));
        assert_eq!(endpoint_port("2147483648 or 8080"), None);
        assert_eq!(endpoint_port("0 or 8080"), None);
        assert_eq!(endpoint_port("١23 or 8080"), None);
        assert_eq!(endpoint_port("𝟙23 or 8080"), Some(23));
    }
}
