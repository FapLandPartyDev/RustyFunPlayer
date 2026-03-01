//! The registered native shortcut actions and their catalog.

use std::{collections::BTreeMap, sync::OnceLock};

use rfp_adapters::{
    playback::{AxisFlag, AxisParameter, LoopEndpoint},
    plugin_host::{ShortcutActionInfo, ShortcutGestureKind},
    sources::{
        internal::{PlaylistMode, playlist::Direction},
        media_server::ServerKind,
    },
};
use rfp_core::playback::{BypassTarget, MarkerKind, SyncReason};

use super::{Action, DEBUG_LOG, FlagTarget, MarkerSelection, PlaylistAction, ServerAction};
use crate::app::{
    ConnectionCommand,
    settings::SourceKind,
    shortcuts::{
        Text,
        choices::ChoiceSetting,
        provider_shortcuts::{self, ProviderNumeric},
    },
};
use crate::i18n::L10nLanguage;

fn server_actions() -> impl Iterator<Item = (String, Action)> {
    ServerKind::ALL.into_iter().flat_map(|kind| {
        let (key, select, refresh) = match kind {
            ServerKind::Plex => ("PlexToken::Set", "Client::SetByName", "RefreshClients"),
            _ => ("ApiKey::Set", "Device::SetByName", "RefreshDevices"),
        };
        [
            ("ServerBaseUri::Set", ServerAction::Endpoint),
            (key, ServerAction::Key),
            (select, ServerAction::Select),
            (refresh, ServerAction::Refresh),
        ]
        .into_iter()
        .map(move |(name, action)| {
            (
                format!("{}::{name}", kind.label()),
                Action::Server(kind, action),
            )
        })
    })
}

const ACTIONS: &[(&str, Action)] = &[
    (DEBUG_LOG, Action::DebugLog),
    ("MPV::Arguments::Set", Action::SetMpvArguments),
    ("OFS::Uri::Set", Action::SetOfsEndpoint),
    (
        "VLC::Endpoint::Set",
        Action::SetRemoteEndpoint(SourceKind::Vlc),
    ),
    (
        "MPC-HC::Endpoint::Set",
        Action::SetRemoteEndpoint(SourceKind::Mpc),
    ),
    (
        "Whirligig::Endpoint::Set",
        Action::SetRemoteEndpoint(SourceKind::Whirligig),
    ),
    (
        "DeoVR::Endpoint::Set",
        Action::SetRemoteEndpoint(SourceKind::DeoVr),
    ),
    (
        "HereSphere::Endpoint::Set",
        Action::SetRemoteEndpoint(SourceKind::HereSphere),
    ),
    (
        "Internal::Shuffle::Set",
        Action::InternalMode {
            mode: PlaylistMode::Shuffle,
            toggle: false,
        },
    ),
    (
        "Internal::Shuffle::Toggle",
        Action::InternalMode {
            mode: PlaylistMode::Shuffle,
            toggle: true,
        },
    ),
    (
        "Internal::Looping::Set",
        Action::InternalMode {
            mode: PlaylistMode::Looping,
            toggle: false,
        },
    ),
    (
        "Internal::Looping::Toggle",
        Action::InternalMode {
            mode: PlaylistMode::Looping,
            toggle: true,
        },
    ),
    (
        "Internal::LoadAdditionalScripts::Set",
        Action::InternalMode {
            mode: PlaylistMode::LoadAdditionalScripts,
            toggle: false,
        },
    ),
    (
        "Internal::LoadAdditionalScripts::Toggle",
        Action::InternalMode {
            mode: PlaylistMode::LoadAdditionalScripts,
            toggle: true,
        },
    ),
    (
        "Internal::Playlist::Clear",
        Action::InternalPlaylist(PlaylistAction::Clear),
    ),
    (
        "Internal::Playlist::Prev",
        Action::InternalPlaylist(PlaylistAction::Step(Direction::Previous)),
    ),
    (
        "Internal::Playlist::Next",
        Action::InternalPlaylist(PlaylistAction::Step(Direction::Next)),
    ),
    (
        "Internal::Playlist::PlayByIndex",
        Action::InternalPlaylist(PlaylistAction::Index),
    ),
    (
        "Internal::Playlist::PlayByName",
        Action::InternalPlaylist(PlaylistAction::Name),
    ),
    (
        "MotionProvider::Pattern::Pattern::Set",
        Action::SetAxisChoice(ChoiceSetting::Pattern),
    ),
    (
        "MotionProvider::Looping Script::Interpolation::Set",
        Action::SetAxisChoice(ChoiceSetting::LoopingScriptInterpolation),
    ),
    (
        "MotionProvider::Looping Script::Script::Set",
        Action::LoadLoopingScript,
    ),
    (
        "MotionProvider::Custom Curve::InterpolationType::Set",
        Action::SetAxisChoice(ChoiceSetting::CurveInterpolation),
    ),
    (
        "MotionProvider::Custom Curve::Duration::Set",
        Action::ProviderNumeric(ProviderNumeric::CurveDuration),
    ),
    (
        "MotionProvider::Custom Curve::IsLooping::Set",
        Action::SetFlag(
            FlagTarget::CurveLooping,
            L10nLanguage::msg_shortcut_enable_looping,
        ),
    ),
    (
        "MotionProvider::Custom Curve::IsLooping::Toggle",
        Action::ToggleFlag(FlagTarget::CurveLooping),
    ),
    (
        "MotionProvider::Custom Curve::Reset",
        Action::SetFlag(
            FlagTarget::CurveReset,
            L10nLanguage::msg_shortcut_flag_request_sync,
        ),
    ),
    (
        "MotionProvider::Custom Curve::Points::Set",
        Action::SetCurvePoints,
    ),
    (
        "MotionProvider::Random::Octaves::Set",
        Action::ProviderNumeric(ProviderNumeric::Octaves),
    ),
    (
        "MotionProvider::Random::Persistence::Set",
        Action::ProviderNumeric(ProviderNumeric::Persistence),
    ),
    (
        "MotionProvider::Random::Lacunarity::Set",
        Action::ProviderNumeric(ProviderNumeric::Lacunarity),
    ),
    ("Script::SkipGap", Action::SkipScriptGap),
    (
        "Axis::InterpolationType::Set",
        Action::SetAxisChoice(ChoiceSetting::Interpolation),
    ),
    (
        "Axis::SmartLimitInputAxis::Set",
        Action::SetAxisChoice(ChoiceSetting::SmartLimitInput),
    ),
    (
        "Axis::SmartLimitMode::Set",
        Action::SetAxisChoice(ChoiceSetting::SmartLimitMode),
    ),
    ("Axis::SmartLimitPoints::Set", Action::SetSmartLimitPoints),
    (
        "Axis::LinkAxis::Set",
        Action::SetAxisChoice(ChoiceSetting::ScriptLink),
    ),
    (
        "Axis::MotionProvider::Set",
        Action::SetAxisChoice(ChoiceSetting::MotionProvider),
    ),
    (
        "Axis::UpdateMotionProviderWithAxis::Set",
        Action::SetAxisChoice(ChoiceSetting::MotionProviderInput),
    ),
    (
        "Axis::Value::Set",
        Action::AxisTransition { relative: false },
    ),
    (
        "Axis::Value::Offset",
        Action::AxisTransition { relative: true },
    ),
    ("Axis::Value::Drive", Action::DriveAxisValue),
    (
        "Axis::MotionProviderBlend::Drive",
        Action::DriveProviderBlend,
    ),
    ("Axis::Script::Load", Action::LoadScript),
    ("Axis::ClearScript", Action::ClearAxisScript),
    ("Axis::ReloadScript", Action::ReloadAxisScript),
    (
        "Axis::Sync",
        Action::Sync {
            all: false,
            start: true,
        },
    ),
    (
        "Axis::Sync::Cancel",
        Action::Sync {
            all: false,
            start: false,
        },
    ),
    (
        "Axis::SyncAll",
        Action::Sync {
            all: true,
            start: true,
        },
    ),
    (
        "Axis::SyncAll::Cancel",
        Action::Sync {
            all: true,
            start: false,
        },
    ),
    (
        "Media::Chapter::SeekToNext",
        Action::SeekMarker(MarkerKind::Chapter, MarkerSelection::Next),
    ),
    (
        "Media::Chapter::SeekToPrev",
        Action::SeekMarker(MarkerKind::Chapter, MarkerSelection::Previous),
    ),
    (
        "Media::Chapter::SeekToByIndex",
        Action::SeekMarker(MarkerKind::Chapter, MarkerSelection::Index),
    ),
    (
        "Media::Chapter::SeekToByName",
        Action::SeekMarker(MarkerKind::Chapter, MarkerSelection::Name),
    ),
    (
        "Media::Bookmark::SeekToNext",
        Action::SeekMarker(MarkerKind::Bookmark, MarkerSelection::Next),
    ),
    (
        "Media::Bookmark::SeekToPrev",
        Action::SeekMarker(MarkerKind::Bookmark, MarkerSelection::Previous),
    ),
    (
        "Media::Bookmark::SeekToByIndex",
        Action::SeekMarker(MarkerKind::Bookmark, MarkerSelection::Index),
    ),
    (
        "Media::Bookmark::SeekToByName",
        Action::SeekMarker(MarkerKind::Bookmark, MarkerSelection::Name),
    ),
    ("Media::PlayPause::Toggle", Action::PlayPause),
    ("Media::PlayPause::Set", Action::SetPlaying),
    ("Media::Path::Set", Action::SetMediaPath),
    ("Shortcut::Enabled::Set", Action::SetShortcutEnabled),
    ("Shortcut::Enabled::Toggle", Action::ToggleShortcutEnabled),
    ("Sync::Duration::Set", Action::SetSyncDuration),
    (
        "Sync::SyncOnMediaResourceChanged::Set",
        Action::SetSyncReasons {
            reasons: &[SyncReason::MediaResourceChanged],
            label: L10nLanguage::msg_shortcut_flag_sync_media_resource,
        },
    ),
    (
        "Sync::SyncOnScriptResourceChanged::Set",
        Action::SetSyncReasons {
            reasons: &[SyncReason::ScriptResourceChanged],
            label: L10nLanguage::msg_shortcut_flag_sync_script_resource,
        },
    ),
    (
        "Sync::SyncOnMediaPlayPause::Set",
        Action::SetSyncReasons {
            reasons: &[SyncReason::MediaPlay, SyncReason::MediaPause],
            label: L10nLanguage::msg_shortcut_flag_sync_play_pause,
        },
    ),
    (
        "Sync::SyncOnSeek::Set",
        Action::SetSyncReasons {
            reasons: &[SyncReason::MediaSeek],
            label: L10nLanguage::msg_shortcut_flag_sync_seek,
        },
    ),
    (
        "Sync::SyncOnAutoHomeStartEnd::Set",
        Action::SetSyncReasons {
            reasons: &[SyncReason::AutoHomeEnd],
            label: L10nLanguage::msg_shortcut_flag_sync_auto_home,
        },
    ),
    (
        "Media::AutoSkipToScriptStartEnabled::Set",
        Action::SetAutoSkip,
    ),
    (
        "Media::AutoSkipToScriptStartEnabled::Toggle",
        Action::ToggleAutoSkip,
    ),
    (
        "Media::AutoSkipToScriptStartOffset::Set",
        Action::SetAutoSkipOffset,
    ),
    ("Media::Speed::Set", Action::Speed { relative: false }),
    ("Media::Speed::Offset", Action::Speed { relative: true }),
    ("Media::Loop::CycleSetStartEnd", Action::CycleLoop),
    ("Media::Loop::Clear", Action::ClearLoop),
    (
        "Media::Loop::Set",
        Action::SetLoopBounds { relative: false },
    ),
    (
        "Media::Loop::Set::FromMediaPositionOffset",
        Action::SetLoopBounds { relative: true },
    ),
    ("Media::Loop::Set::FromCurrentChapter", Action::LoopChapter),
    (
        "Media::Loop::Start::Set::FromMediaPosition",
        Action::LoopStartHere,
    ),
    (
        "Media::Loop::End::Set::FromMediaPosition",
        Action::LoopEndHere,
    ),
    (
        "Media::Loop::Start::Set",
        Action::SetLoopPosition(LoopEndpoint::Start),
    ),
    (
        "Media::Loop::End::Set",
        Action::SetLoopPosition(LoopEndpoint::End),
    ),
    (
        "Media::ScriptOffset::Set",
        Action::ScriptOffset { relative: false },
    ),
    (
        "Media::ScriptOffset::Offset",
        Action::ScriptOffset { relative: true },
    ),
    (
        "Media::Position::Time::Set",
        Action::SeekTime { offset: false },
    ),
    (
        "Media::Position::Time::Offset",
        Action::SeekTime { offset: true },
    ),
    (
        "Media::Position::Percent::Set",
        Action::SeekPercent { offset: false },
    ),
    (
        "Media::Position::Percent::Offset",
        Action::SeekPercent { offset: true },
    ),
    (
        "Media::Position::SkipToScriptStart",
        Action::SeekScriptStart,
    ),
];

const FLAGS: &[(&str, &str, Text, FlagTarget)] = &[
    (
        "Axis::Bypass::All::Set",
        "Axis::Bypass::All::Toggle",
        L10nLanguage::msg_shortcut_flag_bypass_all,
        FlagTarget::Bypass(BypassTarget::All),
    ),
    (
        "Axis::Bypass::Script::Set",
        "Axis::Bypass::Script::Toggle",
        L10nLanguage::msg_shortcut_flag_bypass_script,
        FlagTarget::Bypass(BypassTarget::Script),
    ),
    (
        "Axis::Bypass::MotionProvider::Set",
        "Axis::Bypass::MotionProvider::Toggle",
        L10nLanguage::msg_shortcut_flag_bypass_motion_provider,
        FlagTarget::Bypass(BypassTarget::MotionProvider),
    ),
    (
        "Axis::Bypass::Transition::Set",
        "Axis::Bypass::Transition::Toggle",
        L10nLanguage::msg_shortcut_flag_bypass_transition,
        FlagTarget::Bypass(BypassTarget::Transition),
    ),
    (
        "Axis::Lock::Set",
        "Axis::Lock::Toggle",
        L10nLanguage::msg_shortcut_flag_lock_axis,
        FlagTarget::Axis(AxisFlag::LockScript),
    ),
    (
        "Axis::InvertScript::Set",
        "Axis::InvertScript::Toggle",
        L10nLanguage::msg_shortcut_flag_invert_script,
        FlagTarget::Axis(AxisFlag::InvertScript),
    ),
    (
        "Axis::LinkPriority::Set",
        "Axis::LinkPriority::Toggle",
        L10nLanguage::msg_shortcut_flag_link_priority,
        FlagTarget::LinkPriority,
    ),
    (
        "Axis::SpeedLimitEnabled::Set",
        "Axis::SpeedLimitEnabled::Toggle",
        L10nLanguage::msg_shortcut_flag_speed_limit_enabled,
        FlagTarget::Axis(AxisFlag::SpeedLimit),
    ),
    (
        "Axis::AutoHomeEnabled::Set",
        "Axis::AutoHomeEnabled::Toggle",
        L10nLanguage::msg_shortcut_flag_auto_home_enabled,
        FlagTarget::Axis(AxisFlag::AutoHome),
    ),
    (
        "Axis::AutoHomeInsideScript::Set",
        "Axis::AutoHomeInsideScript::Toggle",
        L10nLanguage::msg_shortcut_flag_auto_home_inside_script,
        FlagTarget::Axis(AxisFlag::AutoHomeInsideScript),
    ),
    (
        "Axis::MotionProviderFillGaps::Set",
        "Axis::MotionProviderFillGaps::Toggle",
        L10nLanguage::msg_shortcut_flag_fill_gaps,
        FlagTarget::Axis(AxisFlag::FillGaps),
    ),
    (
        "Axis::UpdateMotionProviderWhenPaused::Set",
        "Axis::UpdateMotionProviderWhenPaused::Toggle",
        L10nLanguage::msg_shortcut_flag_update_when_paused,
        FlagTarget::Axis(AxisFlag::UpdateWhenPaused),
    ),
    (
        "Axis::UpdateMotionProviderWithoutScript::Set",
        "Axis::UpdateMotionProviderWithoutScript::Toggle",
        L10nLanguage::msg_shortcut_flag_update_without_script,
        FlagTarget::Axis(AxisFlag::UpdateWithoutScript),
    ),
    (
        "Axis::LockAll::Set",
        "Axis::LockAll::Toggle",
        L10nLanguage::msg_shortcut_flag_lock_axes,
        FlagTarget::AllLocks,
    ),
];

const AXIS_PARAMETERS: &[(&str, &str, AxisParameter)] = &[
    (
        "Axis::ScriptOffset::Set",
        "Axis::ScriptOffset::Offset",
        AxisParameter::ScriptOffset,
    ),
    (
        "Axis::ScriptScale::Set",
        "Axis::ScriptScale::Offset",
        AxisParameter::ScriptScale,
    ),
    (
        "Axis::SmartLimitTargetValue::Set",
        "Axis::SmartLimitTargetValue::Offset",
        AxisParameter::SmartLimitTarget,
    ),
    (
        "Axis::SpeedLimitUnitsPerSecond::Set",
        "Axis::SpeedLimitUnitsPerSecond::Offset",
        AxisParameter::SpeedLimitUnitsPerSecond,
    ),
    (
        "Axis::SpeedLimitSecondsPerUnit::Set",
        "Axis::SpeedLimitSecondsPerUnit::Offset",
        AxisParameter::SpeedLimitSecondsPerUnit,
    ),
    (
        "Axis::AutoHomeDelay::Set",
        "Axis::AutoHomeDelay::Offset",
        AxisParameter::HomeDelay,
    ),
    (
        "Axis::AutoHomeDuration::Set",
        "Axis::AutoHomeDuration::Offset",
        AxisParameter::HomeDuration,
    ),
    (
        "Axis::AutoHomeTargetValue::Set",
        "Axis::AutoHomeTargetValue::Offset",
        AxisParameter::HomeTarget,
    ),
    (
        "Axis::MotionProviderBlend::Set",
        "Axis::MotionProviderBlend::Offset",
        AxisParameter::ProviderBlend,
    ),
    (
        "Axis::MotionProviderMinimumGapDuration::Set",
        "Axis::MotionProviderMinimumGapDuration::Offset",
        AxisParameter::ProviderMinimumGap,
    ),
];

type Catalog = BTreeMap<String, (Action, ShortcutActionInfo)>;

pub(in crate::app::shortcuts) fn catalog() -> &'static Catalog {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    CATALOG.get_or_init(|| {
        ACTIONS
            .iter()
            .copied()
            .chain(FLAGS.iter().flat_map(|&(set, toggle, label, target)| {
                [
                    (set, Action::SetFlag(target, label)),
                    (toggle, Action::ToggleFlag(target)),
                ]
            }))
            .chain(
                AXIS_PARAMETERS
                    .iter()
                    .flat_map(|&(set, offset, parameter)| {
                        [
                            (
                                set,
                                Action::AxisNumber {
                                    parameter,
                                    relative: false,
                                },
                            ),
                            (
                                offset,
                                Action::AxisNumber {
                                    parameter,
                                    relative: true,
                                },
                            ),
                        ]
                    }),
            )
            .chain(
                provider_shortcuts::actions()
                    .map(|(name, action)| (name, Action::ProviderParameter(action))),
            )
            .map(|(name, action)| (name.to_owned(), action))
            .chain(server_actions())
            .chain(SourceKind::ALL.into_iter().flat_map(|source| {
                ConnectionCommand::ALL.into_iter().map(move |command| {
                    let name = format!("{}::Connection::{}", source.label(), command.name());
                    (name, Action::SourceConnection(source, command))
                })
            }))
            .chain(
                SourceKind::ALL
                    .into_iter()
                    .filter(|source| source.supports_auto_connect())
                    .flat_map(|source| {
                        [("Set", false), ("Toggle", true)].into_iter().map(
                            move |(operation, toggle)| {
                                (
                                    format!("{}::AutoConnectEnabled::{operation}", source.label()),
                                    Action::SourceAutoConnect { source, toggle },
                                )
                            },
                        )
                    }),
            )
            .map(|(name, action)| {
                (
                    name.clone(),
                    (
                        action,
                        ShortcutActionInfo {
                            name,
                            setting: action.setting(),
                            gesture: Some(match action {
                                Action::DriveAxisValue | Action::DriveProviderBlend => {
                                    ShortcutGestureKind::Axis
                                }
                                Action::ProviderParameter(action) if action.uses_axis_gesture() => {
                                    ShortcutGestureKind::Axis
                                }
                                _ => ShortcutGestureKind::Empty,
                            }),
                        },
                    ),
                )
            })
            .collect()
    })
}
