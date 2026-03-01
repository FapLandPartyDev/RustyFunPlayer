use rfp_adapters::plugin_host::ShortcutGestureKind;

use super::*;

#[cfg(test)]
#[test]
fn media_server_shortcuts_register_the_original_button_actions() {
    for (source, key, select, refresh) in [
        ("Emby", "ApiKey::Set", "Device::SetByName", "RefreshDevices"),
        (
            "Jellyfin",
            "ApiKey::Set",
            "Device::SetByName",
            "RefreshDevices",
        ),
        (
            "Plex",
            "PlexToken::Set",
            "Client::SetByName",
            "RefreshClients",
        ),
    ] {
        for suffix in ["ServerBaseUri::Set", key, select, refresh] {
            let name = format!("{source}::{suffix}");
            let info = &catalog()[&name].1;
            assert!(info.accepts(ShortcutGestureKind::Empty));
            assert!(!info.accepts(ShortcutGestureKind::Axis));
            assert!(info.setting.is_none());
        }
        assert!(server_key_label(&format!("{source}::{key}")).is_some());
        assert!(text_setting(&format!("{source}::{key}")).is_none());
    }
}

#[test]
fn common_motion_provider_shortcuts_register_each_native_gesture_type() -> Result<(), &'static str>
{
    for provider in ["Custom Curve", "Looping Script", "Pattern", "Random"] {
        for parameter in ["Speed", "Minimum", "Maximum"] {
            for operation in ["Set", "Offset", "Drive"] {
                let name = format!("MotionProvider::{provider}::{parameter}::{operation}");
                let (_, info) = catalog()
                    .get(name.as_str())
                    .ok_or("missing provider action")?;
                let drive = operation == "Drive";
                assert_eq!(info.accepts(ShortcutGestureKind::Axis), drive);
                assert_eq!(axis_setting(&name), drive);
                assert_eq!(axis_number_setting(&name), !drive);
                assert!(rejects_numeric_value(&name));
                if !drive {
                    let setting = info.setting.as_ref().ok_or("missing number field")?;
                    assert_eq!(setting.interval, 0.01);
                    assert_eq!(setting.format.as_deref(), Some("{0:P0}"));
                    assert_eq!(
                        setting.default_value,
                        if parameter == "Speed" && operation == "Set" {
                            0.01
                        } else {
                            0.0
                        }
                    );
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
#[test]
fn numeric_axis_default_is_coerced_to_the_original_minimum() -> Result<(), &'static str> {
    let setting = |name| {
        catalog()
            .get(name)
            .and_then(|(_, info)| info.setting.as_ref())
            .ok_or("missing numeric axis setting")
    };
    assert_eq!(setting("Axis::ScriptScale::Set")?.default_value, 0.01);
    assert_eq!(setting("Axis::ScriptScale::Offset")?.default_value, 0.0);
    Ok(())
}
