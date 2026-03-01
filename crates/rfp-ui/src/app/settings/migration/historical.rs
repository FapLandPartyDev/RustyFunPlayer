//! Portable portions of the original numbered settings migrations. Work on a
//! copy of the JSON so the original file can be archived byte for byte.

use rfp_adapters::sources::media::legacy_tcp_endpoint;
use rfp_core::{device, text::ordinal};
use serde_json::{Map, Value, json};

mod shortcuts;

pub(super) const FINAL_VERSION: u32 = 44;
type Object = Map<String, Value>;

pub(super) fn normalize(profile: &mut Value, version: u32) {
    let Some(profile) = profile.as_object_mut() else {
        return;
    };
    if version < 5 {
        rename(profile, "VideoSource", "MediaSource");
    }
    if let Some(sources) = object(profile, "MediaSource") {
        normalize_sources(sources, version);
    }
    if let Some(script) = object(profile, "Script") {
        normalize_script(script, version);
    }
    let network = object(profile, "OutputTarget")
        .map(|outputs| normalize_outputs(outputs, version))
        .unwrap_or_default();
    shortcuts::normalize(profile, version, &network);
    if version < 9 {
        add_early_device_presets(profile);
    }
    if let Some(devices) = array(profile, "Devices") {
        for device in devices.iter_mut().filter_map(Value::as_object_mut) {
            normalize_device(device, version);
        }
    }
    if version < 32 {
        merge_equivalent_selected_device(profile);
    }
    if let Some(providers) = object(profile, "MotionProvider") {
        for axis in providers.values_mut().filter_map(Value::as_array_mut) {
            for provider in axis.iter_mut().filter_map(Value::as_object_mut) {
                if version < 21 {
                    rename_class(
                        provider,
                        "MultiFunPlayer.MotionProvider.ViewModels.",
                        &[
                            "CustomCurveMotionProvider",
                            "LoopingScriptMotionProvider",
                            "PatternMotionProvider",
                            "RandomMotionProvider",
                        ],
                    );
                }
                if version < 36 {
                    for key in ["Minimum", "Maximum"] {
                        edit_number(provider, key, percent);
                    }
                }
            }
        }
    }
}

fn object<'a>(parent: &'a mut Object, key: &str) -> Option<&'a mut Object> {
    parent.get_mut(key)?.as_object_mut()
}

fn array<'a>(parent: &'a mut Object, key: &str) -> Option<&'a mut Vec<Value>> {
    parent.get_mut(key)?.as_array_mut()
}

fn rename(parent: &mut Object, old: &str, new: &str) {
    if let Some(value) = parent.remove(old) {
        parent.entry(new).or_insert(value);
    }
}

fn rename_class(record: &mut Object, namespace: &str, supported: &[&str]) {
    if let Some(value) = record.get_mut("$type")
        && let Some(class) = value
            .as_str()
            .and_then(|value| value.strip_prefix(namespace))
            .and_then(|value| value.strip_suffix("ViewModel, MultiFunPlayer"))
        && supported.contains(&class)
    {
        *value = json!(format!("{namespace}{class}, MultiFunPlayer"));
    }
}

fn edit_number(record: &mut Object, key: &str, edit: impl FnOnce(f64) -> f64) {
    if let Some(value) = record.get_mut(key)
        && let Some(number) = value.as_f64()
    {
        *value = json!(edit(number));
    }
}

fn percent(number: f64) -> f64 {
    number / 100.0
}

fn endpoint_uri(value: &Value) -> Value {
    match value.as_str().and_then(legacy_tcp_endpoint) {
        Some(endpoint) => json!(format!("http://{endpoint}")),
        None => Value::Null,
    }
}

fn endpoint(record: &mut Object, old: &str) {
    if let Some(value) = record.remove(old) {
        record
            .entry("ServerBaseUri")
            .or_insert_with(|| endpoint_uri(&value));
    }
}

fn normalize_sources(sources: &mut Object, version: u32) {
    if version < 10 {
        sources.entry("Items").or_insert_with(|| {
            json!([
                "DeoVR",
                "HereSphere",
                "Internal",
                "MPC-HC",
                "MPV",
                "Whirligig"
            ])
        });
    }
    if version < 24 {
        for name in ["Emby", "Jellyfin", "Plex"] {
            if let Some(server) = object(sources, name) {
                endpoint(server, "ServerEndpoint");
            }
        }
    }
    if version < 33
        && let Some(saved) = object(sources, "MPV").and_then(|mpv| mpv.get_mut("AutoStartEnabled"))
        && saved.is_boolean()
    {
        *saved = Value::Bool(true);
    }
}

fn normalize_script(script: &mut Object, version: u32) {
    const MODIFIERS: &str = "MultiFunPlayer.MediaSource.MediaResource.Modifier.ViewModels.";
    if version < 5 {
        rename(script, "VideoPathModifiers", "MediaPathModifiers");
        rename(script, "VideoContentVisible", "MediaContentVisible");
        if let Some(sync) = object(script, "SyncSettings") {
            rename(sync, "SyncOnVideoFileChanged", "SyncOnMediaFileChanged");
            rename(sync, "SyncOnVideoPlayPause", "SyncOnMediaPlayPause");
        }
    }
    if version < 21
        && let Some(modifiers) = array(script, "MediaPathModifiers")
    {
        for modifier in modifiers.iter_mut().filter_map(Value::as_object_mut) {
            if version < 5
                && let Some(value) = modifier.get_mut("$type")
                && let Some(suffix) = value
                    .as_str()
                    .and_then(|value| value.strip_prefix("MultiFunPlayer.VideoSource."))
            {
                *value = json!(format!("MultiFunPlayer.MediaSource.{suffix}"));
            }
            rename_class(modifier, MODIFIERS, &["FindReplaceMediaPathModifier"]);
        }
    }
    if let Some(axes) = object(script, "AxisSettings") {
        for axis in axes.values_mut().filter_map(Value::as_object_mut) {
            normalize_axis(axis, version);
        }
    }
    if version < 26 {
        rename(script, "HeatmapShowStrokeLength", "HeatmapShowRange");
    }
    if version < 37 {
        edit_number(script, "AutoSkipToScriptStartOffset", |value| {
            if value > 0.0 { -value } else { 0.0 }
        });
    }
    if version < 22
        && let Some(libraries) = script.remove("ScriptLibraries")
    {
        // The typed decoder already accepts this location. Move it only when
        // the repository containers have the expected shape.
        let local = script
            .entry("Repositories")
            .or_insert_with(|| json!({}))
            .as_object_mut()
            .and_then(|repositories| {
                repositories
                    .entry("Local")
                    .or_insert_with(|| json!({}))
                    .as_object_mut()
            });
        if let Some(local) = local {
            local.entry("ScriptLibraries").or_insert(libraries);
        } else {
            script.insert("ScriptLibraries".into(), libraries);
        }
    }
    if let Some(repositories) = object(script, "Repositories") {
        normalize_repositories(repositories, version);
    }
}

fn normalize_axis(axis: &mut Object, version: u32) {
    if version < 6 {
        axis.entry("SmartLimitPoints")
            .or_insert_with(|| json!(["25,100", "90,0"]));
        if let Some(enabled) = axis.get("SmartLimitEnabled").and_then(Value::as_bool) {
            axis.entry("SmartLimitInputAxis")
                .or_insert_with(|| if enabled { json!("L0") } else { Value::Null });
        }
    }
    if version < 7 {
        // The intermediate v18 name is reversed by v44.
        rename(axis, "Inverted", "InvertScript");
        rename(axis, "Scale", "ScriptScale");
    }
    if version < 15
        && let Some(bypass) = axis.get("Bypass").and_then(Value::as_bool)
    {
        for key in ["BypassScript", "BypassMotionProvider", "BypassTransition"] {
            axis.entry(key).or_insert(Value::Bool(bypass));
        }
    }
    if version < 34
        && let Some(seconds) = axis.remove("MaximumSecondsPerStroke")
    {
        let speed = match seconds.as_f64() {
            Some(0.0) => json!("Infinity"),
            Some(seconds) if seconds.recip() == f64::INFINITY => json!("Infinity"),
            Some(seconds) => json!(seconds.recip()),
            None if matches!(seconds.as_str(), Some("Infinity" | "-Infinity")) => json!(0.0),
            None => Value::Null,
        };
        axis.entry("SpeedLimitUnitsPerSecond").or_insert(speed);
    }
    if version < 36 {
        for key in ["MotionProviderBlend", "ScriptScale"] {
            edit_number(axis, key, percent);
        }
    }
    if version < 44 {
        rename(axis, "InvertValue", "InvertScript");
    }
}

fn normalize_repositories(repositories: &mut Object, version: u32) {
    if version < 23
        && let Some(local) = object(repositories, "Local")
    {
        local.insert("Enabled".into(), Value::Bool(true));
    }
    if let Some(stash) = object(repositories, "Stash") {
        if version < 24 {
            endpoint(stash, "Endpoint");
        }
        if version < 39 {
            rename(stash, "VideoMatchType", "LocalMatchType");
            rename(stash, "ScriptMatchAxis", "DmsMatchAxis");
            if let Some(mode) = stash.get_mut("LocalMatchType") {
                *mode = json!("MatchToCurrentFile");
            }
        }
    }
    if let Some(xbvr) = object(repositories, "XBVR") {
        if version < 24 {
            endpoint(xbvr, "Endpoint");
        }
        if version < 38 {
            rename(xbvr, "VideoMatchType", "LocalMatchType");
            rename(xbvr, "ScriptMatchType", "DmsMatchType");
            if let Some(mode) = xbvr.get_mut("LocalMatchType") {
                *mode = json!("MatchToCurrentFile");
            }
            if let Some(mode) = xbvr.get_mut("DmsMatchType")
                && mode.as_str() != Some("MatchSelectedOnly")
            {
                *mode = json!("MatchAllUseFirst");
            }
        }
    }
}

fn add_early_device_presets(profile: &mut Object) {
    let presets = device::presets();
    let selected = profile
        .get("SelectedDevice")
        .and_then(Value::as_str)
        .filter(|name| !name.trim().is_empty())
        .unwrap_or("TCode-0.3")
        .to_owned();
    let preset = presets
        .iter()
        .find(|preset| {
            preset.name.as_deref().is_some_and(|name| {
                ordinal::equals_utf16(name.encode_utf16(), selected.encode_utf16())
            })
        })
        .unwrap_or(&presets[1]);
    let Some(name) = &preset.name else {
        return;
    };
    let Ok(mut migrated) = preset.clone_as(Some(format!("{name} (migrated)"))) else {
        return;
    };
    for axis in migrated.axes.iter_mut().flatten().flatten() {
        axis.enabled = true;
    }
    profile.insert("SelectedDevice".into(), json!(selected));
    profile.entry("Devices").or_insert_with(|| json!(presets));
    if let Some(devices) = array(profile, "Devices") {
        devices.push(json!(migrated));
    }
}

fn merge_equivalent_selected_device(profile: &mut Object) {
    let Some(selected) = profile
        .get("SelectedDevice")
        .and_then(Value::as_str)
        .map(str::to_owned)
    else {
        return;
    };
    let Some(devices) = array(profile, "Devices") else {
        return;
    };
    let Some(custom_index) = devices.iter().position(|entry| {
        entry.get("IsDefault").and_then(Value::as_bool) == Some(false)
            && entry
                .get("Name")
                .and_then(Value::as_str)
                .is_some_and(|name| {
                    ordinal::equals_utf16(name.encode_utf16(), selected.encode_utf16())
                })
    }) else {
        return;
    };
    let custom = &devices[custom_index];
    let Some(enabled) = custom
        .get("Axes")
        .and_then(Value::as_array)
        .and_then(|axes| {
            axes.iter()
                .map(|axis| axis.get("Enabled")?.as_bool())
                .collect::<Option<Vec<_>>>()
        })
    else {
        return;
    };
    let signature = device_signature(custom);
    let Some(preset) = devices.iter_mut().find(|entry| {
        entry.get("IsDefault").and_then(Value::as_bool) == Some(true)
            && entry.get("Name").is_some_and(Value::is_string)
            && device_signature(entry) == signature
    }) else {
        return;
    };
    let next = preset["Name"].clone();
    if let Some(axes) = preset.get_mut("Axes").and_then(Value::as_array_mut) {
        for (axis, enabled) in axes.iter_mut().zip(enabled) {
            if let Some(axis) = axis.as_object_mut() {
                axis.insert("Enabled".into(), json!(enabled));
            }
        }
    }
    devices.remove(custom_index);
    profile.insert("SelectedDevice".into(), next);
}

fn device_signature(device: &Value) -> Value {
    let mut signature = device.clone();
    if let Some(device) = signature.as_object_mut() {
        device.remove("Name");
        device.remove("IsDefault");
        if let Some(axes) = array(device, "Axes") {
            for axis in axes.iter_mut().filter_map(Value::as_object_mut) {
                axis.remove("Enabled");
            }
        }
    }
    signature
}

fn normalize_device(device: &mut Object, version: u32) {
    if version < 13 {
        rename(device, "Default", "IsDefault");
    }
    if device.get("IsDefault").and_then(Value::as_bool) != Some(false) {
        return;
    }
    if let Some(axes) = array(device, "Axes") {
        for axis in axes.iter_mut().filter_map(Value::as_object_mut) {
            normalize_aliases(axis, version);
        }
    }
}

fn normalize_aliases(axis: &mut Object, version: u32) {
    let Some(name) = axis.get("Name").and_then(Value::as_str) else {
        return;
    };
    let stroke = name.eq_ignore_ascii_case("L0");
    let literal_stroke = name == "L0";
    let unnamed = axis.get("LoadUnnamedScript").and_then(Value::as_bool);
    let Some(aliases) = array(axis, "FunscriptNames") else {
        return;
    };
    if !aliases.iter().all(Value::is_string) {
        return;
    }
    if version < 30 && literal_stroke && !aliases.iter().any(|alias| alias == "raw") {
        aliases.push(json!("raw"));
    }
    if version < 31
        && let Some(unnamed) = unnamed
    {
        if stroke {
            let mut priority = Vec::new();
            for name in ["raw", "stroke", "L0", "up"] {
                let before = aliases.len();
                aliases.retain(|alias| {
                    !alias
                        .as_str()
                        .is_some_and(|alias| alias.eq_ignore_ascii_case(name))
                });
                if aliases.len() != before {
                    priority.push(json!(name));
                }
                if name == "raw" && unnamed {
                    priority.push(json!("*"));
                }
            }
            aliases.reverse();
            aliases.extend(priority);
        } else if unnamed {
            aliases.push(json!("*"));
        }
    }
    if version < 40
        && literal_stroke
        && let Some(raw) = aliases.iter().position(|alias| alias == "raw")
        && let Some(unnamed) = aliases.iter().position(|alias| alias == "*")
        && raw < unnamed
    {
        aliases.remove(raw);
    }
}

type NetworkIds = std::collections::BTreeMap<String, Option<String>>;

fn normalize_outputs(outputs: &mut Object, version: u32) -> NetworkIds {
    const NAMESPACE: &str = "MultiFunPlayer.OutputTarget.ViewModels.";
    const OLD_TARGETS: [(&str, &str); 4] = [
        ("Buttplug.io", "Buttplug"),
        ("Network", "Network"),
        ("Pipe", "Pipe"),
        ("Serial", "Serial"),
    ];
    if version < 3 && !outputs.contains_key("Items") {
        let mut items = Vec::new();
        for (name, class) in OLD_TARGETS {
            if let Some(Value::Object(mut target)) = outputs.remove(name)
                && !target.contains_key("$type")
                && !target.contains_key("$index")
            {
                target.insert(
                    "$type".into(),
                    json!(format!(
                        "{NAMESPACE}{class}OutputTargetViewModel, MultiFunPlayer"
                    )),
                );
                target.insert("$index".into(), json!(0));
                items.push(Value::Object(target));
            }
        }
        if !items.is_empty() {
            outputs.insert("Items".into(), Value::Array(items));
            if let Some(active) = outputs.get_mut("ActiveItem")
                && let Some(name) = active.as_str()
                && OLD_TARGETS.iter().any(|&(known, _)| name == known)
            {
                *active = json!(format!("{name}/0"));
            }
        }
    }
    let mut network = NetworkIds::new();
    if let Some(items) = array(outputs, "Items") {
        for target in items.iter_mut().filter_map(Value::as_object_mut) {
            if version < 11
                && target.get("$type").and_then(Value::as_str)
                    == Some(
                        "MultiFunPlayer.OutputTarget.ViewModels.NetworkOutputTargetViewModel, MultiFunPlayer",
                    )
                && let Some(index) = target.get("$index").and_then(Value::as_i64)
            {
                let id = format!("Network/{index}");
                let protocol = match target.get("Protocol").and_then(Value::as_str) {
                    Some("Tcp") => Some(("Tcp", "TCP")),
                    Some("Udp") => Some(("Udp", "UDP")),
                    _ => None,
                };
                let destination = protocol.map(|(_, label)| format!("{label}/{index}"));
                network
                    .entry(id)
                    .and_modify(|entry| *entry = None)
                    .or_insert(destination);
                if let Some((class, _)) = protocol {
                    target.insert(
                        "$type".into(),
                        json!(format!(
                            "{NAMESPACE}{class}OutputTargetViewModel, MultiFunPlayer"
                        )),
                    );
                    target.insert("SendDirtyValuesOnly".into(), Value::Bool(class == "Tcp"));
                }
            }
            if version < 14 {
                normalize_buttplug(target);
            }
            if version < 17
                && target.get("$type").and_then(Value::as_str)
                    == Some(
                        "MultiFunPlayer.OutputTarget.ViewModels.FileOutputTargetViewModel, MultiFunPlayer",
                    )
                && let Some(enabled) = target.get("EnabledAxes").and_then(Value::as_array).cloned()
                && enabled.iter().all(Value::is_string)
                && let Some(axes) = object(target, "AxisSettings")
            {
                for (name, axis) in axes {
                    if let Some(axis) = axis.as_object_mut() {
                        axis.insert(
                            "Enabled".into(),
                            Value::Bool(enabled.iter().any(|value| value == name.as_str())),
                        );
                    }
                }
            }
            if version < 21 {
                rename_class(
                    target,
                    NAMESPACE,
                    &[
                        "ButtplugOutputTarget",
                        "FileOutputTarget",
                        "PipeOutputTarget",
                        "SerialOutputTarget",
                        "TcpOutputTarget",
                        "TheHandyOutputTarget",
                        "UdpOutputTarget",
                        "WebSocketOutputTarget",
                    ],
                );
            }
            if version < 29 {
                nest_update_context(target);
            }
            if version < 35
                && let Some(axes) = object(target, "AxisSettings")
            {
                for axis in axes.values_mut().filter_map(Value::as_object_mut) {
                    for key in ["Minimum", "Maximum"] {
                        edit_number(axis, key, percent);
                    }
                }
            }
        }
    }
    if let Some(active) = outputs.get_mut("ActiveItem")
        && let Some(active_id) = active.as_str()
        && let Some(Some(destination)) = network.get(active_id)
    {
        *active = json!(destination);
    }
    network
}

fn normalize_buttplug(target: &mut Object) {
    if target.get("$type").and_then(Value::as_str)
        != Some(
            "MultiFunPlayer.OutputTarget.ViewModels.ButtplugOutputTargetViewModel, MultiFunPlayer",
        )
    {
        return;
    }
    if let Some(mappings) = array(target, "DeviceSettings") {
        for mapping in mappings.iter_mut().filter_map(Value::as_object_mut) {
            rename(mapping, "FeatureIndex", "ActuatorIndex");
            if let Some(message) = mapping.remove("MessageType") {
                let actuator = match message.as_str() {
                    Some("VibrateCmd") => "Vibrate",
                    Some("RotateCmd") => "Rotate",
                    Some("LinearCmd") => "Position",
                    _ => "Unknown",
                };
                mapping
                    .entry("ActuatorType")
                    .or_insert_with(|| json!(actuator));
            }
        }
    }
}

fn nest_update_context(target: &mut Object) {
    let Some(class) = target
        .get("$type")
        .and_then(Value::as_str)
        .and_then(|value| value.strip_prefix("MultiFunPlayer.OutputTarget.ViewModels."))
        .and_then(|value| value.strip_suffix("OutputTarget, MultiFunPlayer"))
    else {
        return;
    };
    let (name, keys): (_, &[_]) = match class {
        "Buttplug" => ("AsyncFixedUpdateContext", &["UpdateInterval"]),
        "File" => (
            "ThreadFixedUpdateContext",
            &["UpdateInterval", "UsePreciseSleep"],
        ),
        "Pipe" | "Serial" | "Tcp" | "Udp" => (
            "TCodeThreadFixedUpdateContext",
            &[
                "UpdateInterval",
                "UsePreciseSleep",
                "OffloadElapsedTime",
                "SendDirtyValuesOnly",
            ],
        ),
        "WebSocket" => (
            "TCodeAsyncFixedUpdateContext",
            &[
                "UpdateInterval",
                "OffloadElapsedTime",
                "SendDirtyValuesOnly",
            ],
        ),
        _ => return,
    };
    let timing: Object = keys
        .iter()
        .filter_map(|&key| Some((key.to_owned(), target.get(key)?.clone())))
        .collect();
    if timing.is_empty() {
        return;
    }
    if let Some(contexts) = target
        .entry("UpdateContextSettings")
        .or_insert_with(|| json!({}))
        .as_object_mut()
        && let Some(context) = contexts
            .entry(name)
            .or_insert_with(|| json!({}))
            .as_object_mut()
    {
        for (key, value) in timing {
            context.entry(key).or_insert(value);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_sections_and_unknown_output_types_do_not_create_settings() {
        let mut profile = json!({"ConfigVersion": 9, "Extension": {"Bindings": []}});
        let unchanged = profile.clone();
        normalize(&mut profile, 9);
        assert_eq!(profile, unchanged);

        let mut profile = json!({
            "OutputTarget": {
                "Items": [{
                    "$type": "MultiFunPlayer.OutputTarget.ViewModels.TcpOutputTargetViewModel, Plugin",
                    "$index": 0, "UpdateInterval": 16
                }]
            }
        });
        let unchanged = profile.clone();
        normalize(&mut profile, 20);
        assert_eq!(profile, unchanged);
    }

    #[test]
    fn old_output_motion_and_source_settings_reach_final_shapes() {
        let mut profile = json!({
            "ConfigVersion": 2,
            "VideoSource": {
                "ActiveItem": "MPC-HC",
                "Emby": {"ServerEndpoint": "InterNetwork/emby.example.test:8096"},
                "Plex": {"ServerEndpoint": "2001:db8::2:32400"},
                "MPV": {"AutoStartEnabled": false}
            },
            "OutputTarget": {
                "ActiveItem": "Network",
                "Network": {
                    "Protocol": "Tcp", "UpdateInterval": 25, "UsePreciseSleep": false,
                    "AxisSettings": {"L0": {"Minimum": 20, "Maximum": 80}}
                }
            },
            "Script": {
                "ScriptLibraries": [],
                "VideoContentVisible": true,
                "VideoPathModifiers": [{
                    "$type": "MultiFunPlayer.VideoSource.MediaResource.Modifier.ViewModels.FindReplaceMediaPathModifierViewModel, MultiFunPlayer",
                    "Find": "from", "Replace": "to"
                }],
                "SyncSettings": {"SyncOnVideoPlayPause": false},
                "HeatmapShowStrokeLength": false,
                "AutoSkipToScriptStartOffset": 2.0,
                "AxisSettings": {
                    "L0": {"Inverted": true, "Bypass": true, "Scale": 125, "MaximumSecondsPerStroke": 4},
                    "R0": {"SmartLimitEnabled": true, "MotionProviderBlend": 25, "MaximumSecondsPerStroke": 0}
                }
            },
            "Shortcuts": {"Bindings": [{
                "Gesture": {"$type": "MultiFunPlayer.Input.TCode.TCodeButtonGestureDescriptor, MultiFunPlayer", "Button": "Fixture"},
                "Actions": [
                    {"Descriptor": "Video::Speed::Set", "Settings": [
                        {"$type": "System.Single, System.Private.CoreLib", "Value": 125}
                    ]},
                    {"Descriptor": "Network::Axis::Range::Minimum::Set", "Settings": [
                        {"$type": "MultiFunPlayer.Common.DeviceAxis, MultiFunPlayer", "Value": "L0"},
                        {"$type": "System.Int32, System.Private.CoreLib", "Value": 25}
                    ]}
                ]
            }]},
            "MotionProvider": {"L0": [{
                "$type": "MultiFunPlayer.MotionProvider.ViewModels.PatternMotionProviderViewModel, MultiFunPlayer",
                "Minimum": 25, "Maximum": 75, "Speed": 3
            }]}
        });
        normalize(&mut profile, 2);
        assert_eq!(
            profile["MediaSource"]["Emby"]["ServerBaseUri"],
            "http://emby.example.test:8096"
        );
        assert_eq!(
            profile["MediaSource"]["Plex"]["ServerBaseUri"],
            "http://[2001:db8::2]:32400"
        );
        assert_eq!(profile["MediaSource"]["MPV"]["AutoStartEnabled"], true);
        assert_eq!(profile["OutputTarget"]["ActiveItem"], "TCP/0");
        let output = &profile["OutputTarget"]["Items"][0];
        assert_eq!(
            output["$type"],
            "MultiFunPlayer.OutputTarget.ViewModels.TcpOutputTarget, MultiFunPlayer"
        );
        assert_eq!(
            output["AxisSettings"]["L0"],
            json!({"Minimum": 0.2, "Maximum": 0.8})
        );
        assert_eq!(
            output["UpdateContextSettings"]["TCodeThreadFixedUpdateContext"],
            json!({
                "UpdateInterval": 25, "UsePreciseSleep": false, "SendDirtyValuesOnly": true
            })
        );
        let record = &profile["Shortcut"]["Shortcuts"][0];
        assert_eq!(
            record["$type"],
            "MultiFunPlayer.Shortcut.ButtonReleaseShortcut, MultiFunPlayer"
        );
        assert_eq!(
            record["Actions"][0],
            json!({
                "Name": "Media::Speed::Set",
                "Settings": [{"$type": "System.Double, System.Private.CoreLib", "Value": 1.25}]
            })
        );
        assert_eq!(
            record["Actions"][1]["Name"],
            "TCP/0::Axis::Range::Minimum::Set"
        );
        assert_eq!(
            record["Actions"][1]["Settings"][1],
            json!({
                "$type": "System.Double, System.Private.CoreLib", "Value": 0.25
            })
        );
        let script = &profile["Script"];
        assert_eq!(
            script["Repositories"]["Local"],
            json!({"Enabled": true, "ScriptLibraries": []})
        );
        assert_eq!(script["MediaContentVisible"], true);
        assert_eq!(
            script["MediaPathModifiers"][0]["$type"],
            "MultiFunPlayer.MediaSource.MediaResource.Modifier.ViewModels.FindReplaceMediaPathModifier, MultiFunPlayer"
        );
        assert_eq!(
            script["SyncSettings"],
            json!({"SyncOnMediaPlayPause": false})
        );
        assert_eq!(script["HeatmapShowRange"], false);
        assert_eq!(script["AutoSkipToScriptStartOffset"], -2.0);
        let axes = &script["AxisSettings"];
        for flag in [
            "InvertScript",
            "BypassScript",
            "BypassMotionProvider",
            "BypassTransition",
        ] {
            assert_eq!(axes["L0"][flag], true);
        }
        assert_eq!(axes["L0"]["ScriptScale"], 1.25);
        assert_eq!(axes["L0"]["SpeedLimitUnitsPerSecond"], 0.25);
        assert_eq!(axes["R0"]["SmartLimitInputAxis"], "L0");
        assert_eq!(axes["R0"]["SmartLimitPoints"], json!(["25,100", "90,0"]));
        assert_eq!(axes["R0"]["MotionProviderBlend"], 0.25);
        assert_eq!(axes["R0"]["SpeedLimitUnitsPerSecond"], "Infinity");
        assert_eq!(
            profile["MotionProvider"]["L0"][0],
            json!({
                "$type": "MultiFunPlayer.MotionProvider.ViewModels.PatternMotionProvider, MultiFunPlayer",
                "Minimum": 0.25, "Maximum": 0.75, "Speed": 3
            })
        );
    }

    #[test]
    fn early_device_profile_keeps_selected_preset_and_adds_all_axis_clone() {
        let mut profile = json!({"ConfigVersion": 8, "SelectedDevice": "tcode-0.2"});
        normalize(&mut profile, 8);
        assert_eq!(profile["SelectedDevice"], "tcode-0.2");
        let Some(devices) = profile["Devices"].as_array() else {
            panic!("normalized device list must be an array");
        };
        assert_eq!(devices.len(), 3);
        assert_eq!(devices[2]["Name"], "TCode-0.2 (migrated)");
        assert_eq!(devices[2]["OutputPrecision"], 3);
        assert_eq!(devices[2]["Axes"][0]["FunscriptNames"][4], "raw");
        let Some(axes) = devices[2]["Axes"].as_array() else {
            panic!("migrated device must have axes");
        };
        assert!(axes.iter().all(|axis| axis["Enabled"] == true));
        assert_eq!(devices[0]["Axes"][6]["Enabled"], false);
    }

    #[test]
    fn preset_equivalent_selected_device_transfers_only_enabled_axes() {
        let [preset, _] = device::presets();
        let mut custom = json!(preset);
        custom["Name"] = json!("Selected copy");
        custom["IsDefault"] = json!(false);
        custom["Axes"][6]["Enabled"] = json!(true);
        let mut differs = custom.clone();
        differs["Name"] = json!("Another custom");
        differs["Axes"][6]["DefaultValue"] = json!(0.4);
        let mut profile = json!({
            "ConfigVersion": 31,
            "SelectedDevice": "selected COPY",
            "Devices": [preset, custom, differs],
        });

        let mut keep = profile.clone();
        keep["SelectedDevice"] = json!("Another custom");
        normalize(&mut keep, 31);
        assert_eq!(
            keep,
            json!({
                "ConfigVersion": 31, "SelectedDevice": "Another custom", "Devices": [preset, custom, differs]
            })
        );

        normalize(&mut profile, 31);
        assert_eq!(profile["SelectedDevice"], "TCode-0.2");
        assert_eq!(profile["Devices"][0]["Axes"][6]["Enabled"], true);
        assert_eq!(profile["Devices"][0]["Axes"][6]["DefaultValue"], 0.0);
        assert_eq!(profile["Devices"][1], differs);
        assert!(profile["Devices"].get(2).is_none());
    }

    #[test]
    fn a_late_profile_only_gets_still_pending_migrations() {
        let mut profile = json!({
            "ConfigVersion": 40,
            "Script": {"AxisSettings": {"L0": {"ScriptScale": 1.25, "InvertValue": true}}},
            "Shortcut": {"Shortcuts": [{
                "$type": "MultiFunPlayer.Shortcut.ButtonLongPressShortcut, MultiFunPlayer",
                "Actions": [{"Name": "Axis::InvertValue::Toggle", "Settings": []}]
            }]}
        });
        normalize(&mut profile, 40);
        let axis = &profile["Script"]["AxisSettings"]["L0"];
        assert_eq!(axis, &json!({"ScriptScale": 1.25, "InvertScript": true}));
        let shortcut = &profile["Shortcut"]["Shortcuts"][0];
        assert_eq!(
            shortcut["$type"],
            "MultiFunPlayer.Shortcut.ButtonHoldShortcut, MultiFunPlayer"
        );
        assert_eq!(shortcut["Actions"][0]["Name"], "Axis::InvertScript::Toggle");
    }
}
