//! MCP snapshot of the source, playback, axis, output and error state the player shows.

use gpui::{App, Entity, Global, WeakEntity};
use serde_json::{Value, json};

use super::Player;

struct PlayerEntity(WeakEntity<Player>);
impl Global for PlayerEntity {}

pub(in crate::app) fn register(player: WeakEntity<Player>, cx: &mut App) {
    cx.set_global(PlayerEntity(player));
}

pub(in crate::app) fn player(cx: &App) -> Result<Entity<Player>, String> {
    cx.try_global::<PlayerEntity>()
        .and_then(|player| player.0.upgrade())
        .ok_or_else(|| "RustyFunPlayer player is unavailable".into())
}

pub(crate) fn snapshot(cx: &App) -> Result<Value, String> {
    Ok(player(cx)?.read(cx).mcp_state(cx))
}

fn finite(value: f64) -> Option<f64> {
    value.is_finite().then_some(value)
}

impl Player {
    fn mcp_state(&self, cx: &App) -> Value {
        let source = |id: super::SourceId| json!({"id": id.key(), "label": self.source_label(id)});
        let clock = self.playback.client().clock();
        let axes: Vec<_> = self
            .axes
            .iter()
            .map(|axis| {
                json!({
                    "axis": axis.label,
                    "name": axis.friendly_name,
                    "script": axis
                        .resource
                        .as_ref()
                        .and_then(|resource| resource.origin.name.as_ref())
                        .map(ToString::to_string),
                    "value": finite(axis.state.value),
                    "script_value": finite(axis.state.script_value),
                    "motion_provider": axis.settings.selected_motion_provider,
                    "link": axis.settings.link_axis.map(|axis| axis.to_string()),
                    "syncing": axis.state.sync_time > 0.0,
                })
            })
            .collect();
        let errors: Vec<_> = self
            .errors
            .history()
            .map(|(id, message)| json!({"id": id, "message": message}))
            .collect();
        json!({
            "source": {
                "selected": source(self.selected_source),
                "current": self.current_source.map(source),
                "connection": self.connection.label(),
                "listed": self.source_tabs.iter().map(|&id| source(id)).collect::<Vec<_>>(),
            },
            "playback": {
                "media": self.media.path.as_deref(),
                "playing": clock.playing,
                "position": finite(clock.position),
                "duration": finite(clock.duration),
                "speed": clock.speed,
                "global_offset": clock.global_offset,
            },
            "axes": axes,
            "outputs": self.fapland_state(cx).outputs,
            "errors": errors,
        })
    }
}
