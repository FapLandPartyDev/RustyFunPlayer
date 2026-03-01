//! Internal source card and its repository-driven playlist duration.

use crate::app::theme::colors;
use std::{path::PathBuf, rc::Rc, sync::Arc};

use crate::app::theme::Palette;
use gpui::{Context, FontWeight, IntoElement, SharedString, Window, div, prelude::*, px, rgb};
use gpui_component::{
    Disableable, Icon,
    button::{Button, ButtonVariants},
};
use rfp_adapters::playback::PlaybackAction;
use rfp_adapters::sources::internal::{
    InternalControl, InternalSession, InternalSettings, PlaylistMode, PlaylistState,
    playlist::{Direction, Playlist, PlaylistInput},
};
use rfp_core::time::TimeSpan;
use serde::{Deserialize, Serialize};
use tokio::sync::watch;

use crate::i18n::tr;

use super::{
    Player, SourceSession, task_result,
    widgets::{all_small_caps, toolbar_button},
};

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub(super) struct InternalDesktopSettings {
    pub visible: bool,
    pub auto_connect: bool,
    #[serde(flatten)]
    pub source: InternalSettings,
}

#[derive(Debug)]
pub(super) struct InternalPanel {
    pub settings: InternalDesktopSettings,
    view: Option<PlaylistState>,
    /// Row text for the displayed playlist, rebuilt only when it is replaced.
    rows: Option<(Arc<Playlist>, Rc<[PlaylistRow]>)>,
    pub item_revision: Option<u64>,
    pub script_lookup: Option<ScriptLookup>,
    last_duration: Option<(u64, Option<TimeSpan>)>,
    duration_sequence: u64,
    closing_modes: Vec<(PlaylistMode, Option<bool>)>,
}

#[derive(Debug)]
struct PlaylistRow {
    number: SharedString,
    name: SharedString,
}

#[derive(Clone, Debug)]
pub(super) struct ScriptLookup {
    pub path: PathBuf,
    pub load_additional_scripts: bool,
}

impl InternalPanel {
    pub fn new(settings: InternalDesktopSettings) -> Self {
        Self {
            settings,
            view: None,
            rows: None,
            item_revision: None,
            script_lookup: None,
            last_duration: None,
            duration_sequence: 0,
            closing_modes: Vec::new(),
        }
    }

    pub fn take_closing_modes(&mut self) -> Vec<(PlaylistMode, Option<bool>)> {
        std::mem::take(&mut self.closing_modes)
    }

    pub fn finish_shutdown(&mut self, settings: Option<InternalSettings>) {
        if let Some(mut settings) = settings {
            for (mode, enabled) in self.closing_modes.drain(..) {
                settings.change_mode(mode, enabled);
            }
            self.settings.source = settings;
        } else {
            self.closing_modes.clear();
        }
    }

    fn set_view(&mut self, view: PlaylistState) {
        self.rows = view
            .playlist
            .as_ref()
            .map(|playlist| match self.rows.take() {
                Some((shown, rows)) if Arc::ptr_eq(&shown, playlist) => (shown, rows),
                _ => (playlist.clone(), playlist_rows(playlist)),
            });
        self.view = Some(view);
    }

    pub fn clear(&mut self) {
        self.view = None;
        self.rows = None;
        self.item_revision = None;
        self.script_lookup = None;
        self.last_duration = None;
        self.duration_sequence = 0;
    }
}

impl Player {
    pub(super) fn saved_internal_settings(&self) -> InternalDesktopSettings {
        let mut settings = self.internal.settings.clone();
        if let Some(SourceSession::Internal(session)) = &self.session {
            settings.source = session.client().subscribe().borrow().settings();
        }
        settings
    }

    pub(super) fn connect_internal(
        &mut self,
        generation: u64,
        automatic: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let input = self.internal.settings.source.playlist.clone();
        let connect = self.runtime.spawn(InternalSession::prepare(input));
        cx.spawn_in(window, async move |this, cx| {
            let result = task_result(connect.await);
            let _ = Self::update_desktop(&this, cx, |this, window, cx| {
                if this.generation != generation {
                    return;
                }
                let result = result.map(|playlist| {
                    let (session, events) = InternalSession::start(
                        playlist,
                        &this.internal.settings.source,
                        &this.runtime,
                    );
                    (SourceSession::Internal(session), events)
                });
                this.finish_network_connection(result, generation, automatic, window, cx);
            });
        })
        .detach();
    }

    pub(super) fn watch_internal(
        &mut self,
        mut updates: watch::Receiver<PlaylistState>,
        generation: u64,
        cx: &mut Context<Self>,
    ) {
        self.internal.set_view(updates.borrow_and_update().clone());
        cx.spawn(async move |this, cx| {
            while updates.changed().await.is_ok() {
                let view = updates.borrow_and_update().clone();
                let current = this.update(cx, |this, cx| {
                    if this.generation != generation {
                        return false;
                    }
                    this.internal.set_view(view);
                    cx.notify();
                    true
                });
                if !matches!(current, Ok(true)) {
                    break;
                }
            }
        })
        .detach();
    }

    pub(super) fn change_internal_mode(
        &mut self,
        mode: PlaylistMode,
        enabled: Option<bool>,
        cx: &mut Context<Self>,
    ) {
        if matches!(self.session, Some(SourceSession::Internal(_))) {
            self.internal_control(InternalControl::ChangeMode(mode, enabled), cx);
        } else {
            if self.connection == super::Connection::Disconnecting
                && self.current_kind() == Some(super::settings::SourceKind::Internal)
            {
                self.internal.closing_modes.push((mode, enabled));
            }
            self.internal.settings.source.change_mode(mode, enabled);
            cx.notify();
        }
    }

    pub(super) fn internal_control(&self, control: InternalControl, cx: &mut Context<Self>) {
        self.internal_control_for_item(control, None, cx);
    }

    pub(super) fn internal_control_for_item(
        &self,
        control: InternalControl,
        revision: Option<u64>,
        cx: &mut Context<Self>,
    ) {
        let Some(SourceSession::Internal(session)) = &self.session else {
            return;
        };
        let result = session.client().queue_for_item(control, revision);
        let generation = self.generation;
        cx.spawn(async move |this, cx| {
            let result = match result {
                Ok(receive) => receive
                    .await
                    .map_err(std::io::Error::other)
                    .and_then(|result| result),
                Err(error) => Err(error),
            };
            if let Err(error) = result {
                let _ = this.update(cx, |this, cx| {
                    if this.generation == generation {
                        this.errors.report(error.to_string().into());
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }

    pub(super) fn complete_internal_item(
        &self,
        revision: u64,
        attempt: u64,
        cx: &mut Context<Self>,
    ) {
        let Some(SourceSession::Internal(session)) = &self.session else {
            return;
        };
        let client = session.client();
        let (repeat, resolved) = tokio::sync::oneshot::channel();
        let owner = self.playback.client().queue_for_source(
            PlaybackAction::ResolvePlaylistEnd { revision, repeat },
            self.generation,
        );
        cx.background_executor()
            .spawn(async move {
                if let Ok(receipt) = owner
                    && receipt.wait().await.is_ok()
                    && let Ok(repeat) = resolved.await
                {
                    let _ = client
                        .send(InternalControl::CompleteItem {
                            revision,
                            attempt,
                            repeat,
                        })
                        .await;
                }
            })
            .detach();
    }

    pub(super) fn publish_internal_duration(
        &mut self,
        revision: u64,
        duration: Option<TimeSpan>,
        cx: &mut Context<Self>,
    ) {
        if self.internal.item_revision != Some(revision)
            || self.internal.last_duration == Some((revision, duration))
        {
            return;
        }
        let Some(SourceSession::Internal(session)) = &self.session else {
            return;
        };
        self.internal.last_duration = Some((revision, duration));
        self.internal.duration_sequence += 1;
        let media = session.client();
        let generation = self.generation;
        let selection = self.internal.duration_sequence;
        cx.spawn(async move |this, cx| {
            let result = media
                .send(InternalControl::ActiveScriptDuration {
                    revision,
                    selection,
                    duration,
                })
                .await;
            if let Err(error) = result {
                let _ = this.update(cx, |this, cx| {
                    if this.generation == generation {
                        this.errors.report(error.to_string().into());
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }

    pub(super) fn internal_transport_buttons(
        &self,
        connected: bool,
        cx: &Context<Self>,
    ) -> [Button; 5] {
        let view = self.internal.view.as_ref();
        let options = &self.internal.settings.source;
        let looping = view.map_or(options.looping, |view| view.looping);
        let shuffle = view.map_or(options.shuffle, |view| view.shuffle);
        let additional = view.map_or(options.load_additional_scripts, |view| {
            view.load_additional_scripts
        });
        let has_items = view
            .and_then(|view| view.playlist.as_ref())
            .is_some_and(|playlist| !playlist.items().is_empty());
        [
            toolbar_button(
                "internal-load-additional-scripts",
                Icon::default()
                    .path("rfp/file-multiple-outline.svg")
                    .opacity(if additional { 1.0 } else { 0.56 }),
                18.0,
            )
            .toggled(additional)
            .tooltip(tr().msg_source_internal_additional_scripts())
            .on_click(cx.listener(|this, _, _, cx| {
                this.change_internal_mode(PlaylistMode::LoadAdditionalScripts, None, cx);
            })),
            toolbar_button(
                "internal-loop",
                Icon::default()
                    .path("rfp/repeat.svg")
                    .when(!looping, |icon| icon.text_color(rgb(0x777777))),
                19.0,
            )
            .toggled(looping)
            .tooltip(tr().msg_source_internal_loop())
            .on_click(cx.listener(|this, _, _, cx| {
                this.change_internal_mode(PlaylistMode::Looping, None, cx);
            })),
            toolbar_button(
                "internal-shuffle",
                Icon::default()
                    .path("rfp/shuffle-variant.svg")
                    .when(!shuffle, |icon| icon.text_color(rgb(colors::INACTIVE))),
                19.0,
            )
            .toggled(shuffle)
            .tooltip(tr().msg_source_internal_shuffle())
            .on_click(cx.listener(|this, _, _, cx| {
                this.change_internal_mode(PlaylistMode::Shuffle, None, cx);
            })),
            toolbar_button(
                "internal-prev",
                Icon::default().path("rfp/skip-previous.svg"),
                19.0,
            )
            .disabled(!connected || !has_items)
            .tooltip(tr().msg_source_internal_previous())
            .on_click(cx.listener(|this, _, _, cx| {
                this.internal_control(InternalControl::Step(Direction::Previous), cx)
            })),
            toolbar_button(
                "internal-next",
                Icon::default().path("rfp/skip-next.svg"),
                19.0,
            )
            .disabled(!connected || !has_items)
            .tooltip(tr().msg_common_next())
            .on_click(cx.listener(|this, _, _, cx| {
                this.internal_control(InternalControl::Step(Direction::Next), cx)
            })),
        ]
    }

    pub(super) fn internal_playlist_buttons(
        &self,
        connected: bool,
        cx: &Context<Self>,
    ) -> [Button; 3] {
        let disabled = !connected
            || self
                .internal
                .view
                .as_ref()
                .is_none_or(|view| view.playlist.is_none());
        [
            toolbar_button(
                "internal-refresh",
                Icon::default().path("rfp/refresh.svg"),
                19.0,
            )
            .disabled(disabled)
            .tooltip(tr().msg_source_internal_refresh())
            .on_click(
                cx.listener(|this, _, _, cx| this.internal_control(InternalControl::Refresh, cx)),
            ),
            toolbar_button(
                "internal-cleanup",
                Icon::default().path("rfp/broom.svg"),
                19.0,
            )
            .disabled(disabled)
            .tooltip(tr().msg_source_internal_cleanup())
            .on_click(
                cx.listener(|this, _, _, cx| this.internal_control(InternalControl::Cleanup, cx)),
            ),
            toolbar_button(
                "internal-clear",
                Icon::default().path("rfp/close.svg"),
                19.0,
            )
            .disabled(disabled)
            .tooltip(tr().msg_source_internal_clear())
            .on_click(
                cx.listener(|this, _, _, cx| this.internal_control(InternalControl::Clear, cx)),
            ),
        ]
    }

    pub(super) fn internal_playlist(&self, cx: &Context<Self>) -> impl IntoElement {
        let area = div()
            .id("internal-playlist")
            .bg(Palette::get(cx).panel())
            .on_drop::<gpui::ExternalPaths>(cx.listener(
                |this, paths: &gpui::ExternalPaths, _, cx| {
                    this.internal_control(
                        InternalControl::Load(PlaylistInput::dropped(paths.paths().to_vec())),
                        cx,
                    );
                },
            ));
        let Some(view) = self
            .internal
            .view
            .as_ref()
            .filter(|view| view.playlist.is_some())
        else {
            return area.child(
                div()
                    .m(px(15.0))
                    .h(px(80.0))
                    .border_1()
                    .border_color(rgb(0xd3d3d3))
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .items_center()
                    .justify_center()
                    .child(Icon::default().path("rfp/inbox-arrow-down.svg"))
                    .child(tr().msg_source_internal_drop()),
            );
        };
        let (Some(playlist), Some((_, rows))) = (view.playlist.as_ref(), &self.internal.rows)
        else {
            return area;
        };
        area.child(
            div()
                .px(px(12.0))
                .pt(px(10.0))
                .pb(px(5.0))
                .flex()
                .gap(px(12.0))
                .items_center()
                .child(
                    div()
                        .font_features(all_small_caps())
                        .font_weight(FontWeight::BOLD)
                        .child(tr().msg_source_internal_playlist()),
                )
                .child({
                    let count =
                        |value: usize| tr().integer(i64::try_from(value).unwrap_or(i64::MAX));
                    tr().msg_source_internal_position(
                        count(view.current.map_or(0, |index| index + 1)),
                        count(playlist.items().len()),
                    )
                }),
        )
        .child(
            div()
                .id("internal-playlist-items")
                .max_h(px(208.0))
                .overflow_y_scroll()
                .children(playlist.items().iter().zip(rows.iter()).enumerate().map(
                    |(index, (item, row))| {
                        let current = view.current == Some(index);
                        div()
                            .flex()
                            .items_center()
                            .gap(px(5.0))
                            .px(px(12.0))
                            .h(px(29.0))
                            .when(current, |row| row.bg(rgb(0xe3e7e9)))
                            .child(
                                Button::new(("playlist-entry", index))
                                    .ghost()
                                    .flex_1()
                                    .min_w_0()
                                    .h(px(28.0))
                                    .px_0()
                                    .disabled(!item.exists)
                                    .child(
                                        div()
                                            .w_full()
                                            .flex()
                                            .items_center()
                                            .gap(px(5.0))
                                            .when(!item.exists, |label| {
                                                label.text_color(rgb(0xb71c1c))
                                            })
                                            .child(div().w(px(30.0)).child(row.number.clone()))
                                            .child(
                                                div().min_w_0().truncate().child(row.name.clone()),
                                            ),
                                    )
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.internal_control(InternalControl::Select(index), cx);
                                    })),
                            )
                            .child(
                                toolbar_button(
                                    ("playlist-remove", index),
                                    Icon::default().path("rfp/trash-can-outline.svg"),
                                    14.0,
                                )
                                .w(px(26.0))
                                .h(px(26.0))
                                .tooltip(tr().msg_source_internal_remove())
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        this.internal_control(InternalControl::Remove(index), cx);
                                    },
                                )),
                            )
                    },
                )),
        )
    }
}

fn playlist_rows(playlist: &Playlist) -> Rc<[PlaylistRow]> {
    playlist
        .items()
        .iter()
        .enumerate()
        .map(|(index, item)| PlaylistRow {
            number: format!("#{}", index + 1).into(),
            name: item
                .path
                .file_name()
                .unwrap_or(item.path.as_os_str())
                .to_string_lossy()
                .into_owned()
                .into(),
        })
        .collect()
}
