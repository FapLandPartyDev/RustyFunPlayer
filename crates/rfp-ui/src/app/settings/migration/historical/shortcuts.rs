use std::collections::BTreeMap;

use super::{NetworkIds, Object, array, edit_number, endpoint_uri, object, percent};
use serde_json::{Value, json};

pub(super) fn normalize(profile: &mut Object, version: u32, network: &NetworkIds) {
    if version < 27 {
        // Two competing shortcut sections do not establish which bindings ran.
        let old = profile.remove("Shortcuts");
        let new = profile.remove("Shortcut");
        let (Some(Value::Object(mut old)), None) = (old, new) else {
            return;
        };
        if let Some(records) = old.remove("Bindings")
            && !old.contains_key("Shortcuts")
        {
            profile.insert("Shortcut".into(), json!({"Shortcuts": records}));
        }
    }

    let Some(records) =
        object(profile, "Shortcut").and_then(|container| array(container, "Shortcuts"))
    else {
        return;
    };
    for record in records.iter_mut().filter_map(Value::as_object_mut) {
        if version < 27 {
            lift_binding(record);
        }
        if version < 42
            && let Some(kind) = record.get_mut("$type")
            && kind.as_str()
                == Some("MultiFunPlayer.Shortcut.ButtonLongPressShortcut, MultiFunPlayer")
        {
            *kind = json!("MultiFunPlayer.Shortcut.ButtonHoldShortcut, MultiFunPlayer");
        }
        if let Some(actions) = array(record, "Actions") {
            if version < 6 {
                actions.retain(|action| {
                    action.get("Descriptor").and_then(Value::as_str)
                        != Some("Axis::SmartLimitEnabled::Toggle")
                });
            }
            for action in actions.iter_mut().filter_map(Value::as_object_mut) {
                normalize_action(action, version, network);
            }
        }
    }
    if version < 27 {
        resolve_targets(records);
    }
}

fn lift_binding(record: &mut Object) {
    // The old bindings had no explicit type. Avoid interpreting records
    // whose extra fields could override the inferred trigger or its timing.
    let class = if record.keys().all(|name| {
        matches!(
            name.as_str(),
            "Gesture" | "Actions" | "Enabled" | "Name" | "HandleRepeating"
        )
    }) {
        let gesture_type = record
            .get("Gesture")
            .and_then(|gesture| gesture.get("$type"))
            .and_then(Value::as_str)
            .and_then(|name| name.strip_prefix("MultiFunPlayer.Input."))
            .and_then(|name| name.strip_suffix(", MultiFunPlayer"));
        match gesture_type {
            Some(
                "RawInput.KeyboardGestureDescriptor"
                | "RawInput.MouseButtonGestureDescriptor"
                | "TCode.TCodeButtonGestureDescriptor"
                | "XInput.GamepadButtonGestureDescriptor",
            ) => Some("ButtonReleaseShortcut"),
            Some(
                "RawInput.MouseAxisGestureDescriptor"
                | "TCode.TCodeAxisGestureDescriptor"
                | "XInput.GamepadAxisGestureDescriptor",
            ) if !record.contains_key("HandleRepeating") => Some("AxisDriveShortcut"),
            _ => None,
        }
    } else {
        None
    };
    // Keep rejected rows in place. The typed importer uses their names to
    // detect surviving actions that would otherwise address the wrong row.
    record.insert(
        "$type".into(),
        class.map_or(Value::Null, |name| {
            json!(format!("MultiFunPlayer.Shortcut.{name}, MultiFunPlayer"))
        }),
    );
}

fn normalize_action(action: &mut Object, version: u32, network: &NetworkIds) {
    if version < 19 {
        let descriptor = action.remove("Descriptor");
        if !action.contains_key("Name")
            && let Some(descriptor) = descriptor
        {
            action.insert("Name".into(), descriptor);
        } else {
            action.insert("Name".into(), Value::Null);
        }
    }
    if action.len() != 2 {
        return;
    }
    let Some(mut name) = action
        .get("Name")
        .and_then(Value::as_str)
        .map(str::to_owned)
    else {
        return;
    };
    if version < 4
        && let Some((target @ ("Buttplug.io" | "Network" | "Pipe" | "Serial"), command)) =
            name.split_once("::")
    {
        name = format!("{target}/0::{command}");
    }
    if version < 11
        && let Some((target, command)) = name.split_once("::")
        && target.starts_with("Network/")
    {
        let Some(Some(destination)) = network.get(target) else {
            action.insert("Name".into(), Value::Null);
            return;
        };
        name = format!("{destination}::{command}");
    }
    if version < 5 {
        rename_prefix(&mut name, "Video::", "Media::");
    }
    if version < 6 && name == "Axis::SmartLimitEnabled::Set" {
        name = "Axis::SmartLimitInputAxis::Set".into();
        if let Some(setting) = array(action, "Settings").and_then(|args| args.get_mut(1)) {
            let enabled = setting
                .as_object()
                .filter(|value| value.len() == 2 && is_primitive(value, "System.Boolean"))
                .and_then(|value| value.get("Value"))
                .and_then(Value::as_bool);
            *setting = enabled.map_or(Value::Null, |enabled| {
                json!({
                    "$type": "MultiFunPlayer.Common.DeviceAxis, MultiFunPlayer",
                    "Value": enabled.then_some("L0")
                })
            });
        }
    }
    if version < 7 {
        rename_prefix(&mut name, "Axis::Inverted::", "Axis::InvertScript::");
    }
    if version < 15 {
        rename_prefix(&mut name, "Axis::Bypass::", "Axis::Bypass::All::");
    }
    if version < 24
        && let Some((
            server @ ("Emby" | "Jellyfin" | "Plex"),
            "Endpoint::Set" | "ServerBaseUri::Set",
        )) = name.split_once("::")
    {
        name = format!("{server}::ServerBaseUri::Set");
        if let Some([setting]) = array(action, "Settings").map(Vec::as_mut_slice)
            && let Some(setting) = setting.as_object_mut()
            && setting.len() == 2
            && is_primitive(setting, "System.String")
            && let Some(value) = setting.get_mut("Value")
        {
            *value = endpoint_uri(value);
        }
    }
    if version < 34 {
        rename_prefix(
            &mut name,
            "Axis::SpeedLimitSecondsPerStroke::",
            "Axis::SpeedLimitSecondsPerUnit::",
        );
    }
    if version < 44 {
        rename_prefix(&mut name, "Axis::InvertValue::", "Axis::InvertScript::");
    }

    let range =
        version < 35 && (name.starts_with("Axis::Range::") || name.contains("::Axis::Range::"));
    let percentage = version < 36 && percent_action(&name);
    if (version < 12 || range || percentage)
        && let Some(settings) = array(action, "Settings")
    {
        for setting in settings.iter_mut().filter_map(Value::as_object_mut) {
            if setting.len() != 2 {
                continue;
            }
            if (version < 12 && is_primitive(setting, "System.Single"))
                || (range && is_primitive(setting, "System.Int32"))
            {
                setting.insert(
                    "$type".into(),
                    json!("System.Double, System.Private.CoreLib"),
                );
            }
            if (range || percentage) && is_primitive(setting, "System.Double") {
                edit_number(setting, "Value", percent);
            }
        }
    }
    action.insert("Name".into(), json!(name));
}

fn rename_prefix(name: &mut String, old: &str, new: &str) {
    if let Some(suffix) = name.strip_prefix(old) {
        *name = format!("{new}{suffix}");
    }
}

fn is_primitive(setting: &Object, class: &str) -> bool {
    matches!(
        setting.get("$type").and_then(Value::as_str).and_then(|value| value.split_once(", ")),
        Some((name, "System.Private.CoreLib" | "mscorlib")) if name == class
    )
}

fn percent_action(name: &str) -> bool {
    let Some((property, "Offset" | "Set")) = name.rsplit_once("::") else {
        return false;
    };
    matches!(
        property,
        "Axis::ScriptScale"
            | "Axis::MotionProviderBlend"
            | "Media::Speed"
            | "Media::Position::Percent"
    ) || matches!(
        property
            .strip_prefix("MotionProvider::")
            .and_then(|rest| rest.split_once("::")),
        Some((_, "Speed" | "Minimum" | "Maximum"))
    )
}

fn resolve_targets(records: &mut [Value]) {
    let mut gestures = BTreeMap::new();
    let mut names = BTreeMap::new();
    for (index, record) in records.iter().enumerate() {
        if let Some(gesture) = record.get("Gesture").filter(|value| value.is_object()) {
            gestures
                .entry(gesture.to_string())
                .and_modify(|entry| *entry = None)
                .or_insert(Some(index));
        }
        if let Some(name) = record.get("Name").and_then(Value::as_str) {
            *names.entry(name.to_owned()).or_insert(0) += 1;
        }
    }
    let mut counter = 0;
    for index in 0..records.len() {
        let Some(mut actions) = records[index]
            .as_object_mut()
            .and_then(|record| record.remove("Actions"))
        else {
            continue;
        };
        if let Some(actions) = actions.as_array_mut() {
            for action in actions.iter_mut().filter_map(Value::as_object_mut) {
                if !matches!(
                    action.get("Name").and_then(Value::as_str),
                    Some("Shortcut::Enabled::Set" | "Shortcut::Enabled::Toggle")
                ) {
                    continue;
                }
                if let Some(setting) =
                    array(action, "Settings").and_then(|settings| settings.first_mut())
                {
                    let name = gestures
                        .get(&setting.to_string())
                        .copied()
                        .flatten()
                        .and_then(|target| {
                            target_name(&mut records[target], &mut names, &mut counter)
                        });
                    // Leave an invalid argument instead of importing a partial
                    // action sequence when no single target can be recovered.
                    *setting = name.map_or(Value::Null, |name| {
                        json!({
                            "$type": "System.String, System.Private.CoreLib", "Value": name
                        })
                    });
                }
            }
        }
        records[index]["Actions"] = actions;
    }
}

fn target_name(
    record: &mut Value,
    names: &mut BTreeMap<String, usize>,
    counter: &mut usize,
) -> Option<String> {
    if let Some(saved) = record.get("Name") {
        let name = saved.as_str()?;
        return (!name.is_empty() && names.get(name) == Some(&1)).then(|| name.to_owned());
    }
    loop {
        let name = format!("migrated{counter}");
        *counter += 1;
        if !names.contains_key(&name) {
            names.insert(name.clone(), 1);
            record["Name"] = json!(name);
            return Some(name);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn normalize_bindings(profile: &mut Value) {
        let Some(profile) = profile.as_object_mut() else {
            panic!("fixture must be an object");
        };
        super::normalize(profile, 26, &NetworkIds::new());
    }

    #[test]
    fn legacy_shortcut_references_require_one_gesture_and_one_name() {
        let target = json!({
            "$type": "MultiFunPlayer.Input.RawInput.MouseButtonGestureDescriptor, MultiFunPlayer",
            "Button": "Left"
        });
        let duplicate = json!({
            "$type": "MultiFunPlayer.Input.RawInput.MouseButtonGestureDescriptor, MultiFunPlayer",
            "Button": "Middle"
        });
        let mut profile = json!({
            "Shortcuts": {"Bindings": [
                {"Gesture": target, "Name": "migrated0", "Enabled": false},
                {"Gesture": duplicate},
                {"Gesture": duplicate},
                {"Gesture": target, "Actions": [
                    {"Name": "Shortcut::Enabled::Toggle", "Settings": [duplicate]},
                    {"Name": "Shortcut::Enabled::Toggle", "Settings": [target]}
                ]}
            ]}
        });
        normalize_bindings(&mut profile);
        let records = &profile["Shortcut"]["Shortcuts"];
        assert_eq!(records[0]["Enabled"], false);
        assert_eq!(
            records[0]["$type"],
            "MultiFunPlayer.Shortcut.ButtonReleaseShortcut, MultiFunPlayer"
        );
        assert!(records[3]["Actions"][0]["Settings"][0].is_null());
        assert!(records[3]["Actions"][1]["Settings"][0].is_null());

        let mut profile = json!({
            "Shortcuts": {"Bindings": [
                {"Gesture": target},
                {"Gesture": duplicate, "Name": "migrated0", "Actions": [
                    {"Name": "Shortcut::Enabled::Toggle", "Settings": [target]}
                ]}
            ]}
        });
        normalize_bindings(&mut profile);
        let records = &profile["Shortcut"]["Shortcuts"];
        assert_eq!(records[0]["Name"], "migrated1");
        assert_eq!(
            records[1]["Actions"][0]["Settings"][0],
            json!({
                "$type": "System.String, System.Private.CoreLib", "Value": "migrated1"
            })
        );
    }

    #[test]
    fn conflicting_and_nonportable_shortcut_shapes_are_not_lifted() {
        let bindings = json!([{
            "Gesture": {
                "$type": "MultiFunPlayer.Input.TCode.TCodeButtonGestureDescriptor, MultiFunPlayer",
                "Button": "Toggle"
            },
            "PressOnly": true,
            "Actions": [{"Name": "Media::PlayPause::Toggle", "Settings": []}]
        }]);
        let mut profile = json!({"Shortcuts": {"Bindings": bindings}});
        normalize_bindings(&mut profile);
        assert!(profile["Shortcut"]["Shortcuts"][0]["$type"].is_null());

        let mut profile = json!({
            "Shortcuts": {"Bindings": bindings},
            "Shortcut": {"Shortcuts": []}
        });
        normalize_bindings(&mut profile);
        assert!(profile.get("Shortcut").is_none());
        assert!(profile.get("Shortcuts").is_none());
    }
}
