//! Original 1.32.1 MotionProviderManager settings, applied after Script.

use std::path::{Path, PathBuf};

use rfp_core::{
    axis::AxisId,
    keyframes::Keyframe,
    math::Interpolation,
    playback::{
        AxisSettings,
        providers::{CustomCurve, PatternKind, ProviderConfiguration, ProviderEdit, ProviderKind},
    },
};
use serde::Deserialize;
use serde_json::Value;

use super::super::{DesktopSettings, MotionSettings};

/// MotionProviderManager saves an axis-to-list map of flattened TypedValue objects.
/// Keep unsupported records opaque so they remain eligible for the original backup.
#[derive(Deserialize)]
#[serde(transparent)]
pub(super) struct LegacyProviders(Value);

impl LegacyProviders {
    pub(super) fn apply(self, settings: &mut DesktopSettings) {
        let Some(saved) = self.0.as_object() else {
            return;
        };
        let (device, recovery) = settings.devices.active();
        if recovery {
            return;
        }
        let Ok(axes) = device.active_axes() else {
            return;
        };
        let has_stroke = axes.iter().any(|(id, _)| *id == AxisId::STROKE);
        for (id, definition) in axes {
            let Some(records) = saved.get(&id.to_string()).and_then(Value::as_array) else {
                continue;
            };
            for record in records {
                let Some(kind) = provider_kind(record) else {
                    continue;
                };
                let motion = settings.motion.entry(id).or_insert_with(|| {
                    MotionSettings::from(&AxisSettings::new(
                        id,
                        definition.default_value,
                        has_stroke,
                    ))
                });
                apply_record(motion, kind, record);
            }
        }
    }
}

fn provider_kind(record: &Value) -> Option<ProviderKind> {
    // The original saves the full class name plus the simple assembly name.
    let qualified = record["$type"].as_str()?;
    let (class, assembly) = qualified.split_once(',')?;
    if assembly.trim() != "MultiFunPlayer" {
        return None;
    }
    match class
        .trim()
        .strip_prefix("MultiFunPlayer.MotionProvider.ViewModels.")?
    {
        "CustomCurveMotionProvider" => Some(ProviderKind::CustomCurve),
        "LoopingScriptMotionProvider" => Some(ProviderKind::LoopingScript),
        "PatternMotionProvider" => Some(ProviderKind::Pattern),
        "RandomMotionProvider" => Some(ProviderKind::Random),
        _ => None,
    }
}

fn apply_record(motion: &mut MotionSettings, kind: ProviderKind, record: &Value) {
    let mut configuration = motion.provider_configuration.unwrap_or_default();
    if let Some(speed) = record["Speed"].as_f64() {
        apply_valid(&mut configuration, ProviderEdit::Speed(kind, speed));
    }
    // The two endpoints are independent; an inverted range is supported.
    for (key, is_minimum) in [("Minimum", true), ("Maximum", false)] {
        if let Some(value) = record[key].as_f64() {
            let range = configuration.settings(kind);
            let endpoints = if is_minimum {
                [value, range.maximum]
            } else {
                [range.minimum, value]
            };
            apply_valid(&mut configuration, ProviderEdit::Range(kind, endpoints));
        }
    }
    match kind {
        ProviderKind::CustomCurve => apply_curve(motion, &mut configuration, record),
        ProviderKind::LoopingScript => {
            if let Some(interpolation) = interpolation(&record["InterpolationType"]) {
                configuration.apply(ProviderEdit::ScriptInterpolation(interpolation));
            }
            match record.get("SourceFile") {
                Some(Value::Null) => motion.looping_motion_file = None,
                Some(Value::String(path)) => {
                    if let Some(path) = native_path(path) {
                        motion.looping_motion_file = Some(path);
                    }
                }
                _ => {}
            }
        }
        ProviderKind::Pattern => {
            if let Some(pattern) = enum_value(&record["Pattern"], PATTERNS)
                .or_else(|| enum_integer(&record["Pattern"]).map(PatternKind::Unknown))
            {
                configuration.apply(ProviderEdit::Pattern(pattern));
            }
        }
        ProviderKind::Random => {
            if let Some(octaves) = enum_integer(&record["Octaves"]) {
                apply_valid(&mut configuration, ProviderEdit::Octaves(octaves));
            }
            if let Some(persistence) = record["Persistence"].as_f64() {
                apply_valid(&mut configuration, ProviderEdit::Persistence(persistence));
            }
            if let Some(lacunarity) = record["Lacunarity"].as_f64() {
                apply_valid(&mut configuration, ProviderEdit::Lacunarity(lacunarity));
            }
        }
    }
    motion.provider_configuration = Some(configuration);
}

fn apply_valid(configuration: &mut ProviderConfiguration, edit: ProviderEdit) {
    // Use the same boundary as native provider edits and persistence.
    let mut candidate = *configuration;
    candidate.apply(edit);
    if candidate.valid() {
        *configuration = candidate;
    }
}

fn apply_curve(
    motion: &mut MotionSettings,
    configuration: &mut ProviderConfiguration,
    record: &Value,
) {
    if let Some(interpolation) = interpolation(&record["InterpolationType"]) {
        configuration.apply(ProviderEdit::CurveInterpolation(interpolation));
    }
    if let Some(looping) = record["IsLooping"].as_bool() {
        configuration.apply(ProviderEdit::CurveLooping(Some(looping)));
    }
    if let Some(sync) = record["SyncOnEnd"].as_bool() {
        configuration.apply(ProviderEdit::CurveSyncOnEnd(sync));
    }

    let points = record.get("Points").and_then(curve_points);
    if let Some(duration) = record["Duration"].as_f64() {
        let mut candidate = *configuration;
        candidate.apply(ProviderEdit::CurveDuration(duration));
        if candidate.valid()
            && (motion
                .curve_points
                .as_deref()
                .is_none_or(|points| CustomCurve::valid_points(points, duration))
                || points
                    .as_deref()
                    .is_some_and(|points| CustomCurve::valid_points(points, duration)))
        {
            *configuration = candidate;
        }
    }
    if let Some(points) = points
        .filter(|points| CustomCurve::valid_points(points, configuration.curve_shape.duration))
    {
        motion.curve_points = Some(points);
    }
}

fn curve_points(value: &Value) -> Option<Vec<Keyframe>> {
    if value.is_null() {
        // Both null and an empty collection disable the original curve. Native
        // persistence uses None to leave the generator's initial point in place.
        return Some(Vec::new());
    }
    // WPF PointConverter writes invariant "X,Y": seconds and a unit value.
    value
        .as_array()?
        .iter()
        .map(|value| {
            let (time, position) = value.as_str()?.split_once(',')?;
            Some(Keyframe::new(
                time.trim().parse().ok()?,
                position.trim().parse().ok()?,
            ))
        })
        .collect()
}

fn native_path(value: &str) -> Option<PathBuf> {
    let path = Path::new(value);
    // FileSystemInfoConverter saves FullName. Leave drive paths and UNC shares
    // in the original on Linux, and never use the working directory to resolve them.
    (path.is_absolute() && !value.contains('\0') && !(cfg!(unix) && value.starts_with("//")))
        .then(|| path.to_path_buf())
}

const PATTERNS: &[(&str, PatternKind)] = &[
    ("Triangle", PatternKind::Triangle),
    ("Sine", PatternKind::Sine),
    ("DoubleBounce", PatternKind::DoubleBounce),
    ("SharpBounce", PatternKind::SharpBounce),
    ("Saw", PatternKind::Saw),
    ("Square", PatternKind::Square),
];

fn interpolation(value: &Value) -> Option<Interpolation> {
    enum_value(
        value,
        &[
            ("Linear", Interpolation::Linear),
            ("Pchip", Interpolation::Pchip),
            ("Makima", Interpolation::Makima),
            ("Step", Interpolation::Step),
        ],
    )
}

fn enum_value<T: Copy>(value: &Value, choices: &[(&str, T)]) -> Option<T> {
    let entry = if let Some(name) = value.as_str() {
        choices
            .iter()
            .find(|(choice, _)| choice.eq_ignore_ascii_case(name))
    } else {
        let index = usize::try_from(enum_integer(value)?).ok()?;
        choices.get(index)
    };
    entry.map(|&(_, choice)| choice)
}

fn enum_integer(value: &Value) -> Option<i32> {
    i32::try_from(value.as_i64()?).ok()
}

#[cfg(test)]
mod tests {
    use std::{fs, io};

    use rfp_adapters::storage::SettingsFile;
    use serde_json::json;

    use super::*;

    const CURVE: &str =
        "MultiFunPlayer.MotionProvider.ViewModels.CustomCurveMotionProvider, MultiFunPlayer";
    const SCRIPT: &str =
        "MultiFunPlayer.MotionProvider.ViewModels.LoopingScriptMotionProvider, MultiFunPlayer";
    const PATTERN: &str =
        "MultiFunPlayer.MotionProvider.ViewModels.PatternMotionProvider, MultiFunPlayer";
    const RANDOM: &str =
        "MultiFunPlayer.MotionProvider.ViewModels.RandomMotionProvider, MultiFunPlayer";

    #[test]
    fn untouched_original_profile_imports_provider_defaults_and_keeps_private_backup()
    -> io::Result<()> {
        let profile = include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../reference/windows-1.32.1/native-initial/saved-config.json"
        ));
        let directory = tempfile::tempdir()?;
        let legacy = directory.path().join(super::super::LEGACY_FILE);
        fs::write(&legacy, profile)?;
        let storage = SettingsFile::new(directory.path().join("settings.json"));

        for _ in 0..2 {
            let settings = DesktopSettings::load(&storage)?;
            let stroke = &settings.motion[&AxisId::STROKE];
            assert_eq!(
                stroke.provider_configuration,
                Some(ProviderConfiguration::default())
            );
            assert_eq!(
                stroke.curve_points.as_deref(),
                Some([Keyframe::new(0.0, 0.0)].as_slice())
            );
            assert!(stroke.looping_motion_file.is_none());
            let rotation = &settings.motion[&AxisId::SR6[3]];
            assert_eq!(
                rotation
                    .provider
                    .as_ref()
                    .and_then(|axis| axis.name.as_deref()),
                Some("Random")
            );
            assert_eq!(
                rotation.provider_configuration,
                Some(ProviderConfiguration::default())
            );
        }

        assert_eq!(fs::read(legacy)?, profile);
        let backups = fs::read_dir(directory.path())?
            .collect::<io::Result<Vec<_>>>()?
            .into_iter()
            .filter(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .starts_with("settings-before-")
            })
            .collect::<Vec<_>>();
        assert_eq!(backups.len(), 1);
        let backup = backups[0].path();
        assert_eq!(fs::read(&backup)?, profile);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(backup)?.permissions().mode() & 0o777, 0o600);
        }
        Ok(())
    }

    #[test]
    fn original_providers_keep_axis_settings_and_native_units()
    -> Result<(), Box<dyn std::error::Error>> {
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("motion file.funscript");
        let storage = SettingsFile::new(directory.path().join("settings.json"));
        let legacy = directory.path().join(super::super::LEGACY_FILE);
        fs::write(
            legacy,
            serde_json::to_vec(&json!({
                "ConfigVersion": 44,
                "SelectedDevice": "Custom",
                "Devices": [{"Name": "Custom", "OutputPrecision": 3, "Axes": [
                    {"Name": "L0", "Enabled": false},
                    {"Name": "R0", "Enabled": true, "DefaultValue": 0.25},
                    {"Name": "V0", "Enabled": true, "DefaultValue": 0.0}
                ]}],
                "Script": {"AxisSettings": {"R0": {
                    "Offset": 1.25, "SelectedMotionProvider": "Pattern",
                    "MotionProviderBlend": 0.375
                }}},
                "MotionProvider": {
                    "L0": [{"$type": PATTERN, "Speed": 8.0}],
                    "L1": [{"$type": RANDOM, "Speed": 8.0}],
                    "V0": [{"$type": PATTERN, "Pattern": 5}],
                    "R0": [
                        {"$type": CURVE, "Points": ["0,0.125", "3.5,0.75", "12.25,1"],
                         "Speed": 0.5, "InterpolationType": "Makima", "Duration": 12.25,
                         "IsLooping": false, "SyncOnEnd": false},
                        {"$type": SCRIPT, "SourceFile": path, "InterpolationType": 3,
                         "Speed": 1.5, "Minimum": 0.125, "Maximum": 0.875},
                        {"$type": PATTERN, "Pattern": "DoubleBounce", "Speed": 1.25,
                         "Minimum": 0.75, "Maximum": 0.25},
                        {"$type": RANDOM, "Octaves": 4, "Persistence": 0.75,
                         "Lacunarity": 1.25}
                    ]
                }
            }))?,
        )?;

        let settings = DesktopSettings::load(&storage)?;
        let rotation = &settings.motion[&AxisId::SR6[3]];
        assert_eq!(rotation.offset, 1.25);
        let selected = rotation.provider.as_ref().ok_or("missing axis provider")?;
        assert_eq!(selected.name.as_deref(), Some("Pattern"));
        assert_eq!(selected.blend, 0.375);
        assert!(selected.input.is_none());
        assert_eq!(
            rotation.looping_motion_file.as_deref(),
            Some(path.as_path())
        );
        assert_eq!(
            rotation.curve_points.as_deref(),
            Some(
                [
                    Keyframe::new(0.0, 0.125),
                    Keyframe::new(3.5, 0.75),
                    Keyframe::new(12.25, 1.0)
                ]
                .as_slice()
            )
        );
        let config = rotation
            .provider_configuration
            .ok_or("missing generators")?;
        assert_eq!(config.curve.speed, 0.5);
        assert_eq!(config.curve_shape.duration, 12.25);
        assert_eq!(config.curve_shape.interpolation, Interpolation::Makima);
        assert!(!config.curve_shape.looping && !config.curve_shape.sync_on_end);
        assert_eq!(config.script_interpolation, Interpolation::Step);
        assert_eq!(
            (
                config.script.speed,
                config.script.minimum,
                config.script.maximum
            ),
            (1.5, 0.125, 0.875)
        );
        assert_eq!(config.waveform, PatternKind::DoubleBounce);
        assert_eq!(
            (config.pattern.minimum, config.pattern.maximum),
            (0.75, 0.25)
        );
        assert_eq!(config.pattern.speed, 1.25);
        assert_eq!(config.random.speed, 0.3);
        assert_eq!(
            (
                config.noise.octaves,
                config.noise.persistence,
                config.noise.lacunarity
            ),
            (4, 0.75, 1.25)
        );
        let vibration = &settings.motion[&"V0".parse::<AxisId>()?];
        assert_eq!(vibration.home_target, 0.0);
        assert_eq!(vibration.home_duration, 1.0);
        assert_eq!(
            vibration
                .provider_configuration
                .map(|config| config.waveform),
            Some(PatternKind::Square)
        );
        assert!(!settings.motion.contains_key(&AxisId::STROKE));
        assert!(!settings.motion.contains_key(&AxisId::SR6[1]));
        let reopened = DesktopSettings::load(&storage)?;
        assert_eq!(
            reopened.motion[&AxisId::SR6[3]].provider_configuration,
            Some(config)
        );
        Ok(())
    }

    #[test]
    fn unsupported_records_and_values_keep_valid_generator_data() -> serde_json::Result<()> {
        let mut settings = DesktopSettings::default();
        let points = vec![Keyframe::new(7.5, 0.25)];
        settings.motion.insert(
            AxisId::STROKE,
            MotionSettings {
                curve_points: Some(points.clone()),
                ..MotionSettings::default()
            },
        );
        let providers: LegacyProviders = serde_json::from_value(json!({
            "L0": [
                false,
                {"$type": "Example.PatternMotionProvider, Extension", "Speed": 10.0},
                {"$type": CURVE, "Duration": 5.0, "Points": ["2,1.5"], "Speed": "NaN",
                 "InterpolationType": "Unsupported", "SyncOnEnd": false},
                {"$type": SCRIPT, "SourceFile": "relative.funscript", "Speed": 0.015625},
                {"$type": RANDOM, "Octaves": 2147483647, "Persistence": "Infinity",
                 "Lacunarity": 3.0, "Minimum": 0.125, "Maximum": 100.0},
                {"$type": PATTERN, "Pattern": -1}
            ]
        }))?;
        providers.apply(&mut settings);

        let stroke = &settings.motion[&AxisId::STROKE];
        let configuration = stroke.provider_configuration.unwrap_or_default();
        assert!(configuration.valid());
        assert_eq!(stroke.curve_points.as_deref(), Some(points.as_slice()));
        assert_eq!(configuration.curve_shape.duration, 10.0);
        assert_eq!(
            configuration.curve_shape.interpolation,
            Interpolation::Linear
        );
        assert!(!configuration.curve_shape.sync_on_end);
        assert_eq!(configuration.curve.speed, 1.0);
        assert_eq!(configuration.script.speed, 0.015625);
        assert!(stroke.looping_motion_file.is_none());
        assert_eq!(configuration.noise, Default::default());
        assert_eq!(configuration.waveform, PatternKind::Unknown(-1));
        assert_eq!(configuration.pattern.speed, 1.0);
        assert_eq!(
            (configuration.random.minimum, configuration.random.maximum),
            (0.125, 1.0)
        );

        let cleared: LegacyProviders = serde_json::from_value(json!({
            "L0": [{"$type": CURVE, "Points": null}]
        }))?;
        cleared.apply(&mut settings);
        assert_eq!(settings.motion[&AxisId::STROKE].curve_points, Some(vec![]));
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn foreign_windows_paths_do_not_become_linux_paths() {
        for path in [
            r"C:\scripts\motion.funscript",
            "C:/scripts/motion.funscript",
            r"\\server\scripts\motion.funscript",
            "//server/scripts/motion.funscript",
            r"\scripts\motion.funscript",
        ] {
            assert!(native_path(path).is_none(), "{path}");
        }
    }
}
