//! MCP access to the settings document. A write merges a patch into the
//! settings the app would save and applies each changed section to the live
//! window, the way its own controls would.

use std::collections::{BTreeMap, BTreeSet};

use gpui::{App, Context, Window};
use serde_json::{Map, Value, json};

use super::{
    DesktopSettings, Player, mcp_state, output::OutputSettings, source_list::InstanceSettings,
};

/// General settings a write applies.
const GENERAL: [&str; 10] = [
    "logging",
    "language",
    "regional_format",
    "orientation",
    "always_on_top",
    "allow_window_resize",
    "throttle_background_fps",
    "error_display",
    "per_integration_device_range",
    "updates",
];

/// Source settings a write applies. A source must be disconnected.
const SOURCES: [&str; 12] = [
    "ofs",
    "fapland",
    "ive_source",
    "vlc",
    "mpc",
    "whirligig",
    "deovr",
    "heresphere",
    "emby",
    "jellyfin",
    "plex",
    "source_instances",
];

/// Output settings a write applies by rebuilding the output. An output must
/// be disconnected, unless the write removes it.
const OUTPUTS: [&str; 11] = [
    "serial",
    "serial_instances",
    "udp",
    "tcp",
    "websocket",
    "pipe",
    "network_instances",
    "recording",
    "recording_instances",
    "buttplug",
    "buttplug_instances",
];

fn writable(key: &str) -> bool {
    GENERAL.contains(&key) || SOURCES.contains(&key) || OUTPUTS.contains(&key)
}

pub(crate) fn read(pointer: Option<&str>, cx: &App) -> Result<Value, String> {
    let player = mcp_state::player(cx)?;
    let document = serde_json::to_value(player.read(cx).saved_settings(cx))
        .map_err(|error| error.to_string())?;
    let managed = cx.has_global::<crate::ManagedSettings>();
    Ok(match pointer.filter(|pointer| !pointer.is_empty()) {
        Some(pointer) => json!({
            "settings": document
                .pointer(pointer)
                .ok_or_else(|| format!("No setting at {pointer}"))?,
            "managed": managed,
        }),
        None => json!({
            "settings": document,
            "managed": managed,
            "writable": GENERAL.iter().chain(&SOURCES).chain(&OUTPUTS).collect::<Vec<_>>(),
        }),
    })
}

pub(crate) fn write(patch: Value, cx: &mut App) -> Result<Value, String> {
    let player = mcp_state::player(cx)?;
    let window = player.read(cx).main_window;
    window
        .update(cx, |_, window, cx| {
            player.update(cx, |player, cx| player.write_settings(&patch, window, cx))
        })
        .map_err(|error| error.to_string())?
}

impl Player {
    fn write_settings(
        &mut self,
        patch: &Value,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Value, String> {
        if !patch.is_object() {
            return Err("The patch must be a JSON object".into());
        }
        let current =
            serde_json::to_value(self.saved_settings(cx)).map_err(|error| error.to_string())?;
        let mut requested = current.clone();
        merge(&mut requested, patch);
        let target: DesktopSettings = serde_json::from_value(requested)
            .map_err(|error| format!("Invalid settings: {error}"))?;
        target
            .validate()
            .map_err(|error| format!("Invalid settings: {error}"))?;
        // Compare both sides as deserialized, so normalization alone is no change.
        let current: DesktopSettings =
            serde_json::from_value(current).map_err(|error| error.to_string())?;
        let before = serde_json::to_value(&current).map_err(|error| error.to_string())?;
        let requested = serde_json::to_value(&target).map_err(|error| error.to_string())?;
        let changed = changed_keys(&before, &requested);
        let unsupported: Vec<_> = changed.iter().filter(|key| !writable(key)).collect();
        if !unsupported.is_empty() {
            return Err(format!(
                "MCP cannot change {} yet. Use the application controls through ui_input.",
                unsupported
                    .iter()
                    .map(|key| key.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
        let sources = source_changes(current.clone(), target.clone());
        let outputs = output_changes(current, target.clone());
        for (id, settings) in &sources {
            if let Some(reason) = self.source_settings_locked(*id) {
                return Err(reason);
            }
            if settings
                .as_ref()
                .is_some_and(|settings| settings.invalid_endpoint(*id))
            {
                return Err(format!("Invalid endpoint for source {}", id.key()));
            }
        }
        for (id, settings) in &outputs {
            if settings.as_ref().is_some_and(OutputSettings::visible)
                && let Some(reason) = self.output_settings_locked(*id)
            {
                return Err(reason);
            }
        }
        if changed.contains("always_on_top") && !self.window_stacking.supported() {
            return Err("This desktop cannot keep the window on top".into());
        }
        let reported = self.errors.history().map(|(id, _)| *id).max();
        let mut errors = self.apply_general(&target, &changed, window, cx);
        for (id, settings) in sources {
            self.configure_source(id, settings, window, cx);
        }
        for (id, settings) in outputs {
            self.configure_output(id, settings, window, cx);
        }
        cx.notify();
        let effective =
            serde_json::to_value(self.saved_settings(cx)).map_err(|error| error.to_string())?;
        let mut not_applied = Vec::new();
        for key in &changed {
            differences(
                &requested[key],
                &effective[key],
                format!("/{}", escape(key)),
                &mut not_applied,
            );
        }
        errors.extend(
            self.errors
                .history()
                .filter(|(id, _)| reported.is_none_or(|reported| *id > reported))
                .map(|(_, message)| message.to_string()),
        );
        Ok(json!({
            "changed": changed,
            "not_applied": not_applied,
            "errors": errors,
        }))
    }

    /// Applies the changed general settings as the Settings window would.
    /// Returns the errors of settings the desktop refused.
    fn apply_general(
        &mut self,
        settings: &DesktopSettings,
        changed: &BTreeSet<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<String> {
        let mut errors = Vec::new();
        for key in changed.iter().map(String::as_str) {
            match key {
                "logging" => {
                    self.logging = settings.logging;
                    self.logging.apply();
                }
                "language" | "regional_format" => {
                    crate::i18n::apply(settings.language.clone(), settings.regional_format.clone());
                    window.refresh();
                    cx.refresh_windows();
                }
                "orientation" => self.orientation = settings.orientation,
                "always_on_top" => {
                    if let Err(error) = self.window_stacking.set(settings.always_on_top) {
                        errors.push(error);
                    }
                }
                "allow_window_resize" => {
                    self.window_resize.enabled = settings.allow_window_resize;
                    if !self.window_resize.enabled {
                        self.window_resize.height = None;
                    }
                    self.fitted_size = None;
                }
                "throttle_background_fps" => {
                    self.throttle_background_fps = settings.throttle_background_fps;
                    window.set_inactive_frame_interval(
                        self.throttle_background_fps
                            .then_some(std::time::Duration::from_micros(33_333)),
                    );
                }
                "error_display" => self.errors.mode = settings.error_display,
                "per_integration_device_range" => self.set_per_integration_device_range(
                    settings.per_integration_device_range,
                    window,
                    cx,
                ),
                "updates" => self.updates = settings.updates.clone(),
                _ => {}
            }
        }
        errors
    }
}

/// Merges an RFC 7386 JSON merge patch into `target`: objects merge, `null`
/// removes a member and any other value replaces it.
fn merge(target: &mut Value, patch: &Value) {
    let Value::Object(patch) = patch else {
        target.clone_from(patch);
        return;
    };
    if !target.is_object() {
        *target = Value::Object(Map::new());
    }
    if let Value::Object(target) = target {
        for (key, value) in patch {
            if value.is_null() {
                target.remove(key);
            } else {
                merge(target.entry(key.clone()).or_insert(Value::Null), value);
            }
        }
    }
}

/// Top-level settings whose values differ.
fn changed_keys(before: &Value, after: &Value) -> BTreeSet<String> {
    let (Some(before), Some(after)) = (before.as_object(), after.as_object()) else {
        return BTreeSet::new();
    };
    before
        .keys()
        .chain(after.keys())
        .filter(|key| before.get(*key) != after.get(*key))
        .cloned()
        .collect()
}

/// JSON pointers below `path` where `effective` differs from `requested`.
fn differences(requested: &Value, effective: &Value, path: String, found: &mut Vec<String>) {
    match (requested, effective) {
        (Value::Object(requested), Value::Object(effective)) => {
            let keys: BTreeSet<_> = requested.keys().chain(effective.keys()).collect();
            for key in keys {
                differences(
                    requested.get(key).unwrap_or(&Value::Null),
                    effective.get(key).unwrap_or(&Value::Null),
                    format!("{path}/{}", escape(key)),
                    found,
                );
            }
        }
        _ if requested != effective => found.push(path),
        _ => {}
    }
}

/// A JSON pointer reference token for `key`.
fn escape(key: &str) -> String {
    key.replace('~', "~0").replace('/', "~1")
}

/// Sources whose settings differ, with their new settings. `None` removes an
/// added source.
fn source_changes(
    mut before: DesktopSettings,
    mut after: DesktopSettings,
) -> Vec<(super::SourceId, Option<InstanceSettings>)> {
    let before: BTreeMap<_, _> = InstanceSettings::take_from(&mut before)
        .into_iter()
        .map(|(id, settings)| (id, settings.to_value()))
        .collect();
    let after: BTreeMap<_, _> = InstanceSettings::take_from(&mut after)
        .into_iter()
        .collect();
    let removed: Vec<_> = before
        .keys()
        .filter(|id| !after.contains_key(id))
        .map(|&id| (id, None))
        .collect();
    after
        .into_iter()
        .filter(|(id, settings)| before.get(id) != Some(&settings.to_value()))
        .map(|(id, settings)| (id, Some(settings)))
        .chain(removed)
        .collect()
}

/// Outputs whose settings differ, with their new settings. `None` removes an
/// added output.
fn output_changes(
    mut before: DesktopSettings,
    mut after: DesktopSettings,
) -> Vec<(super::settings::OutputId, Option<OutputSettings>)> {
    let before: BTreeMap<_, _> = OutputSettings::take_from(&mut before)
        .into_iter()
        .map(|(id, settings)| (id, settings.to_value()))
        .collect();
    let after: BTreeMap<_, _> = OutputSettings::take_from(&mut after).into_iter().collect();
    let removed: Vec<_> = before
        .keys()
        .filter(|id| !after.contains_key(id))
        .map(|&id| (id, None))
        .collect();
    after
        .into_iter()
        .filter(|(id, settings)| before.get(id) != Some(&settings.to_value()))
        .map(|(id, settings)| (id, Some(settings)))
        .chain(removed)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merge_patch_follows_rfc_7386() {
        let mut target = json!({"a": "b", "c": {"d": "e", "f": "g"}, "h": [1]});
        merge(
            &mut target,
            &json!({"a": "z", "c": {"f": null, "x": 1}, "h": {"i": true}}),
        );
        assert_eq!(
            target,
            json!({"a": "z", "c": {"d": "e", "x": 1}, "h": {"i": true}})
        );
    }

    #[test]
    fn differences_name_each_unapplied_leaf() {
        let mut found = Vec::new();
        differences(
            &json!({"endpoint": "a", "nested": {"x/y": 1, "same": 2}}),
            &json!({"endpoint": "b", "nested": {"x/y": 3, "same": 2}}),
            "/vlc".into(),
            &mut found,
        );
        assert_eq!(found, ["/vlc/endpoint", "/vlc/nested/x~1y"]);
    }

    #[test]
    fn changed_keys_compare_top_level_members() {
        let changed = changed_keys(
            &json!({"serial": {"baud_rate": 115200}, "udp": {}}),
            &json!({"serial": {"baud_rate": 9600}, "udp": {}, "tcp": {}}),
        );
        assert_eq!(changed.into_iter().collect::<Vec<_>>(), ["serial", "tcp"]);
    }

    #[test]
    fn every_writable_key_is_a_setting() -> serde_json::Result<()> {
        let document = serde_json::to_value(DesktopSettings::default())?;
        for key in [&GENERAL[..], &SOURCES, &OUTPUTS].concat() {
            assert!(
                key.ends_with("_instances") || document.get(key).is_some(),
                "{key} is not a saved setting"
            );
        }
        Ok(())
    }
}
