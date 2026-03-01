use std::collections::BTreeMap;

use rfp_core::{
    axis::AxisId,
    math::Interpolation,
    playback::{AxisSettings, LimitPoint, SmartLimitMode, SyncReason, providers::ProviderBank},
};
use serde::{Deserialize, Deserializer};

use super::super::{DesktopSettings, HeatmapSettings, MotionSettings};

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub(super) struct LegacyMotion {
    axis_settings: BTreeMap<String, LegacyAxis>,
    sync_settings: LegacySync,
    global_offset: Option<SavedNumber>,
    values_content_visible: Option<bool>,
    media_content_visible: Option<bool>,
    axis_content_visible: Option<bool>,
    heatmap_show_range: Option<bool>,
    heatmap_enable_preview: Option<bool>,
    heatmap_combine_heat: Option<bool>,
    heatmap_bucket_count: Option<i32>,
    heatmap_invert_y: Option<bool>,
    auto_skip_to_script_start_enabled: Option<bool>,
    auto_skip_to_script_start_offset: Option<SavedNumber>,
}

impl LegacyMotion {
    pub(super) fn apply(self, settings: &mut DesktopSettings) {
        replace(&mut settings.global_offset, finite(self.global_offset));
        replace(&mut settings.values_expanded, self.values_content_visible);
        replace(&mut settings.media_expanded, self.media_content_visible);
        replace(&mut settings.axis_expanded, self.axis_content_visible);
        replace(&mut settings.heatmap.show_range, self.heatmap_show_range);
        replace(
            &mut settings.heatmap.enable_preview,
            self.heatmap_enable_preview,
        );
        replace(
            &mut settings.heatmap.combine_heat,
            self.heatmap_combine_heat,
        );
        replace(&mut settings.heatmap.invert_y, self.heatmap_invert_y);
        replace(
            &mut settings.heatmap.quality,
            self.heatmap_bucket_count
                .and_then(|quality| usize::try_from(quality).ok())
                .filter(|quality| {
                    (HeatmapSettings::MIN_QUALITY..=HeatmapSettings::MAX_QUALITY).contains(quality)
                }),
        );
        replace(
            &mut settings.auto_skip.enabled,
            self.auto_skip_to_script_start_enabled,
        );
        replace(
            &mut settings.auto_skip.offset,
            finite(self.auto_skip_to_script_start_offset),
        );
        self.sync_settings.apply(settings);

        let (device, _) = settings.devices.active();
        let Ok(axes) = device.active_axes() else {
            return;
        };
        let has_axis = |id| axes.iter().any(|(axis, _)| *axis == id);
        for (name, legacy) in self.axis_settings {
            let Ok(id) = name.parse::<AxisId>() else {
                continue;
            };
            let Some((_, definition)) = axes.iter().find(|(axis, _)| *axis == id) else {
                continue;
            };
            // The original populates the configured axis's settings in place.
            let mut axis =
                AxisSettings::new(id, definition.default_value, has_axis(AxisId::STROKE));
            legacy.apply(&mut axis, |target| target != id && has_axis(target));
            if axis.invert_script {
                settings.inverted_axes.push(id);
            }
            settings.motion.insert(id, MotionSettings::from(&axis));
        }
        remove_circular_links(&mut settings.motion);
    }
}

fn remove_circular_links(axes: &mut BTreeMap<AxisId, MotionSettings>) {
    // Resolve against the full graph before clearing edges, so both members
    // of a mutual link lose their invalid links and incoming links survive.
    let circular: Vec<_> = axes
        .iter()
        .filter_map(|(&id, axis)| {
            let mut next = axis.link_axis;
            for _ in 0..axes.len() {
                let target = next?;
                if target == id {
                    return Some(id);
                }
                next = axes.get(&target)?.link_axis;
            }
            None
        })
        .collect();
    for id in circular {
        if let Some(axis) = axes.get_mut(&id) {
            axis.link_axis = None;
        }
    }
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
struct LegacyAxis {
    link_axis_has_priority: Option<bool>,
    link_axis: Option<String>,
    smart_limit_input_axis: Option<String>,
    smart_limit_points: Option<Vec<String>>,
    smart_limit_mode: Option<SavedChoice>,
    smart_limit_target_value: Option<SavedNumber>,
    interpolation_type: Option<SavedChoice>,
    auto_home_enabled: Option<bool>,
    auto_home_delay: Option<SavedNumber>,
    auto_home_duration: Option<SavedNumber>,
    auto_home_target_value: Option<SavedNumber>,
    auto_home_inside_script: Option<bool>,
    invert_script: Option<bool>,
    offset: Option<SavedNumber>,
    script_scale: Option<SavedNumber>,
    lock_script: Option<bool>,
    bypass_script: Option<bool>,
    bypass_motion_provider: Option<bool>,
    bypass_transition: Option<bool>,
    motion_provider_blend: Option<SavedNumber>,
    motion_provider_fill_gaps: Option<bool>,
    motion_provider_minimum_gap_duration: Option<SavedNumber>,
    motion_provider_speed_limit_with_axis: Option<bool>,
    update_motion_provider_when_paused: Option<bool>,
    update_motion_provider_without_script: Option<bool>,
    #[serde(deserialize_with = "nullable_string")]
    update_motion_provider_with_axis: Option<Option<String>>,
    #[serde(deserialize_with = "nullable_string")]
    selected_motion_provider: Option<Option<String>>,
    speed_limit_enabled: Option<bool>,
    speed_limit_units_per_second: Option<SavedNumber>,
}

impl LegacyAxis {
    fn apply(self, axis: &mut AxisSettings, valid_input: impl Fn(AxisId) -> bool) {
        let input = |name: Option<String>| {
            name.and_then(|name| name.parse().ok())
                .filter(|&axis| valid_input(axis))
        };
        replace(
            &mut axis.link_axis_has_priority,
            self.link_axis_has_priority,
        );
        axis.link_axis = input(self.link_axis);
        axis.smart_limit_input_axis = input(self.smart_limit_input_axis);
        replace(
            &mut axis.smart_limit_points,
            self.smart_limit_points.and_then(limit_points),
        );
        replace(
            &mut axis.smart_limit_mode,
            self.smart_limit_mode.and_then(|mode| {
                mode.resolve(&[
                    ("Value", SmartLimitMode::Value),
                    ("Speed", SmartLimitMode::Speed),
                ])
            }),
        );
        replace(
            &mut axis.smart_limit_target,
            fraction(self.smart_limit_target_value),
        );
        replace(
            &mut axis.interpolation,
            self.interpolation_type.and_then(|interpolation| {
                interpolation.resolve(&[
                    ("Linear", Interpolation::Linear),
                    ("Pchip", Interpolation::Pchip),
                    ("Makima", Interpolation::Makima),
                    ("Step", Interpolation::Step),
                ])
            }),
        );
        replace(&mut axis.auto_home_enabled, self.auto_home_enabled);
        replace(&mut axis.auto_home_delay, nonnegative(self.auto_home_delay));
        replace(
            &mut axis.auto_home_duration,
            nonnegative(self.auto_home_duration),
        );
        replace(
            &mut axis.auto_home_target,
            fraction(self.auto_home_target_value),
        );
        replace(
            &mut axis.auto_home_inside_script,
            self.auto_home_inside_script,
        );
        replace(&mut axis.invert_script, self.invert_script);
        replace(&mut axis.offset, finite(self.offset));
        replace(&mut axis.script_scale, nonnegative(self.script_scale));
        replace(&mut axis.lock_script, self.lock_script);
        replace(&mut axis.bypass_script, self.bypass_script);
        replace(
            &mut axis.bypass_motion_provider,
            self.bypass_motion_provider,
        );
        replace(&mut axis.bypass_transition, self.bypass_transition);
        replace(
            &mut axis.motion_provider_blend,
            fraction(self.motion_provider_blend),
        );
        replace(
            &mut axis.motion_provider_fill_gaps,
            self.motion_provider_fill_gaps,
        );
        replace(
            &mut axis.motion_provider_minimum_gap_duration,
            nonnegative(self.motion_provider_minimum_gap_duration),
        );
        replace(
            &mut axis.motion_provider_speed_limit_with_axis,
            self.motion_provider_speed_limit_with_axis,
        );
        replace(
            &mut axis.update_motion_provider_when_paused,
            self.update_motion_provider_when_paused,
        );
        replace(
            &mut axis.update_motion_provider_without_script,
            self.update_motion_provider_without_script,
        );
        replace(
            &mut axis.update_motion_provider_with_axis,
            self.update_motion_provider_with_axis.map(input),
        );
        replace(
            &mut axis.selected_motion_provider,
            self.selected_motion_provider.map(|provider| {
                ProviderBank::recognized_name(provider.as_deref()).map(str::to_owned)
            }),
        );
        replace(&mut axis.speed_limit_enabled, self.speed_limit_enabled);
        replace(
            &mut axis.speed_limit_units_per_second,
            self.speed_limit_units_per_second
                .map(SavedNumber::value)
                .filter(|&value| value >= 0.0),
        );
    }
}

fn nullable_string<'de, D: Deserializer<'de>>(
    input: D,
) -> Result<Option<Option<String>>, D::Error> {
    // On a rotational axis, an explicit null clears a device default.
    Option::<String>::deserialize(input).map(Some)
}

fn limit_points(points: Vec<String>) -> Option<Vec<LimitPoint>> {
    // WPF's invariant PointConverter writes "X,Y" in percentage units.
    let points = points
        .iter()
        .map(|point| {
            let (input, output) = point.split_once(',')?;
            Some(LimitPoint {
                input: input.trim().parse().ok()?,
                output: output.trim().parse().ok()?,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    LimitPoint::valid_curve(&points).then_some(points)
}

fn replace<T>(field: &mut T, value: Option<T>) {
    if let Some(value) = value {
        *field = value;
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum SavedChoice {
    Name(String),
    Index(usize),
}

impl SavedChoice {
    fn resolve<T: Copy>(self, choices: &[(&str, T)]) -> Option<T> {
        match self {
            Self::Name(name) => choices
                .iter()
                .find(|(choice, _)| choice.eq_ignore_ascii_case(&name)),
            Self::Index(index) => choices.get(index),
        }
        .map(|&(_, choice)| choice)
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum SavedNumber {
    Number(f64),
    Symbol(String),
}

impl SavedNumber {
    fn value(self) -> f64 {
        match self {
            Self::Number(value) => value,
            Self::Symbol(symbol) if symbol == "Infinity" => f64::INFINITY,
            Self::Symbol(_) => f64::NAN,
        }
    }
}

fn finite(value: Option<SavedNumber>) -> Option<f64> {
    value
        .map(SavedNumber::value)
        .filter(|value| value.is_finite())
}

fn fraction(value: Option<SavedNumber>) -> Option<f64> {
    finite(value).filter(|value| (0.0..=1.0).contains(value))
}

fn nonnegative(value: Option<SavedNumber>) -> Option<f64> {
    finite(value).filter(|&value| value >= 0.0)
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
struct LegacySync {
    duration: Option<SavedNumber>,
    sync_on_media_resource_changed: Option<bool>,
    sync_on_script_resource_changed: Option<bool>,
    sync_on_script_start: Option<bool>,
    sync_on_script_end: Option<bool>,
    sync_on_media_play_pause: Option<bool>,
    sync_on_seek: Option<bool>,
    sync_on_auto_home_start_end: Option<bool>,
}

impl LegacySync {
    fn apply(self, settings: &mut DesktopSettings) {
        replace(
            &mut settings.sync.duration,
            finite(self.duration).filter(|duration| (0.5..=8.0).contains(duration)),
        );
        use SyncReason as Reason;
        settings.sync.ignore_reasons(
            [
                (
                    self.sync_on_media_resource_changed,
                    Reason::MediaResourceChanged,
                ),
                (
                    self.sync_on_script_resource_changed,
                    Reason::ScriptResourceChanged,
                ),
                (self.sync_on_script_start, Reason::ScriptStart),
                (self.sync_on_script_end, Reason::ScriptEnd),
                (self.sync_on_media_play_pause, Reason::MediaPlay),
                (self.sync_on_media_play_pause, Reason::MediaPause),
                (self.sync_on_seek, Reason::MediaSeek),
                (self.sync_on_auto_home_start_end, Reason::AutoHomeEnd),
            ]
            .into_iter()
            .filter_map(|(enabled, reason)| (enabled == Some(false)).then_some(reason)),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::playback::DesktopPlayback;
    use rfp_adapters::storage::SettingsFile;
    use std::{error::Error, fs};

    use super::super::LEGACY_FILE;

    #[test]
    fn original_motion_settings_reach_playback_and_survive_restart() -> Result<(), Box<dyn Error>> {
        let source = br#"{
          "ConfigVersion": 44,
          "SelectedDevice": "TCode-0.3",
          "Devices": [{"Name": "TCode-0.3", "IsDefault": true,
                       "Axes": [{"Name": "V0", "Enabled": true}]}],
          "Script": {
            "AxisSettings": {
              "L0": {
                "LinkAxisHasPriority": true, "LinkAxis": "R0",
                "SmartLimitInputAxis": "V0", "SmartLimitPoints": ["12.5,85", "91.25,2.5"],
                "SmartLimitMode": "Speed", "SmartLimitTargetValue": 0.3125,
                "InterpolationType": "Makima", "AutoHomeEnabled": false,
                "AutoHomeDelay": 0.625, "AutoHomeDuration": 1.375,
                "AutoHomeTargetValue": 0.6875, "AutoHomeInsideScript": true,
                "InvertScript": true, "Offset": -0.375, "ScriptScale": 1.625,
                "LockScript": true, "BypassScript": true,
                "BypassMotionProvider": true, "BypassTransition": true,
                "MotionProviderBlend": 0.375, "MotionProviderFillGaps": true,
                "MotionProviderMinimumGapDuration": 1.25,
                "MotionProviderSpeedLimitWithAxis": false, "UpdateMotionProviderWhenPaused": true,
                "UpdateMotionProviderWithoutScript": true, "UpdateMotionProviderWithAxis": "R0",
                "SelectedMotionProvider": "Pattern", "SpeedLimitEnabled": true,
                "SpeedLimitUnitsPerSecond": "Infinity"
              },
              "R0": {"UpdateMotionProviderWithAxis": null, "SelectedMotionProvider": null},
              "R1": {"InterpolationType": 3},
              "V0": {"Offset": 0.25}
            },
            "SyncSettings": {
              "Duration": 2.75, "SyncOnMediaResourceChanged": false,
              "SyncOnScriptResourceChanged": false, "SyncOnScriptStart": false,
              "SyncOnScriptEnd": false, "SyncOnMediaPlayPause": false, "SyncOnSeek": false,
              "SyncOnAutoHomeStartEnd": false
            },
            "GlobalOffset": -1.125,
            "ValuesContentVisible": true, "MediaContentVisible": true, "AxisContentVisible": true,
            "HeatmapShowRange": false, "HeatmapEnablePreview": false, "HeatmapCombineHeat": false,
            "HeatmapBucketCount": 500, "HeatmapInvertY": true,
            "AutoSkipToScriptStartEnabled": false, "AutoSkipToScriptStartOffset": -3.125
          }
        }"#;
        let directory = tempfile::tempdir()?;
        let storage = SettingsFile::new(directory.path().join("settings.json"));
        let original = directory.path().join(LEGACY_FILE);
        fs::write(&original, source)?;
        for _ in 0..2 {
            let settings = DesktopSettings::load(&storage)?;
            settings.validate()?;
            assert!(settings.axis_expanded && settings.media_expanded && settings.values_expanded);
            assert!(!settings.auto_skip.enabled);
            assert_eq!(settings.auto_skip.offset, -3.125);
            assert_eq!(
                settings.heatmap,
                HeatmapSettings {
                    show_range: false,
                    enable_preview: false,
                    combine_heat: false,
                    quality: 500,
                    invert_y: true,
                    ..Default::default()
                }
            );
            assert_eq!(settings.sync.duration, 2.75);
            let filter = settings.sync.filter();
            for reason in SyncReason::ALL {
                assert_eq!(
                    filter.allows(reason),
                    !matches!(
                        reason,
                        SyncReason::MediaResourceChanged
                            | SyncReason::ScriptResourceChanged
                            | SyncReason::ScriptStart
                            | SyncReason::ScriptEnd
                            | SyncReason::MediaPlay
                            | SyncReason::MediaPause
                            | SyncReason::MediaSeek
                            | SyncReason::AutoHomeEnd
                    )
                );
            }

            let playback = DesktopPlayback::start(&settings)?;
            let snapshot = playback.client().snapshot();
            assert_eq!(snapshot.global_offset, -1.125);
            let stroke = &snapshot.axis(AxisId::STROKE).ok_or("L0 missing")?.settings;
            let r0 = "R0".parse()?;
            let v0 = "V0".parse()?;
            assert!(stroke.invert_script && stroke.lock_script && stroke.link_axis_has_priority);
            assert!(
                stroke.bypass_script && stroke.bypass_motion_provider && stroke.bypass_transition
            );
            assert_eq!(stroke.link_axis, Some(r0));
            assert_eq!(stroke.interpolation, Interpolation::Makima);
            assert_eq!((stroke.offset, stroke.script_scale), (-0.375, 1.625));
            assert!(stroke.speed_limit_enabled);
            assert_eq!(stroke.speed_limit_units_per_second, f64::INFINITY);
            assert!(!stroke.auto_home_enabled && stroke.auto_home_inside_script);
            assert_eq!(
                (stroke.auto_home_delay, stroke.auto_home_duration),
                (0.625, 1.375)
            );
            assert_eq!(stroke.auto_home_target, 0.6875);
            assert_eq!(stroke.smart_limit_input_axis, Some(v0));
            assert_eq!(stroke.smart_limit_mode, SmartLimitMode::Speed);
            assert_eq!(stroke.smart_limit_target, 0.3125);
            assert_eq!(
                stroke.smart_limit_points,
                [
                    LimitPoint {
                        input: 12.5,
                        output: 85.0
                    },
                    LimitPoint {
                        input: 91.25,
                        output: 2.5
                    },
                ]
            );
            assert_eq!(stroke.selected_motion_provider.as_deref(), Some("Pattern"));
            assert_eq!(stroke.motion_provider_blend, 0.375);
            assert!(stroke.motion_provider_fill_gaps);
            assert_eq!(stroke.motion_provider_minimum_gap_duration, 1.25);
            assert!(!stroke.motion_provider_speed_limit_with_axis);
            assert!(stroke.update_motion_provider_when_paused);
            assert!(stroke.update_motion_provider_without_script);
            assert_eq!(stroke.update_motion_provider_with_axis, Some(r0));

            let roll = &snapshot.axis(r0).ok_or("R0 missing")?.settings;
            assert_eq!(roll.selected_motion_provider, None);
            assert_eq!(roll.update_motion_provider_with_axis, None);
            let r1 = &snapshot.axis("R1".parse()?).ok_or("R1 missing")?.settings;
            assert_eq!(r1.selected_motion_provider.as_deref(), Some("Random"));
            assert_eq!(r1.update_motion_provider_with_axis, Some(AxisId::STROKE));
            assert_eq!(r1.interpolation, Interpolation::Step);
            let vibration = &snapshot.axis(v0).ok_or("V0 missing")?.settings;
            assert_eq!(
                (vibration.auto_home_delay, vibration.auto_home_duration),
                (0.0, 1.0)
            );
            assert_eq!(
                (vibration.auto_home_target, vibration.smart_limit_target),
                (0.0, 0.0)
            );
        }
        let backups: Vec<_> = fs::read_dir(directory.path())?
            .collect::<std::io::Result<Vec<_>>>()?
            .into_iter()
            .filter(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .starts_with("settings-before-")
            })
            .collect();
        assert_eq!(backups.len(), 1);
        assert_eq!(fs::read(backups[0].path())?, source);
        assert_eq!(fs::read(original)?, source);
        Ok(())
    }

    #[test]
    fn original_motion_recovers_invalid_fields_and_circular_links() -> Result<(), Box<dyn Error>> {
        let directory = tempfile::tempdir()?;
        let storage = SettingsFile::new(directory.path().join("settings.json"));
        fs::write(directory.path().join(LEGACY_FILE), br#"{
          "ConfigVersion":44, "SelectedDevice":"Custom",
          "Devices":[{"Name":"Custom", "Axes":[
            {"Name":"L0", "Enabled":true, "DefaultValue":0.625},
            {"Name":"L1", "Enabled":true}, {"Name":"L2", "Enabled":true},
            {"Name":"R0", "Enabled":true}, {"Name":"V0", "Enabled":false}
          ]}],
          "Script":{
            "AxisSettings":{
              "L0":{"LinkAxis":"L1", "SmartLimitInputAxis":"L0", "SmartLimitPoints":["90,0","25,100"],
                    "SmartLimitTargetValue":62.5, "AutoHomeTargetValue":"NaN", "Offset":"-Infinity",
                    "SpeedLimitUnitsPerSecond":"NaN", "MotionProviderMinimumGapDuration":"Infinity",
                    "MotionProviderBlend":-0.25, "UpdateMotionProviderWithAxis":"L0"},
              "L1":{"LinkAxis":"L0"}, "L2":{"LinkAxis":"L0"}, "R0":{"LinkAxis":"V0"},
              "V0":{"InvertScript":true}, "invalid":{"InvertScript":true}
            },
            "GlobalOffset":"Infinity",
            "HeatmapBucketCount":-1,
            "AutoSkipToScriptStartOffset":"NaN",
            "SyncSettings":{"Duration":"-Infinity"}
          }
        }"#)?;
        let settings = DesktopSettings::load(&storage)?;
        assert!(settings.inverted_axes.is_empty());
        assert_eq!(settings.motion.len(), 4);
        let snapshot = DesktopPlayback::start(&settings)?.client().snapshot();
        let stroke = &snapshot.axis(AxisId::STROKE).ok_or("L0 missing")?.settings;
        assert_eq!(stroke.link_axis, None);
        assert_eq!(
            snapshot
                .axis("L1".parse()?)
                .ok_or("L1 missing")?
                .settings
                .link_axis,
            None
        );
        assert_eq!(
            snapshot
                .axis("L2".parse()?)
                .ok_or("L2 missing")?
                .settings
                .link_axis,
            Some(AxisId::STROKE)
        );
        assert_eq!(
            snapshot
                .axis("R0".parse()?)
                .ok_or("R0 missing")?
                .settings
                .link_axis,
            None
        );
        assert_eq!(stroke.smart_limit_input_axis, None);
        assert_eq!(stroke.update_motion_provider_with_axis, None);
        assert_eq!(
            stroke.smart_limit_points,
            AxisSettings::new(AxisId::STROKE, 0.625, true).smart_limit_points
        );
        assert_eq!(
            (stroke.smart_limit_target, stroke.auto_home_target),
            (0.625, 0.625)
        );
        assert_eq!(stroke.offset, 0.0);
        assert_eq!(stroke.speed_limit_units_per_second, 10.0);
        assert_eq!(stroke.motion_provider_minimum_gap_duration, 5.0);
        assert_eq!(stroke.motion_provider_blend, 0.0);
        let defaults = DesktopSettings::default();
        assert_eq!(snapshot.global_offset, defaults.global_offset);
        assert_eq!(settings.heatmap, defaults.heatmap);
        assert_eq!(settings.auto_skip.offset, defaults.auto_skip.offset);
        assert_eq!(settings.sync.duration, defaults.sync.duration);
        Ok(())
    }
}
