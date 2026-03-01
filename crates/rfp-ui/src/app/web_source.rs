//! Native settings for the owned Chromium playback window.

use std::path::PathBuf;

use gpui::{App, Context, Entity, IntoElement, Window, div, prelude::*, px, rgb};
use gpui_component::{
    Disableable, Sizable,
    input::{Input, InputState},
};
use rfp_adapters::sources::{
    media::MediaEvents,
    web::{BrowserSettings, Session, WebControl, WebError, start_url},
};
use serde::{Deserialize, Serialize};
use tokio::{sync::oneshot, task::JoinHandle};
use tokio_util::sync::CancellationToken;

use crate::i18n::tr;

use super::{
    Player, SourceSession,
    widgets::{labeled_row, toggle_switch},
};

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub(super) struct WebSettings {
    pub visible: bool,
    start_page: String,
    executable: String,
    private: bool,
}

#[derive(Debug)]
pub(super) struct WebPanel {
    pub visible: bool,
    start_page: Entity<InputState>,
    executable: Entity<InputState>,
    speed: Entity<InputState>,
    profile: PathBuf,
    private: bool,
    pub pending: Option<PendingWeb>,
}

#[derive(Debug)]
pub(super) struct PendingWeb {
    stop: CancellationToken,
    ready: oneshot::Receiver<Result<(Session, MediaEvents), WebError>>,
}

impl PendingWeb {
    pub fn cancel(&self) {
        self.stop.cancel();
    }

    pub async fn finish(self) {
        self.cancel();
        if let Ok(Ok((session, _))) = self.ready.await
            && let Err(error) = session.shutdown().await
        {
            eprintln!("Cannot close the native browser: {error}");
        }
    }
}

impl WebPanel {
    pub fn new(
        settings: WebSettings,
        profile: PathBuf,
        window: &mut Window,
        cx: &mut Context<Player>,
    ) -> Self {
        Self {
            visible: settings.visible,
            start_page: cx.new(|cx| {
                InputState::new(window, cx)
                    .default_value(settings.start_page)
                    .placeholder("about:blank")
            }),
            executable: cx.new(|cx| {
                InputState::new(window, cx)
                    .default_value(settings.executable)
                    .placeholder("chromium")
            }),
            speed: cx.new(|cx| InputState::new(window, cx).default_value("1.0")),
            profile,
            private: settings.private,
            pending: None,
        }
    }

    pub fn settings(&self, cx: &App) -> WebSettings {
        WebSettings {
            visible: self.visible,
            start_page: self.start_page.read(cx).value().trim().to_owned(),
            executable: self.executable.read(cx).value().trim().to_owned(),
            private: self.private,
        }
    }

    fn browser_settings(&self, cx: &App) -> BrowserSettings {
        let settings = self.settings(cx);
        let executable = if settings.executable.is_empty() {
            PathBuf::from("chromium")
        } else {
            PathBuf::from(settings.executable)
        };
        BrowserSettings {
            executable,
            profile: self.profile.clone(),
            start_page: settings.start_page,
            private: self.private,
        }
    }
}

impl Player {
    pub(super) fn connect_web(&mut self, generation: u64, window: &Window, cx: &mut Context<Self>) {
        let settings = self.web.browser_settings(cx);
        let stop = CancellationToken::new();
        let (complete, ready) = oneshot::channel();
        self.web.pending = Some(PendingWeb {
            stop: stop.clone(),
            ready,
        });
        let startup = stop.clone();
        let task = self.runtime.spawn(async move {
            let result = Session::start(settings, startup).await;
            if let Err(Ok((session, _))) = complete.send(result) {
                let _ = session.shutdown().await;
            }
        });
        self.watch_web_start(task, generation, window, cx);
    }

    fn watch_web_start(
        &mut self,
        task: JoinHandle<()>,
        generation: u64,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        cx.spawn_in(window, async move |this, cx| {
            let startup = task.await;
            let _ = Self::update_desktop(&this, cx, |this, window, cx| {
                if this.generation != generation {
                    return;
                }
                let Some(mut pending) = this.web.pending.take() else {
                    return;
                };
                let result = startup
                    .map_err(|error| error.to_string())
                    .and_then(|()| pending.ready.try_recv().map_err(|error| error.to_string()))
                    .and_then(|result| result.map_err(|error| error.to_string()));
                if pending.stop.is_cancelled() {
                    if let Ok((session, _)) = result {
                        let (complete, ready) = oneshot::channel();
                        this.web.pending = Some(PendingWeb {
                            stop: pending.stop,
                            ready,
                        });
                        let task = this.runtime.spawn(async move {
                            let _ = session.shutdown().await;
                            let _ = complete.send(Err(WebError::Cancelled));
                        });
                        this.watch_web_start(task, generation, window, cx);
                        return;
                    }
                    this.connection = super::Connection::Disconnected;
                    this.current_source = None;
                    cx.notify();
                    return;
                }
                let result = result.map(|(session, events)| (SourceSession::Web(session), events));
                this.finish_network_connection(result, generation, false, window, cx);
            });
        })
        .detach();
    }

    pub(super) fn web_controls(&self, connected: bool, cx: &Context<Self>) -> impl IntoElement {
        let label_width = px(96.0);
        use gpui_component::button::{Button, ButtonVariants};
        let url = self.web.start_page.read(cx).value();
        let valid = start_url(&url).is_ok();
        let open = matches!(&self.session, Some(SourceSession::Web(session)) if session.client().revision().is_some());
        let panel = cx.entity().downgrade();
        let tr = tr();
        div()
            .p(px(20.0))
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(labeled_row(
                tr.msg_source_web_start_page(),
                label_width,
                Input::new(&self.web.start_page)
                    .small()
                    .aria_label(tr.msg_source_web_start_page_label())
                    .disabled(connected)
                    .when(!valid, |input| input.border_color(rgb(0xa91212))),
            ))
            .child(labeled_row(
                tr.msg_source_web_browser(),
                label_width,
                Input::new(&self.web.executable)
                    .small()
                    .aria_label(tr.msg_source_web_browser_label())
                    .disabled(connected),
            ))
            .child(labeled_row(
                tr.msg_source_web_private(),
                label_width,
                toggle_switch(
                    cx,
                    "web-private",
                    tr.msg_source_web_private(),
                    self.web.private,
                )
                .disabled(connected)
                .on_change(move |value, _, _, cx| {
                    let _ = panel.update(cx, |this, cx| {
                        this.web.private = value;
                        cx.notify();
                    });
                }),
            ))
            .when(connected, |view| {
                view.child(labeled_row(
                    tr.msg_source_web_rate(),
                    label_width,
                    div()
                        .flex()
                        .gap(px(6.0))
                        .items_center()
                        .child(
                            Input::new(&self.web.speed)
                                .small()
                                .aria_label(tr.msg_source_web_rate_label())
                                .disabled(!open),
                        )
                        .child(
                            Button::new("apply-web-speed")
                                .ghost()
                                .small()
                                .label(tr.msg_source_web_rate_set())
                                .disabled(!open)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if let Some(SourceSession::Web(session)) = &this.session
                                        && let Ok(speed) = this.web.speed.read(cx).value().parse()
                                        && let Err(error) = session.client().send_at(
                                            this.presented_item_revision,
                                            WebControl::Speed(speed),
                                        )
                                    {
                                        this.errors.report(error.to_string().into());
                                        cx.notify();
                                    }
                                })),
                        ),
                ))
            })
    }
}
