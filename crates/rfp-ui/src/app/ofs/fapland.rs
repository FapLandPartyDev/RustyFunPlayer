//! The `ofs-ws-extended` OFS extension: share output, axis and playback state
//! with the peer and accept its travel range edits.

use std::time::{Duration, Instant};

use gpui::{App, Context, Window};
use rfp_adapters::sources::ofs::{
    OfsClient,
    native::{
        AxisState, Dialect, NativePeer, NativeState, OutputAxisState, OutputState, OutputStatus,
        PlaybackState, RangeRequest,
    },
};

use super::super::{
    Connection, Player, SourceSession,
    output::RangeAdjustment,
    settings::{OutputId, OutputKind},
};

const POLL: Duration = Duration::from_millis(250);
/// The advancing position alone is refreshed at this interval.
const POSITION_REFRESH: Duration = Duration::from_secs(1);

pub(in crate::app) fn output_key(id: OutputId) -> String {
    let kind = match id.kind {
        OutputKind::Serial => "serial",
        OutputKind::Udp => "udp",
        OutputKind::File => "file",
        OutputKind::Tcp => "tcp",
        OutputKind::WebSocket => "websocket",
        OutputKind::Pipe => "pipe",
        OutputKind::Buttplug => "buttplug",
        OutputKind::Handy => "handy",
    };
    format!("{kind}:{}", id.index)
}

fn finite(value: f64) -> Option<f64> {
    value.is_finite().then_some(value)
}

impl Player {
    /// The native peer of the connected OFS or FapLand source, if it answered
    /// the hello.
    pub(in crate::app) fn fapland_peer(&self) -> Option<&NativePeer> {
        let id = self.current_source.filter(|id| id.kind.ofs())?;
        (self.connection == Connection::Connected)
            .then(|| self.ofs.get(&id)?.peer.as_ref())
            .flatten()
    }

    pub(super) fn begin_fapland_session(
        &mut self,
        peer: NativePeer,
        generation: u64,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let Some(panel) = self.current_source.and_then(|id| self.ofs.get_mut(&id)) else {
            return;
        };
        // A peer that answers both hellos stays one peer; its second answer
        // can only move it to the current names, which the client tracks.
        let first = match &mut panel.peer {
            Some(known) => {
                if peer.dialect == Dialect::Current {
                    known.dialect = Dialect::Current;
                }
                false
            }
            None => {
                panel.peer = Some(peer);
                true
            }
        };
        cx.notify();
        let Some(SourceSession::Ofs(session)) = &self.session else {
            return;
        };
        if first {
            self.share_fapland_state(session.client(), generation, window, cx);
        }
    }

    fn share_fapland_state(
        &self,
        client: OfsClient,
        generation: u64,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let timer = cx.background_executor().clone();
        cx.spawn_in(window, async move |this, cx| {
            let mut sent: Option<(NativeState, Instant)> = None;
            loop {
                let state = this.update(cx, |this, cx| {
                    (this.generation == generation).then(|| this.fapland_state(cx))
                });
                let Ok(Some(state)) = state else {
                    return;
                };
                let due = sent.as_ref().is_none_or(|(last, at)| {
                    !last.same_except_position(&state) || at.elapsed() >= POSITION_REFRESH
                });
                if due {
                    // The write itself reports a closed socket to the reader.
                    if client.queue_state(&state).is_err() {
                        return;
                    }
                    sent = Some((state, Instant::now()));
                }
                timer.timer(POLL).await;
            }
        })
        .detach();
    }

    pub(in crate::app) fn fapland_state(&self, cx: &App) -> NativeState {
        let axes: Vec<_> = self.playback.axes().iter().map(|(axis, _)| *axis).collect();
        let outputs = self
            .output_order
            .iter()
            .filter_map(|&id| {
                let output = self.output_entry(id)?;
                let summary = self.output_summary(id, cx);
                let error = self.output_failure(id).map(|error| error.to_string());
                let status = match summary.connection {
                    Connection::Connected => OutputStatus::Connected,
                    Connection::Connecting => OutputStatus::Connecting,
                    Connection::Disconnecting => OutputStatus::Disconnecting,
                    Connection::Disconnected if error.is_some() => OutputStatus::Failed,
                    Connection::Disconnected => OutputStatus::Disconnected,
                };
                Some(OutputState {
                    id: output_key(id),
                    kind: summary.label.into(),
                    detail: summary.detail.map(|detail| detail.to_string()),
                    status,
                    error,
                    rate: summary.rate,
                    axes: axes
                        .iter()
                        .filter_map(|&axis| {
                            let range = output.axis_limits(axis)?;
                            Some(OutputAxisState {
                                axis,
                                enabled: range.enabled,
                                minimum: range.minimum,
                                maximum: range.maximum,
                            })
                        })
                        .collect(),
                })
            })
            .collect();
        let axes = self
            .axes
            .iter()
            .map(|axis| AxisState {
                axis: axis.id,
                name: if axis.friendly_name.is_empty() {
                    axis.label.to_string()
                } else {
                    axis.friendly_name.to_string()
                },
                script: axis
                    .resource
                    .as_ref()
                    .and_then(|resource| resource.origin.name.as_ref())
                    .map(ToString::to_string),
                motion_provider: axis.settings.selected_motion_provider.clone(),
                link: axis.settings.link_axis,
                syncing: axis.state.sync_time > 0.0,
            })
            .collect();
        let clock = self.playback.client().clock();
        NativeState {
            outputs,
            axes,
            playback: PlaybackState {
                media: self.media.path.as_deref().map(|path| {
                    std::path::Path::new(path)
                        .file_name()
                        .map_or_else(|| path.to_owned(), |name| name.to_string_lossy().into())
                }),
                playing: clock.playing,
                position: finite(clock.position),
                duration: finite(clock.duration),
                speed: clock.speed,
            },
        }
    }

    pub(super) fn apply_fapland_range(
        &mut self,
        request: RangeRequest,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(id) = self
            .output_order
            .iter()
            .copied()
            .find(|&id| output_key(id) == request.output)
        else {
            return;
        };
        let Some(current) = self.output_axis_limits(id, request.axis) else {
            return;
        };
        // Each bound is clamped against the other. Move the upper bound first
        // when the new range starts above the current one.
        let minimum = RangeAdjustment::minimum(request.minimum);
        let maximum = RangeAdjustment::maximum(request.maximum);
        let order = if request.minimum >= current.maximum {
            [maximum, minimum]
        } else {
            [minimum, maximum]
        };
        for adjustment in order {
            self.set_output_range(id, request.axis, adjustment, window, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_keys_name_the_kind_and_index() {
        assert_eq!(output_key(OutputId::serial(2)), "serial:2");
        assert_eq!(
            output_key(OutputId {
                kind: OutputKind::WebSocket,
                index: 0
            }),
            "websocket:0"
        );
    }
}
