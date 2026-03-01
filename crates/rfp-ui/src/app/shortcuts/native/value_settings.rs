//! How each action name's value is edited, labelled and validated.

use rfp_adapters::{
    plugin_host::NumericActionSetting,
    sources::{internal::PlaylistMode, media_server::ServerKind},
};
use rfp_core::playback::MarkerKind;

use super::{Action, FlagTarget, MarkerSelection, PlaylistAction, ServerAction, catalog::catalog};
use crate::app::shortcuts::{Text, choices::ChoiceSetting, provider_shortcuts::ProviderNumeric};
use crate::i18n::{L10nLanguage, tr};

pub(in crate::app::shortcuts) fn server_key_label(name: &str) -> Option<Text> {
    match catalog().get(name)?.0 {
        Action::Server(ServerKind::Plex, ServerAction::Key) => {
            Some(L10nLanguage::msg_shortcut_token)
        }
        Action::Server(_, ServerAction::Key) => Some(L10nLanguage::msg_shortcut_api_key),
        _ => None,
    }
}

/// The numeric setting of a native action in the current language.
pub(in crate::app::shortcuts) fn numeric_setting(name: &str) -> Option<NumericActionSetting> {
    catalog().get(name)?.0.setting()
}

pub(in crate::app::shortcuts) fn server_endpoint_setting(name: &str) -> bool {
    matches!(
        catalog().get(name),
        Some((Action::Server(_, ServerAction::Endpoint), _))
    )
}

pub(in crate::app::shortcuts) fn auto_skip_offset_hint() -> String {
    tr().msg_shortcut_auto_skip_hint()
}

#[derive(Clone)]
pub(in crate::app::shortcuts) struct TextSetting {
    pub label: String,
    pub hint: Option<String>,
    pub targeted: bool,
}

pub(in crate::app::shortcuts) fn text_setting(name: &str) -> Option<TextSetting> {
    let tr = tr();
    if crate::app::output::OutputCommand::is_serial_port_setting(name) {
        return Some(TextSetting {
            label: tr.msg_shortcut_device_id(),
            hint: None,
            targeted: false,
        });
    }
    if let Some((label, hint)) = crate::app::output::OutputCommand::endpoint_setting(name) {
        return Some(TextSetting {
            label: label.into(),
            hint: hint.map(Into::into),
            targeted: false,
        });
    }
    let action = catalog().get(name)?.0;
    let (label, hint) = match action {
        Action::LoadScript => (
            tr.msg_shortcut_absolute_script_path(),
            Some(tr.msg_shortcut_script_path_hint()),
        ),
        Action::LoadLoopingScript => (tr.msg_shortcut_script_path(), None),
        Action::SetMediaPath => (tr.msg_shortcut_media_path(), None),
        Action::SetMpvArguments => (tr.msg_shortcut_arguments(), None),
        Action::SetOfsEndpoint => (tr.msg_shortcut_uri(), Some(tr.msg_shortcut_uri_hint())),
        Action::SetRemoteEndpoint(_) => (
            tr.msg_shortcut_endpoint(),
            Some(tr.msg_shortcut_endpoint_hint()),
        ),
        Action::Server(_, ServerAction::Endpoint) => (
            tr.msg_shortcut_endpoint(),
            Some(tr.msg_shortcut_server_endpoint_hint()),
        ),
        Action::Server(ServerKind::Plex, ServerAction::Select) => {
            (tr.msg_shortcut_account_name(), None)
        }
        Action::Server(_, ServerAction::Select) => (tr.msg_shortcut_name(), None),
        Action::ToggleShortcutEnabled => (tr.msg_shortcut_target_shortcut_name(), None),
        Action::InternalPlaylist(PlaylistAction::Name) => (tr.msg_shortcut_file_name_path(), None),
        Action::SeekMarker(MarkerKind::Chapter, MarkerSelection::Name) => {
            (tr.msg_shortcut_chapter_name(), None)
        }
        Action::SeekMarker(MarkerKind::Bookmark, MarkerSelection::Name) => {
            (tr.msg_shortcut_bookmark_name(), None)
        }
        _ => return None,
    };
    Some(TextSetting {
        label,
        hint,
        targeted: matches!(action, Action::LoadLoopingScript),
    })
}

pub(in crate::app::shortcuts) fn integer_setting(name: &str) -> bool {
    matches!(
        catalog().get(name),
        Some((
            Action::SeekMarker(_, MarkerSelection::Index)
                | Action::ProviderNumeric(ProviderNumeric::Octaves)
                | Action::InternalPlaylist(PlaylistAction::Index),
            _
        ))
    )
}

pub(in crate::app::shortcuts) fn axis_setting(name: &str) -> bool {
    if crate::app::output::OutputCommand::is_handy_source_axis_setting(name) {
        return true;
    }
    match catalog().get(name).map(|(action, _)| action) {
        Some(Action::ToggleFlag(target)) => !matches!(target, FlagTarget::AllLocks),
        Some(Action::ProviderParameter(action)) => action.uses_axis_gesture(),
        Some(
            Action::Sync { all: false, .. }
            | Action::ClearAxisScript
            | Action::ReloadAxisScript
            | Action::DriveAxisValue
            | Action::DriveProviderBlend,
        ) => true,
        _ => false,
    }
}

pub(in crate::app::shortcuts) fn axis_flag_label(name: &str) -> Option<Text> {
    match catalog().get(name)?.0 {
        Action::SetFlag(target, label) if !matches!(target, FlagTarget::AllLocks) => Some(label),
        _ => None,
    }
}

pub(in crate::app::shortcuts) fn axis_flag_default(name: &str) -> bool {
    matches!(
        catalog().get(name),
        Some((Action::SetFlag(FlagTarget::CurveReset, _), _))
    )
}

pub(in crate::app::shortcuts) fn source_auto_connect_setting(name: &str) -> bool {
    matches!(
        catalog().get(name),
        Some((Action::SourceAutoConnect { toggle: false, .. }, _))
    )
}

pub(in crate::app::shortcuts) fn boolean_label(name: &str) -> Option<Text> {
    if crate::app::output::OutputCommand::is_auto_connect_setting(name) {
        return Some(L10nLanguage::msg_shortcut_enable_auto_connect);
    }
    match catalog().get(name)?.0 {
        Action::SetPlaying => Some(L10nLanguage::msg_common_play),
        Action::SetAutoSkip => Some(L10nLanguage::msg_shortcut_auto_skip_enabled),
        Action::SourceAutoConnect { toggle: false, .. } => {
            Some(L10nLanguage::msg_shortcut_enable_auto_connect)
        }
        Action::InternalMode {
            mode,
            toggle: false,
        } => Some(match mode {
            PlaylistMode::Shuffle => L10nLanguage::msg_shortcut_enable_shuffle,
            PlaylistMode::Looping => L10nLanguage::msg_shortcut_enable_looping,
            PlaylistMode::LoadAdditionalScripts => {
                L10nLanguage::msg_shortcut_enable_load_additional_scripts
            }
        }),
        Action::SetFlag(FlagTarget::AllLocks, label) | Action::SetSyncReasons { label, .. } => {
            Some(label)
        }
        _ => None,
    }
}

pub(in crate::app::shortcuts) fn axis_choice_setting(name: &str) -> Option<ChoiceSetting> {
    match catalog().get(name)?.0 {
        Action::SetAxisChoice(kind) => Some(kind),
        _ => None,
    }
}

pub(in crate::app::shortcuts) fn curve_points_setting(name: &str) -> bool {
    matches!(catalog().get(name), Some((Action::SetCurvePoints, _)))
}

pub(in crate::app::shortcuts) fn axis_limit_points_setting(name: &str) -> bool {
    matches!(catalog().get(name), Some((Action::SetSmartLimitPoints, _)))
}

pub(in crate::app::shortcuts) fn axis_number_setting(name: &str) -> bool {
    if crate::app::output::OutputCommand::is_range_setting(name) {
        return true;
    }
    match catalog().get(name).map(|(action, _)| action) {
        Some(
            Action::AxisNumber { .. }
            | Action::AxisTransition { .. }
            | Action::SkipScriptGap
            | Action::ProviderNumeric(_),
        ) => true,
        Some(Action::ProviderParameter(action)) => !action.uses_axis_gesture(),
        _ => false,
    }
}

pub(in crate::app::shortcuts) fn axis_duration_setting(name: &str) -> bool {
    matches!(
        catalog().get(name),
        Some((Action::AxisTransition { .. }, _))
    )
}

pub(in crate::app::shortcuts) fn axis_target_setting(name: &str) -> (String, Option<String>) {
    let tr = tr();
    if name == "Script::SkipGap" {
        (
            tr.msg_shortcut_target(),
            Some(tr.msg_shortcut_skip_gap_hint()),
        )
    } else {
        (tr.msg_shortcut_target_axis(), None)
    }
}

pub(in crate::app::shortcuts) fn duration_setting() -> NumericActionSetting {
    NumericActionSetting {
        label: Some(tr().msg_shortcut_duration()),
        description: None,
        default_value: 0.0,
        minimum: 0.0,
        maximum: f64::MAX,
        interval: 1.0,
        format: Some("{0:F2}s".into()),
    }
}

pub(in crate::app::shortcuts) fn loop_pair(name: &str) -> Option<bool> {
    match catalog().get(name) {
        Some((Action::SetLoopBounds { relative }, _)) => Some(*relative),
        _ => None,
    }
}

pub(in crate::app::shortcuts) fn named_flag_setting(name: &str) -> bool {
    matches!(catalog().get(name), Some((Action::SetShortcutEnabled, _)))
}

pub(in crate::app::shortcuts) fn rejects_numeric_value(name: &str) -> bool {
    matches!(
        catalog().get(name),
        Some((
            Action::Sync { .. }
                | Action::ClearAxisScript
                | Action::ReloadAxisScript
                | Action::ToggleFlag(_)
                | Action::SetFlag(..)
                | Action::AxisNumber { .. }
                | Action::SetAxisChoice(_)
                | Action::SetSmartLimitPoints
                | Action::LoadLoopingScript
                | Action::ProviderNumeric(_)
                | Action::SetCurvePoints
                | Action::ProviderParameter(_)
                | Action::AxisTransition { .. }
                | Action::DriveAxisValue
                | Action::DriveProviderBlend
                | Action::SkipScriptGap
                | Action::SetPlaying
                | Action::SetAutoSkip
                | Action::ToggleAutoSkip
                | Action::SetLoopBounds { .. }
                | Action::SetSyncReasons { .. }
                | Action::SetShortcutEnabled
                | Action::SourceConnection(..)
                | Action::Server(..)
                | Action::SourceAutoConnect { .. }
                | Action::InternalMode { .. }
                | Action::InternalPlaylist(
                    PlaylistAction::Clear | PlaylistAction::Step(_) | PlaylistAction::Name
                ),
            _
        ))
    )
}
