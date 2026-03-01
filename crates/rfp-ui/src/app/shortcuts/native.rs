//! Application-owned actions share the same editor and dispatch queue as plugins.

use std::path::PathBuf;

use gpui::{Context, Task, Window};
use rfp_adapters::{
    playback::{AxisFlag, AxisParameter, LoopEndpoint, PlaybackAction},
    plugin_host::{NumericActionSetting, ShortcutGesture},
    sources::{
        internal::{InternalControl, PlaylistMode, playlist::Direction},
        media_server::ServerKind,
    },
};
use rfp_core::{
    axis::AxisId,
    playback::{
        AxisControl, BypassTarget, LimitPoint, MarkerKind, MarkerSeek, ScriptLinkChange,
        SyncReason, providers::ProviderEdit,
    },
    text::ClrString,
};

use crate::app::{ConnectionCommand, Player, ScriptLoad, settings::SourceKind};

use super::{
    ActionBinding, Text,
    choices::ChoiceSetting,
    provider_shortcuts::{ProviderNumeric, ProviderShortcut},
};

mod catalog;
#[cfg(test)]
mod tests;
mod value_settings;

pub(super) use catalog::catalog;
pub(super) use value_settings::{
    TextSetting, auto_skip_offset_hint, axis_choice_setting, axis_duration_setting,
    axis_flag_default, axis_flag_label, axis_limit_points_setting, axis_number_setting,
    axis_setting, axis_target_setting, boolean_label, curve_points_setting, duration_setting,
    integer_setting, loop_pair, named_flag_setting, numeric_setting, rejects_numeric_value,
    server_endpoint_setting, server_key_label, source_auto_connect_setting, text_setting,
};

#[derive(Clone, Copy)]
pub(super) enum MarkerSelection {
    Next,
    Previous,
    Index,
    Name,
}

#[derive(Clone, Copy)]
pub(super) enum Action {
    DebugLog,
    LoadScript,
    LoadLoopingScript,
    SkipScriptGap,
    SetAxisChoice(ChoiceSetting),
    SetSmartLimitPoints,
    ProviderParameter(ProviderShortcut),
    ProviderNumeric(ProviderNumeric),
    SetCurvePoints,
    AxisTransition {
        relative: bool,
    },
    DriveAxisValue,
    DriveProviderBlend,
    ClearAxisScript,
    ReloadAxisScript,
    ToggleFlag(FlagTarget),
    SetFlag(FlagTarget, Text),
    AxisNumber {
        parameter: AxisParameter,
        relative: bool,
    },
    PlayPause,
    SetPlaying,
    SetMediaPath,
    SetAutoSkip,
    ToggleAutoSkip,
    SetAutoSkipOffset,
    CycleLoop,
    ClearLoop,
    LoopChapter,
    LoopStartHere,
    LoopEndHere,
    SetLoopPosition(LoopEndpoint),
    SetLoopBounds {
        relative: bool,
    },
    ScriptOffset {
        relative: bool,
    },
    Speed {
        relative: bool,
    },
    SeekTime {
        offset: bool,
    },
    SeekPercent {
        offset: bool,
    },
    SeekScriptStart,
    SeekMarker(MarkerKind, MarkerSelection),
    Sync {
        all: bool,
        start: bool,
    },
    SetSyncDuration,
    SetSyncReasons {
        reasons: &'static [SyncReason],
        label: Text,
    },
    SetShortcutEnabled,
    ToggleShortcutEnabled,
    SourceConnection(SourceKind, ConnectionCommand),
    SetMpvArguments,
    SetOfsEndpoint,
    SetRemoteEndpoint(SourceKind),
    Server(ServerKind, ServerAction),
    SourceAutoConnect {
        source: SourceKind,
        toggle: bool,
    },
    InternalMode {
        mode: PlaylistMode,
        toggle: bool,
    },
    InternalPlaylist(PlaylistAction),
}

#[derive(Clone, Copy)]
pub(super) enum PlaylistAction {
    Clear,
    Step(Direction),
    Index,
    Name,
}

#[derive(Clone, Copy)]
pub(super) enum ServerAction {
    Endpoint,
    Key,
    Select,
    Refresh,
}

pub(super) const DEBUG_LOG: &str = "Debug::Log";

#[derive(Clone, Copy)]
pub(super) enum FlagTarget {
    CurveLooping,
    CurveReset,
    Axis(AxisFlag),
    Bypass(BypassTarget),
    LinkPriority,
    AllLocks,
}

impl FlagTarget {
    fn command(
        self,
        player: &Player,
        axis: Option<AxisId>,
        enabled: Option<bool>,
    ) -> Option<PlaybackAction> {
        let axis = axis.filter(|axis| player.axes.iter().any(|model| model.id == *axis));
        Some(match self {
            Self::CurveLooping => PlaybackAction::ConfigureMotionProvider {
                axis: axis?,
                edit: ProviderEdit::CurveLooping(enabled),
            },
            Self::CurveReset => PlaybackAction::ResetMotionCurve {
                axis: axis?,
                sync: enabled.unwrap_or(true),
            },
            Self::AllLocks => PlaybackAction::SetAllScriptLocks(enabled),
            Self::Axis(flag) => PlaybackAction::SetAxisFlag {
                axis: axis?,
                flag,
                enabled,
            },
            Self::Bypass(target) => PlaybackAction::AxisControl {
                axis: axis?,
                control: enabled.map_or(AxisControl::ToggleBypass(target), |enabled| {
                    AxisControl::SetBypass(target, enabled)
                }),
            },
            Self::LinkPriority => PlaybackAction::ConfigureScriptLink {
                axis: axis?,
                change: enabled
                    .map_or(ScriptLinkChange::TogglePriority, ScriptLinkChange::Priority),
                preferred: player.preferred_link_script(axis?),
            },
        })
    }
}

fn axis_index(player: &Player, text: Option<&str>) -> Option<usize> {
    let id = text?.parse::<AxisId>().ok()?;
    player.axes.iter().position(|axis| axis.id == id)
}

pub(super) fn marker_index(value: f64) -> Option<usize> {
    ((0.0..=f64::from(i32::MAX)).contains(&value) && value.fract() == 0.0).then_some(value as usize)
}

impl Action {
    fn setting(self) -> Option<NumericActionSetting> {
        let tr = crate::i18n::tr();
        let value = |relative: bool| {
            if relative {
                tr.msg_shortcut_value_offset()
            } else {
                tr.msg_shortcut_value()
            }
        };
        let (label, minimum, maximum, interval, format) = match self {
            Self::ProviderParameter(action) => return action.setting(),
            Self::ProviderNumeric(action) => return Some(action.setting()),
            Self::AxisNumber {
                parameter,
                relative,
            } => {
                use AxisParameter as Parameter;

                let (minimum, maximum, interval, format) = match parameter {
                    Parameter::SmartLimitTarget
                    | Parameter::HomeTarget
                    | Parameter::ProviderBlend => {
                        (if relative { -1.0 } else { 0.0 }, 1.0, 0.01, "{0:P0}")
                    }
                    Parameter::ScriptScale => {
                        (if relative { -4.0 } else { 0.01 }, 4.0, 0.01, "{0:P0}")
                    }
                    _ => {
                        let minimum = if relative || matches!(parameter, Parameter::ScriptOffset) {
                            -f64::MAX
                        } else {
                            0.0
                        };
                        let format = match parameter {
                            Parameter::SpeedLimitUnitsPerSecond => "{0:F2} units/s",
                            Parameter::SpeedLimitSecondsPerUnit => "{0:F3} s/unit",
                            _ => "{0:F2}s",
                        };
                        (minimum, f64::MAX, 1.0, format)
                    }
                };
                (value(relative), minimum, maximum, interval, format)
            }
            Self::SkipScriptGap => (
                tr.msg_shortcut_minimum_skip(),
                0.0,
                f64::MAX,
                1.0,
                "{0:F2}s",
            ),
            Self::AxisTransition { relative } => {
                if relative {
                    (value(true), -1.0, 1.0, 0.01, "{0:P0}")
                } else {
                    (value(false), 0.0, 1.0, 0.01, "{0:P0}")
                }
            }
            Self::SeekTime { offset: false } => (value(false), 0.0, f64::MAX, 1.0, "{0:F2}s"),
            Self::SeekTime { offset: true } | Self::ScriptOffset { relative: true } => {
                (value(true), -f64::MAX, f64::MAX, 1.0, "{0:F2}s")
            }
            Self::ScriptOffset { relative: false } => {
                (value(false), -f64::MAX, f64::MAX, 1.0, "{0:F2}s")
            }
            Self::Speed { relative: false } => (value(false), 0.01, f64::MAX, 0.01, "{0:P0}"),
            Self::Speed { relative: true } => (value(true), -f64::MAX, f64::MAX, 0.01, "{0:P0}"),
            Self::SetLoopPosition(_) => (tr.msg_shortcut_position(), 0.0, f64::MAX, 1.0, "{0:F2}s"),
            Self::SetAutoSkipOffset => (value(false), -f64::MAX, f64::MAX, 1.0, "{0:F2}s"),
            Self::SetSyncDuration => (value(false), 0.5, 8.0, 0.5, "{0:F1}"),
            Self::SeekPercent { offset: false } => (value(false), 0.0, 1.0, 0.01, "{0:P0}"),
            Self::SeekPercent { offset: true } => (value(true), -1.0, 1.0, 0.01, "{0:P0}"),
            Self::SeekScriptStart => (
                tr.msg_shortcut_offset(),
                -f64::MAX,
                f64::MAX,
                1.0,
                "{0:F2}s",
            ),
            Self::InternalPlaylist(PlaylistAction::Index) => (
                tr.msg_shortcut_index(),
                0.0,
                f64::from(i32::MAX),
                1.0,
                "{0:F0}",
            ),
            Self::SeekMarker(kind, MarkerSelection::Index) => (
                match kind {
                    MarkerKind::Chapter => tr.msg_shortcut_chapter_index(),
                    MarkerKind::Bookmark => tr.msg_shortcut_bookmark_index(),
                },
                0.0,
                f64::from(i32::MAX),
                1.0,
                "{0:F0}",
            ),
            _ => return None,
        };
        Some(NumericActionSetting {
            label: Some(label),
            description: matches!(self, Self::SetAutoSkipOffset).then(auto_skip_offset_hint),
            default_value: match self {
                Self::SetSyncDuration => 4.0,
                Self::SkipScriptGap => 2.0,
                Self::AxisNumber { .. } => 0.0_f64.clamp(minimum, maximum),
                _ => 0.0,
            },
            minimum,
            maximum,
            interval,
            format: Some(format.to_owned()),
        })
    }

    pub fn execute(
        self,
        player: &mut Player,
        action: &ActionBinding,
        value: Option<f64>,
        gesture: ShortcutGesture,
        window: &mut Window,
        cx: &mut Context<Player>,
    ) -> Option<Task<Result<(), String>>> {
        if let Self::SetMpvArguments = self {
            player.arguments.update(cx, |field, cx| {
                field.set_value(action.text().unwrap_or_default(), window, cx);
            });
            cx.notify();
            return None;
        }
        if let Self::SetOfsEndpoint = self {
            let source = player.source_of_kind(SourceKind::Ofs);
            if let Some(panel) = player.ofs.get_mut(&source) {
                panel.set_endpoint(action.text()?, window, cx);
            }
            return None;
        }
        if matches!(self, Self::DebugLog) {
            let settings = action.debug_log()?;
            settings.level.write(&settings.message);
            return None;
        }
        if let Self::SetRemoteEndpoint(source) = self {
            let source = player.source_of_kind(source);
            player.set_remote_endpoint(source, action.text()?, window, cx);
            return None;
        }
        if let Self::Server(kind, command) = self {
            let kind = player.source_of_kind(SourceKind::from(kind));
            return Some(match command {
                ServerAction::Endpoint => {
                    player.set_server_shortcut_endpoint(kind, action.text(), window, cx)
                }
                ServerAction::Key => player.apply_server_shortcut_key(
                    kind,
                    &action.name,
                    action.shortcut_key(),
                    window,
                    cx,
                ),
                ServerAction::Select => {
                    Task::ready(player.select_server_device_by_name(kind, action.text()?, cx))
                }
                ServerAction::Refresh => player.refresh_server_devices(kind, cx),
            });
        }
        if let Self::SourceConnection(source, command) = self {
            let source = player.source_of_kind(source);
            return Some(player.apply_source_connection(source, command, window, cx));
        }
        if let Self::SourceAutoConnect { source, toggle } = self {
            player.change_source_auto_connect(
                player.source_of_kind(source),
                (!toggle).then(|| action.boolean().unwrap_or_default()),
                cx,
            );
            return None;
        }
        if let Self::InternalMode { mode, toggle } = self {
            player.change_internal_mode(
                mode,
                (!toggle).then(|| action.boolean().unwrap_or_default()),
                cx,
            );
            return None;
        }
        if let Self::InternalPlaylist(command) = self {
            let control = match command {
                PlaylistAction::Clear => InternalControl::Clear,
                PlaylistAction::Step(direction) => InternalControl::Step(direction),
                PlaylistAction::Index => InternalControl::Select(marker_index(value?)?),
                PlaylistAction::Name => InternalControl::SelectName(action.text()?.to_owned()),
            };
            player.internal_control(control, cx);
            return None;
        }
        if let Self::LoadScript = self {
            let path = action.text().map_or_else(PathBuf::new, PathBuf::from);
            if !path.is_absolute() {
                let error = crate::i18n::tr().msg_shortcut_absolute_path_required();
                player.errors.report(error.clone().into());
                cx.notify();
                return Some(Task::ready(Err(error)));
            }
            return Some(player.load_scripts(
                vec![path],
                player.selected,
                ScriptLoad::Shortcut,
                cx,
            ));
        }
        if matches!(self, Self::SetAutoSkip | Self::ToggleAutoSkip) {
            let enabled = match self {
                Self::SetAutoSkip => action.boolean().unwrap_or_default(),
                _ => !player.media_navigation.settings().enabled,
            };
            player.set_auto_skip_enabled(enabled, cx);
            return None;
        }
        if let Self::SetAutoSkipOffset = self {
            player.media_navigation.set_offset(value?, window, cx);
            cx.notify();
            return None;
        }
        if let Self::SetSyncDuration = self {
            let duration = value?;
            let playback = player.sync_editor.update(cx, |editor, cx| {
                editor.set_duration(duration, window, cx);
                editor.action()
            });
            player.playback_command(playback, cx);
            return None;
        }
        if let Self::SetSyncReasons { reasons, .. } = self {
            let enabled = action.boolean().unwrap_or_default();
            let playback = player.sync_editor.update(cx, |editor, cx| {
                editor.set_reasons_enabled(reasons, enabled, cx);
                editor.action()
            });
            player.playback_command(playback, cx);
            return None;
        }
        if matches!(self, Self::SetShortcutEnabled | Self::ToggleShortcutEnabled) {
            let (name, enabled) = match self {
                Self::SetShortcutEnabled => {
                    let flag = action.named_flag()?;
                    (flag.name.as_str(), Some(flag.enabled))
                }
                _ => (action.text()?, None),
            };
            player.shortcuts.update(cx, |state, cx| {
                state.set_named_enabled(name, enabled, cx);
            });
            return None;
        }
        if let Self::LoadLoopingScript = self {
            let setting = action.axis_text()?;
            let axis = setting.axis?;
            if !setting.text.is_empty() && player.axes.iter().any(|model| model.id == axis) {
                return Some(player.read_looping_motion_file(
                    axis,
                    PathBuf::from(&setting.text).into(),
                    true,
                    cx,
                ));
            }
            return None;
        }
        if matches!(self, Self::ClearAxisScript | Self::ReloadAxisScript) {
            if let Some(axis) = axis_index(player, action.text()) {
                if matches!(self, Self::ClearAxisScript) {
                    player.clear_axis_script(axis, cx);
                } else {
                    player.reload_axis_script(axis, cx);
                }
            }
            return None;
        }
        if let Self::ScriptOffset { relative } = self {
            if let Some(value) = value {
                let offset = if relative {
                    player.global_offset + value
                } else {
                    value
                };
                player.update_media_offset(offset, window, cx);
            }
        } else if let Some(playback) = self.command(player, value, action, gesture) {
            if matches!(self, Self::SetAxisChoice(ChoiceSetting::ScriptLink))
                && let PlaybackAction::ConfigureScriptLink { axis, .. } = playback
            {
                return Some(player.apply_link_shortcut(axis, playback, cx));
            }
            player.playback_command(playback, cx);
        }
        None
    }

    fn command(
        self,
        player: &Player,
        value: Option<f64>,
        binding: &ActionBinding,
        gesture: ShortcutGesture,
    ) -> Option<PlaybackAction> {
        let text = binding.text();
        Some(match self {
            Self::ToggleFlag(target) => {
                target.command(player, text.and_then(|text| text.parse().ok()), None)?
            }
            Self::SetFlag(FlagTarget::AllLocks, _) => {
                PlaybackAction::SetAllScriptLocks(Some(binding.boolean().unwrap_or_default()))
            }
            Self::SetFlag(target, _) => {
                let value = binding.axis_flag()?;
                target.command(player, value.axis, Some(value.enabled))?
            }
            Self::AxisNumber {
                parameter,
                relative,
            } => axis_number_command(player, binding, parameter, relative)?,
            Self::SetAxisChoice(kind) => {
                let setting = binding.axis_choice()?;
                kind.command(player, setting.axis, setting.choice.as_deref())?
            }
            Self::ProviderNumeric(action) => action.command(player, binding)?,
            Self::SetCurvePoints => curve_points_command(player, binding)?,
            Self::SetSmartLimitPoints => smart_limit_points_command(player, binding)?,
            Self::ProviderParameter(action) => action.command(player, binding, gesture)?,
            Self::SkipScriptGap => skip_gap_command(player, binding)?,
            Self::AxisTransition { relative } => {
                axis_transition_command(player, binding, relative)?
            }
            Self::DriveAxisValue | Self::DriveProviderBlend => {
                drive_axis_command(player, text, gesture, matches!(self, Self::DriveAxisValue))?
            }
            Self::PlayPause => PlaybackAction::PlayPause(player.media.paused),
            Self::SetPlaying => PlaybackAction::SetPlaying(binding.boolean().unwrap_or_default()),
            Self::SetMediaPath => PlaybackAction::MediaPath(ClrString::from(text?)),
            Self::Speed { relative } => PlaybackAction::MediaSpeed {
                value: value?,
                relative,
            },
            Self::CycleLoop => PlaybackAction::CycleLoopAtCurrentPosition,
            Self::ClearLoop => PlaybackAction::ClearLoop,
            Self::LoopChapter => PlaybackAction::LoopChapter,
            Self::LoopStartHere => PlaybackAction::LoopAtCurrentPosition(LoopEndpoint::Start),
            Self::LoopEndHere => PlaybackAction::LoopAtCurrentPosition(LoopEndpoint::End),
            Self::SetLoopPosition(LoopEndpoint::Start) => PlaybackAction::LoopStart(value?),
            Self::SetLoopPosition(LoopEndpoint::End) => PlaybackAction::LoopEnd(value?),
            Self::SetLoopBounds { relative } => {
                let bounds = binding.loop_bounds().unwrap_or_default();
                PlaybackAction::Loop {
                    start: bounds.start,
                    end: bounds.end,
                    relative,
                }
            }
            Self::LoadScript
            | Self::LoadLoopingScript
            | Self::ClearAxisScript
            | Self::ReloadAxisScript
            | Self::SetAutoSkip
            | Self::ToggleAutoSkip
            | Self::SetAutoSkipOffset
            | Self::SetSyncDuration
            | Self::SetSyncReasons { .. }
            | Self::DebugLog
            | Self::SetShortcutEnabled
            | Self::ToggleShortcutEnabled
            | Self::SourceConnection(..)
            | Self::SetMpvArguments
            | Self::SetOfsEndpoint
            | Self::SetRemoteEndpoint(_)
            | Self::SourceAutoConnect { .. }
            | Self::Server(..)
            | Self::InternalMode { .. }
            | Self::InternalPlaylist(_)
            | Self::ScriptOffset { .. } => {
                return None;
            }
            Self::SeekTime { offset: false } => PlaybackAction::SeekTime(value?),
            Self::SeekTime { offset: true } => {
                PlaybackAction::SeekTime(player.media.position? + value?)
            }
            Self::SeekPercent { offset: false } => PlaybackAction::SeekPercent(value?),
            Self::SeekPercent { offset: true } => {
                let duration = player.media.duration.filter(|duration| *duration > 0.0)?;
                PlaybackAction::SeekPercent(player.media.position? / duration + value?)
            }
            Self::SeekScriptStart => PlaybackAction::SeekScriptStart {
                offset: value?,
                only_before: false,
            },
            Self::SeekMarker(kind, selection) => PlaybackAction::SeekMarker(
                kind,
                match selection {
                    MarkerSelection::Next => MarkerSeek::Next,
                    MarkerSelection::Previous => MarkerSeek::Previous,
                    MarkerSelection::Name => MarkerSeek::Name(text.map(ClrString::from)),
                    MarkerSelection::Index => MarkerSeek::Index(marker_index(value?)?),
                },
            ),
            Self::Sync { all, start } => sync_command(player, text, all, start)?,
        })
    }
}

fn axis_number_command(
    player: &Player,
    binding: &ActionBinding,
    parameter: AxisParameter,
    relative: bool,
) -> Option<PlaybackAction> {
    let setting = binding.axis_number()?;
    let axis = setting
        .axis
        .filter(|axis| player.axes.iter().any(|model| model.id == *axis))?;
    Some(PlaybackAction::SetAxisParameter {
        axis,
        parameter,
        value: setting.value,
        relative,
    })
}

fn axis_transition_command(
    player: &Player,
    binding: &ActionBinding,
    relative: bool,
) -> Option<PlaybackAction> {
    let setting = binding.axis_number()?;
    let axis = setting
        .axis
        .filter(|axis| player.axes.iter().any(|model| model.id == *axis))?;
    Some(PlaybackAction::AxisTransition {
        axis,
        target: if relative {
            setting.value.clamp(-1.0, 1.0)
        } else {
            setting.value.clamp(0.0, 1.0)
        },
        duration: setting.duration.unwrap_or_default().max(0.0),
        relative,
    })
}

fn curve_points_command(player: &Player, binding: &ActionBinding) -> Option<PlaybackAction> {
    let setting = binding.axis_curve_points()?;
    let axis = setting
        .axis
        .filter(|axis| player.axes.iter().any(|model| model.id == *axis))?;
    if !setting.valid() {
        return None;
    }
    Some(PlaybackAction::SetMotionCurvePoints {
        axis,
        points: setting.points.clone(),
        shape: Some((setting.duration, setting.interpolation)),
    })
}

fn smart_limit_points_command(player: &Player, binding: &ActionBinding) -> Option<PlaybackAction> {
    let setting = binding.axis_limit_points()?;
    let axis = setting
        .axis
        .filter(|axis| player.axes.iter().any(|model| model.id == *axis))?;
    if !LimitPoint::valid_curve(&setting.points) {
        return None;
    }
    Some(PlaybackAction::AxisControl {
        axis,
        control: AxisControl::SmartLimitPoints(setting.points.clone()),
    })
}

fn skip_gap_command(player: &Player, binding: &ActionBinding) -> Option<PlaybackAction> {
    let setting = binding.axis_number();
    let axes = match setting.and_then(|setting| setting.axis) {
        Some(axis) if player.axes.iter().any(|model| model.id == axis) => Some(vec![axis]),
        Some(_) => return None,
        None => None,
    };
    Some(PlaybackAction::SkipGap {
        axes,
        minimum: setting.map_or(2.0, |setting| setting.value).max(0.0),
    })
}

/// A live axis gesture drives either the axis value or its provider blend.
fn drive_axis_command(
    player: &Player,
    text: Option<&str>,
    gesture: ShortcutGesture,
    drive_value: bool,
) -> Option<PlaybackAction> {
    let axis = player.axes[axis_index(player, text)?].id;
    let ShortcutGesture::Axis {
        value_or_delta_bits,
        delta_time_bits,
        is_absolute,
    } = gesture
    else {
        return None;
    };
    let value = f64::from_bits(value_or_delta_bits);
    let duration = f64::from_bits(delta_time_bits);
    if !value.is_finite() || !duration.is_finite() || duration < 0.0 {
        return None;
    }
    Some(if drive_value {
        PlaybackAction::AxisTransition {
            axis,
            target: value,
            duration,
            relative: !is_absolute,
        }
    } else {
        PlaybackAction::SetAxisParameter {
            axis,
            parameter: AxisParameter::ProviderBlend,
            value,
            relative: !is_absolute,
        }
    })
}

fn sync_command(
    player: &Player,
    text: Option<&str>,
    all: bool,
    start: bool,
) -> Option<PlaybackAction> {
    let axes = if all {
        None
    } else {
        Some(vec![player.axes[axis_index(player, text)?].id])
    };
    Some(if start {
        PlaybackAction::Sync { axes }
    } else {
        PlaybackAction::CancelSync { axes }
    })
}
