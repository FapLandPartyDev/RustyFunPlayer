//! Original 1.32.1 Input and Theme records.

use serde::Deserialize;
use serde_json::Value;

use crate::app::{
    shortcuts::{ShortcutSettings, gamepad, mouse},
    theme::{Contrast, ThemeSettings},
};

#[derive(Deserialize)]
#[serde(transparent)]
pub(super) struct LegacyInput(Value);

impl LegacyInput {
    pub(super) fn apply(self, settings: &mut ShortcutSettings) {
        let raw = &self.0["RawInput"];
        let defaults = mouse::Preferences::default();
        let zone = |key: &str, default| {
            raw[key]
                .as_u64()
                .and_then(|value| u32::try_from(value).ok())
                .filter(|value| mouse::Preferences::ZONE_RANGE.contains(value))
                .unwrap_or(default)
        };
        settings.mouse = mouse::Preferences {
            width: zone("VirtualMouseWidth", defaults.width),
            height: zone("VirtualMouseHeight", defaults.height),
            wheel_width: zone("VirtualWheelWidth", defaults.wheel_width),
            wheel_height: zone("VirtualWheelHeight", defaults.wheel_height),
            update_rate: raw["MaximumMouseAxisUpdateRate"]
                .as_u64()
                .and_then(|value| u16::try_from(value).ok())
                .filter(|value| mouse::Preferences::RATE_RANGE.contains(value))
                .unwrap_or(defaults.update_rate),
            ..defaults
        };

        let xinput = &self.0["XInput"];
        let defaults = gamepad::Preferences::default();
        let dead_zone = |key: &str, default| {
            xinput[key]
                .as_f64()
                .filter(|value| gamepad::Preferences::DEAD_ZONE_RANGE.contains(value))
                .unwrap_or(default)
        };
        settings.gamepad = gamepad::Preferences {
            right_dead_zone: dead_zone("RightThumbDeadZone", defaults.right_dead_zone),
            left_dead_zone: dead_zone("LeftThumbDeadZone", defaults.left_dead_zone),
            trigger_dead_zone: dead_zone("TriggerDeadZone", defaults.trigger_dead_zone),
            ..defaults
        };
    }
}

#[derive(Deserialize)]
#[serde(transparent)]
pub(super) struct LegacyTheme(Value);

impl LegacyTheme {
    pub(super) fn into_native(self) -> ThemeSettings {
        let defaults = ThemeSettings::default();
        let range = ThemeSettings::CONTRAST_RATIO_RANGE;
        let ratio_range = f64::from(*range.start())..=f64::from(*range.end());
        ThemeSettings {
            primary: self.0["PrimaryColor"]
                .as_str()
                .and_then(opaque_rgb)
                .unwrap_or(defaults.primary),
            dark: self.0["IsDarkTheme"].as_bool().unwrap_or(defaults.dark),
            adjust_colors: self.0["EnableColorAdjustment"]
                .as_bool()
                .unwrap_or(defaults.adjust_colors),
            contrast: match self.0["Contrast"].as_str() {
                Some("Low") => Contrast::Low,
                Some("High") => Contrast::High,
                Some("Medium") => Contrast::Medium,
                _ => defaults.contrast,
            },
            contrast_ratio: self.0["ContrastRatio"]
                .as_f64()
                .filter(|value| ratio_range.contains(value))
                .map_or(defaults.contrast_ratio, |value| value as f32),
        }
    }
}

fn opaque_rgb(color: &str) -> Option<u32> {
    let hex = color.strip_prefix('#')?;
    if !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    // WPF saves ARGB. The native palette has an opaque RGB accent.
    let rgb = match hex.len() {
        6 => hex,
        8 if hex[..2].eq_ignore_ascii_case("ff") => &hex[2..],
        _ => return None,
    };
    u32::from_str_radix(rgb, 16).ok()
}

#[cfg(test)]
mod tests {
    use std::{fs, io};

    use rfp_adapters::storage::SettingsFile;
    use serde_json::json;

    use super::*;
    use crate::app::settings::DesktopSettings;

    use super::super::{LEGACY_FILE, tests::archives};

    #[test]
    fn original_saved_config_round_trips_preferences_and_keeps_its_archive() -> io::Result<()> {
        let profile = include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../reference/windows-1.32.1/native-initial/saved-config.json"
        ));
        let directory = tempfile::tempdir()?;
        let legacy = directory.path().join(LEGACY_FILE);
        let storage = SettingsFile::new(directory.path().join("settings.json"));
        fs::write(&legacy, profile)?;

        for _ in 0..2 {
            let settings = DesktopSettings::load(&storage)?;
            assert_eq!(settings.shortcuts.mouse, mouse::Preferences::default());
            assert_eq!(settings.shortcuts.gamepad, gamepad::Preferences::default());
            assert_eq!(settings.theme, ThemeSettings::default());
        }
        let backups = archives(&storage)?;
        assert_eq!(backups.len(), 1);
        assert!(fs::read(&backups[0])? == profile);
        assert!(fs::read(&legacy)? == profile);
        Ok(())
    }

    #[test]
    fn original_preferences_reopen_with_nondefault_values() -> io::Result<()> {
        let directory = tempfile::tempdir()?;
        let legacy = directory.path().join(LEGACY_FILE);
        let storage = SettingsFile::new(directory.path().join("settings.json"));
        let source = br##"{
            "ConfigVersion": 44,
            "Input": {
                "RawInput": {
                    "VirtualMouseWidth": 2147483647, "VirtualMouseHeight": 720,
                    "VirtualWheelWidth": 1, "VirtualWheelHeight": 60,
                    "MaximumMouseAxisUpdateRate": 1000, "logging": true
                },
                "XInput": {
                    "RightThumbDeadZone": 0, "LeftThumbDeadZone": 0.321,
                    "TriggerDeadZone": 1, "logging": true
                },
                "UnknownProcessor": {"ApiKey": "archive-only"}
            },
            "Theme": {
                "PrimaryColor": "#ff185B8A", "IsDarkTheme": true,
                "EnableColorAdjustment": true, "Contrast": "High", "ContrastRatio": 20,
                "ApiKey": "archive-only"
            }
        }"##;
        fs::write(&legacy, source)?;

        for _ in 0..2 {
            let settings = DesktopSettings::load(&storage)?;
            assert_eq!(
                settings.shortcuts.mouse,
                mouse::Preferences {
                    width: i32::MAX as u32,
                    height: 720,
                    wheel_width: 1,
                    wheel_height: 60,
                    update_rate: 1000,
                    logging: false,
                },
            );
            assert_eq!(
                settings.shortcuts.gamepad,
                gamepad::Preferences {
                    right_dead_zone: 0.0,
                    left_dead_zone: 0.321,
                    trigger_dead_zone: 1.0,
                    logging: false,
                },
            );
            assert_eq!(
                settings.theme,
                ThemeSettings {
                    primary: 0x185b8a,
                    dark: true,
                    adjust_colors: true,
                    contrast: Contrast::High,
                    contrast_ratio: 20.0,
                },
            );
        }
        assert!(!fs::read_to_string(storage.path())?.contains("archive-only"));
        let backups = archives(&storage)?;
        assert_eq!(backups.len(), 1);
        assert!(fs::read(&backups[0])? == source);
        assert!(fs::read(&legacy)? == source);
        Ok(())
    }

    #[test]
    fn unusable_values_keep_native_defaults_without_discarding_valid_preferences() -> io::Result<()>
    {
        let mut shortcuts = ShortcutSettings::default();
        LegacyInput(json!({
            "RawInput": {
                "VirtualMouseWidth": 2147483648_u32, "VirtualMouseHeight": -5,
                "VirtualWheelWidth": 2.5, "VirtualWheelHeight": 45,
                "MaximumMouseAxisUpdateRate": 29,
            },
            "XInput": {
                "RightThumbDeadZone": "NaN", "LeftThumbDeadZone": 1.0001,
                "TriggerDeadZone": 0.15,
            },
        }))
        .apply(&mut shortcuts);
        assert_eq!(
            shortcuts.mouse,
            mouse::Preferences {
                wheel_height: 45,
                ..Default::default()
            },
        );
        assert_eq!(
            shortcuts.gamepad,
            gamepad::Preferences {
                trigger_dead_zone: 0.15,
                ..Default::default()
            },
        );
        shortcuts.mouse.validate()?;
        shortcuts.gamepad.validate()?;

        let theme = LegacyTheme(json!({
            "PrimaryColor": "#80123456", "Contrast": "Auto",
            "EnableColorAdjustment": "true", "IsDarkTheme": true,
            "ContrastRatio": 20.00000001,
        }))
        .into_native();
        assert_eq!(
            theme,
            ThemeSettings {
                dark: true,
                ..Default::default()
            }
        );

        for wrong_shape in [Value::Null, json!([]), json!(true), json!("x")] {
            let mut shortcuts = ShortcutSettings::default();
            LegacyInput(wrong_shape.clone()).apply(&mut shortcuts);
            assert_eq!(shortcuts.mouse, mouse::Preferences::default());
            assert_eq!(shortcuts.gamepad, gamepad::Preferences::default());
            assert_eq!(
                LegacyTheme(wrong_shape).into_native(),
                ThemeSettings::default()
            );
        }
        Ok(())
    }
}
