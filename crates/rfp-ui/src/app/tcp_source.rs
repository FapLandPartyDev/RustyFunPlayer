//! Shared endpoint card and connection lifecycle for remote players.

use gpui::{App, Context, IntoElement, Subscription, Window, div, prelude::*, px};
use rfp_adapters::sources::{deovr, media::MediaEvents, mpc, whirligig};

use crate::i18n::tr;

use super::{
    Player, SourceSession,
    settings::{SourceId, TcpSourceSettings},
    source::EndpointFields,
    task_result,
};

#[derive(Clone, Copy, Debug)]
pub(super) enum TcpSource {
    Mpc,
    Whirligig,
    /// DeoVR or HereSphere, which share one protocol.
    Vr(deovr::Player),
}

impl TcpSource {
    fn default_endpoint(self) -> &'static str {
        match self {
            Self::Mpc => mpc::DEFAULT_ENDPOINT,
            Self::Whirligig => whirligig::DEFAULT_ENDPOINT,
            Self::Vr(_) => deovr::DEFAULT_ENDPOINT,
        }
    }

    pub(super) fn normalize(self, endpoint: &str) -> Option<String> {
        match self {
            Self::Mpc => mpc::normalize_endpoint(endpoint).ok(),
            Self::Whirligig => whirligig::normalize_endpoint(endpoint).ok(),
            Self::Vr(_) => deovr::normalize_endpoint(endpoint).ok(),
        }
    }

    async fn connect(
        self,
        endpoint: &str,
        automatic: bool,
    ) -> Result<(SourceSession, MediaEvents), String> {
        match self {
            Self::Mpc => mpc::MpcSession::connect(endpoint, automatic)
                .await
                .map(|(session, events)| (SourceSession::Mpc(session), events))
                .map_err(|error| error.to_string()),
            Self::Whirligig => whirligig::WhirligigSession::connect(endpoint, automatic)
                .await
                .map(|(session, events)| (SourceSession::Whirligig(session), events))
                .map_err(|error| error.to_string()),
            Self::Vr(player) => deovr::DeoVrSession::connect(player, endpoint, automatic)
                .await
                .map(|(session, events)| (SourceSession::DeoVr(session), events))
                .map_err(|error| error.to_string()),
        }
    }
}

#[derive(Debug)]
pub(super) struct TcpSourcePanel {
    pub settings: TcpSourceSettings,
    source: TcpSource,
    address: EndpointFields,
}

impl TcpSourcePanel {
    pub fn new(
        source: TcpSource,
        mut settings: TcpSourceSettings,
        window: &mut Window,
        cx: &mut Context<Player>,
    ) -> Self {
        settings.endpoint = source
            .normalize(&settings.endpoint)
            .unwrap_or_else(|| source.default_endpoint().into());
        Self {
            source,
            address: EndpointFields::new(&settings.endpoint, window, cx),
            settings,
        }
    }

    pub fn subscribe(&self, cx: &mut Context<Player>) -> [Subscription; 2] {
        [&self.address.host, &self.address.port]
            .map(|input| super::source::redraw_endpoint(input, cx))
    }

    pub fn endpoint(&self, cx: &App) -> Option<String> {
        self.source.normalize(&self.address.authority(cx)?)
    }

    pub fn set_endpoint(&self, endpoint: &str, window: &mut Window, cx: &mut Context<Player>) {
        self.address.set(endpoint, window, cx);
    }

    pub fn saved_settings(&self, cx: &App) -> TcpSourceSettings {
        let mut settings = self.settings.clone();
        if let Some(endpoint) = self.endpoint(cx) {
            settings.endpoint = endpoint;
        }
        settings
    }

    pub fn controls(&self, disabled: bool, window: &Window, cx: &App) -> impl IntoElement {
        let name = match self.source {
            TcpSource::Mpc => "MPC",
            TcpSource::Whirligig => "Whirligig",
            TcpSource::Vr(deovr::Player::DeoVr) => "DeoVR",
            TcpSource::Vr(deovr::Player::HereSphere) => "HereSphere",
        };
        let tr = tr();
        let labels = [
            tr.msg_source_endpoint_host(name),
            tr.msg_source_endpoint_port(name),
        ];
        div()
            .flex()
            .items_center()
            .gap(px(10.0))
            .h(px(66.0))
            .px(px(20.0))
            .child(crate::app::widgets::field_label(
                tr.msg_source_endpoint_label(),
                cx,
            ))
            .child(
                self.address
                    .render(labels, self.endpoint(cx).is_some(), disabled, window, cx),
            )
    }
}

impl Player {
    pub(super) fn tcp_panel(&self, id: SourceId) -> Option<&TcpSourcePanel> {
        self.tcp_sources.get(&id)
    }

    pub(super) fn connect_tcp_source(
        &mut self,
        id: SourceId,
        generation: u64,
        automatic: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let panel = self.tcp_panel(id);
        let endpoint = panel.and_then(|panel| panel.endpoint(cx));
        let source = panel.map_or(TcpSource::Mpc, |panel| panel.source);
        let invalid = tr().msg_source_invalid_endpoint();
        let address = endpoint.clone();
        let task = self
            .runtime
            .spawn(async move { source.connect(&endpoint.ok_or(invalid)?, automatic).await });
        cx.spawn_in(window, async move |this, cx| {
            let result = task_result(task.await);
            let _ = Self::update_desktop(&this, cx, |this, window, cx| {
                if result.is_ok() && this.generation == generation {
                    this.web_connected = address;
                }
                this.finish_network_connection(result, generation, automatic, window, cx);
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use rfp_adapters::sources::media::MediaEvent;
    use tokio::{net::TcpListener, time::timeout};

    use super::*;

    #[tokio::test]
    async fn whirligig_reset_is_a_quiet_disconnect() -> Result<(), Box<dyn std::error::Error>> {
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let endpoint = listener.local_addr()?.to_string();
        let (session, mut events) = TcpSource::Whirligig.connect(&endpoint, false).await?;
        let (peer, _) = listener.accept().await?;
        // A zero linger close sends a reset instead of a graceful EOF.
        peer.set_zero_linger()?;
        drop(peer);
        let deadline = Duration::from_secs(3);
        assert_eq!(
            timeout(deadline, events.recv()).await?,
            Some(MediaEvent::Reset)
        );
        assert_eq!(timeout(deadline, events.recv()).await?, None);
        let shutdown = session.shutdown().await;
        assert!(matches!(shutdown, Ok(None)), "{shutdown:?}");
        Ok(())
    }
}
