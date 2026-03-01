//! The Funlink page of the settings window: which running applications and
//! games to offer, the IVE bridge, how an offer announces itself, the apps
//! that connect without asking, and the ones the user never wants offered
//! again.

use super::general::general_row;
use super::*;

type Apply = fn(&mut Player, bool, &mut Context<Player>);
type Forget = fn(&mut Player, &str, &mut Context<Player>);

impl ShortcutEditor {
    pub(super) fn funlink_controls(&self, cx: &Context<Self>) -> gpui::Div {
        let modern = crate::app::ui::Interface::modern(cx);
        let (settings, ive) = self
            .player
            .upgrade()
            .map(|player| {
                let player = player.read(cx);
                let funlink = &player.funlink;
                (funlink.settings.clone(), funlink.ive.enabled)
            })
            .unwrap_or_default();
        div()
            .flex()
            .flex_col()
            .when(modern, |page| {
                page.child(settings_section(
                    tr().msg_settings_funlink_section_offers(),
                    cx,
                ))
            })
            .child(self.funlink_toggle(
                "funlink-enabled",
                tr().msg_settings_funlink_enabled(),
                settings.enabled,
                Player::set_funlink_enabled,
                cx,
            ))
            .child(self.funlink_toggle(
                "funlink-detect-games",
                tr().msg_settings_funlink_detect_games(),
                settings.detect_games,
                Player::set_game_detection,
                cx,
            ))
            .child(self.funlink_toggle(
                "funlink-detect-ofs",
                tr().msg_settings_funlink_detect_ofs(),
                settings.detect_ofs,
                Player::set_ofs_detection,
                cx,
            ))
            .child(self.funlink_toggle(
                "funlink-detect-mpv",
                tr().msg_settings_funlink_detect_mpv(),
                settings.detect_mpv,
                Player::set_mpv_detection,
                cx,
            ))
            .child(self.funlink_toggle(
                "funlink-detect-devices",
                tr().msg_settings_funlink_detect_devices(),
                settings.detect_devices,
                Player::set_device_detection,
                cx,
            ))
            .child(self.funlink_toggle(
                "funlink-detect-players",
                tr().msg_settings_funlink_detect_players(),
                settings.detect_players,
                Player::set_player_detection,
                cx,
            ))
            .child(self.funlink_toggle(
                "funlink-detect-intiface",
                tr().msg_settings_funlink_detect_intiface(),
                settings.detect_intiface,
                Player::set_intiface_detection,
                cx,
            ))
            .child(self.funlink_toggle(
                "funlink-manual-services",
                tr().msg_settings_funlink_manual_services(),
                settings.manual_services,
                Player::set_manual_services,
                cx,
            ))
            .when(modern, |page| {
                page.child(settings_section(
                    tr().msg_settings_funlink_section_lan(),
                    cx,
                ))
            })
            .child(self.funlink_toggle(
                "funlink-lan",
                tr().msg_settings_funlink_lan(),
                settings.lan,
                Player::set_funlink_lan,
                cx,
            ))
            .child(self.funlink_lan_controls(settings.lan, cx))
            .when(modern, |page| {
                page.child(settings_section(
                    tr().msg_settings_funlink_section_ive(),
                    cx,
                ))
            })
            .child(self.funlink_toggle(
                "funlink-ive",
                tr().msg_settings_funlink_ive(),
                ive,
                Player::set_ive_bridge,
                cx,
            ))
            .when(modern, |page| {
                page.child(settings_section(
                    tr().msg_settings_funlink_section_announcement(),
                    cx,
                ))
            })
            .child(self.funlink_toggle(
                "funlink-animate",
                tr().msg_settings_funlink_animate(),
                settings.animate,
                Player::set_funlink_animation,
                cx,
            ))
            .child(
                self.funlink_toggle(
                    "funlink-sound",
                    tr().msg_settings_funlink_sound(),
                    settings.sound,
                    Player::set_funlink_sound,
                    cx,
                )
                .child(
                    Button::new("funlink-sound-test")
                        .ghost()
                        .small()
                        .label(tr().msg_settings_funlink_sound_test())
                        .accessibility_label(tr().msg_settings_funlink_sound_test_label())
                        .on_click(|_, _, _| Player::play_funlink_chime()),
                ),
            )
            .child(self.funlink_toggle(
                "funlink-notify",
                tr().msg_settings_funlink_notify(),
                settings.notify,
                Player::set_funlink_notifications,
                cx,
            ))
            .when(modern, |page| {
                page.child(settings_section(
                    tr().msg_settings_funlink_section_always(),
                    cx,
                ))
            })
            .child(self.funlink_toggle(
                "funlink-remember",
                tr().msg_settings_funlink_remember(),
                settings.remember,
                Player::set_funlink_remember,
                cx,
            ))
            .child(self.answer_list(
                AnswerList::Always,
                |player| player.always_connect().to_vec(),
                Player::forget_always_connect,
                cx,
            ))
            .when(modern, |page| {
                page.child(settings_section(
                    tr().msg_settings_funlink_section_never(),
                    cx,
                ))
            })
            .child(self.answer_list(
                AnswerList::Never,
                |player| player.never_ask().to_vec(),
                Player::forget_never_ask,
                cx,
            ))
    }

    /// The input of the addresses Funlink also asks on the local network.
    /// The player may be busy while the window opens, so its addresses are
    /// filled in right after.
    pub(super) fn bind_funlink_lan_hosts(
        player: &WeakEntity<Player>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<InputState> {
        let field = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(tr().msg_settings_funlink_lan_hosts_placeholder())
        });
        let source = player.clone();
        cx.defer_in(window, move |editor, window, cx| {
            let Some(hosts) = source
                .upgrade()
                .map(|player| player.read(cx).funlink.settings.lan_hosts.join(", "))
            else {
                return;
            };
            editor
                .funlink_lan_hosts
                .update(cx, |field, cx| field.set_value(hosts, window, cx));
        });
        let player = player.clone();
        cx.subscribe(&field, move |_, field, event: &InputEvent, cx| {
            if !matches!(event, InputEvent::Blur | InputEvent::PressEnter { .. }) {
                return;
            }
            let hosts = crate::app::funlink::parse_lan_hosts(&field.read(cx).value());
            let _ = player.update(cx, |player, cx| player.set_funlink_lan_hosts(hosts, cx));
        })
        .detach();
        field
    }

    /// What finding apps and devices on the local network brings along: a
    /// warning, the addresses also asked, and a search.
    fn funlink_lan_controls(&self, enabled: bool, cx: &Context<Self>) -> gpui::Div {
        let muted = Palette::get(cx).tone(0x666666, 0xb0b0b0);
        let label = tr().msg_settings_funlink_lan_hosts();
        let player = self.player.clone();
        let search = tr().msg_settings_funlink_lan_search();
        div()
            .flex()
            .flex_col()
            .child(
                div()
                    .px(px(5.0))
                    .pb(px(4.0))
                    .text_size(px(12.0))
                    .text_color(muted)
                    .child(tr().msg_settings_funlink_lan_note()),
            )
            .child(
                general_row(cx, &label, px(35.0)).child(
                    div().w(px(240.0)).child(
                        Input::new(&self.funlink_lan_hosts)
                            .small()
                            .aria_label(label.clone()),
                    ),
                ),
            )
            .when(enabled, |controls| {
                controls.child(
                    div().px(px(5.0)).py(px(4.0)).child(
                        Button::new("funlink-lan-search")
                            .ghost()
                            .small()
                            .label(search.clone())
                            .accessibility_label(search)
                            .on_click(move |_, _, cx| {
                                let _ = player.update(cx, |player, _| player.search_funlink_lan());
                            }),
                    ),
                )
            })
    }

    fn funlink_toggle(
        &self,
        id: &'static str,
        label: String,
        checked: bool,
        apply: Apply,
        cx: &Context<Self>,
    ) -> gpui::Div {
        let player = self.player.clone();
        let editor = cx.entity().downgrade();
        general_row(cx, &label, px(24.0)).child(
            material_checkbox(cx, id, checked)
                .accessibility_label(label)
                .on_change(move |state, _, _, cx| {
                    let _ = player.update(cx, |player, cx| {
                        apply(player, state == CheckboxState::Checked, cx);
                    });
                    let _ = editor.update(cx, |_, cx| cx.notify());
                }),
        )
    }

    /// The apps or games of one answer list, each with a button that
    /// removes it.
    fn answer_list(
        &self,
        list: AnswerList,
        entries: fn(&Player) -> Vec<crate::app::funlink::NeverAsk>,
        forget: Forget,
        cx: &Context<Self>,
    ) -> gpui::Div {
        let entries = self
            .player
            .upgrade()
            .map(|player| entries(player.read(cx)))
            .unwrap_or_default();
        if entries.is_empty() {
            let muted = Palette::get(cx).tone(0x666666, 0xb0b0b0);
            return general_row(cx, &list.label(), px(24.0)).child(
                div()
                    .text_color(muted)
                    .child(tr().msg_settings_funlink_no_apps()),
            );
        }
        div()
            .flex()
            .flex_col()
            .children(entries.into_iter().map(|entry| {
                let player = self.player.clone();
                let editor = cx.entity().downgrade();
                let app = entry.key();
                // An app on the local network is answered per address.
                let name = match entry.address {
                    Some(address) => {
                        tr().msg_settings_funlink_entry_at(&entry.name, address.to_string())
                    }
                    None => entry.name.clone(),
                };
                general_row(cx, &list.entry(&name), px(24.0)).child(
                    Button::new(gpui::ElementId::Name(
                        format!("funlink-{}-{app}", list.id()).into(),
                    ))
                    .ghost()
                    .small()
                    .label(tr().msg_common_remove())
                    .accessibility_label(list.remove(&name))
                    .on_click(move |_, _, cx| {
                        let _ = player.update(cx, |player, cx| forget(player, &app, cx));
                        let _ = editor.update(cx, |_, cx| cx.notify());
                    }),
                )
            }))
    }
}

/// One of the lists of remembered answers to an offer.
#[derive(Clone, Copy)]
enum AnswerList {
    Always,
    Never,
}

impl AnswerList {
    fn id(self) -> &'static str {
        match self {
            Self::Always => "always",
            Self::Never => "forget",
        }
    }

    fn label(self) -> String {
        match self {
            Self::Always => tr().msg_settings_funlink_section_always(),
            Self::Never => tr().msg_settings_funlink_never(),
        }
    }

    fn entry(self, name: &str) -> String {
        match self {
            Self::Always => tr().msg_settings_funlink_always_entry(name),
            Self::Never => tr().msg_settings_funlink_never_entry(name),
        }
    }

    fn remove(self, name: &str) -> String {
        match self {
            Self::Always => tr().msg_settings_funlink_always_remove(name),
            Self::Never => tr().msg_settings_funlink_never_remove(name),
        }
    }
}
