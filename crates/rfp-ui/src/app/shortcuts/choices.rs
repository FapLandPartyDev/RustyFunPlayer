//! Settings whose second argument comes from the original choice lists.

use rfp_adapters::playback::{AxisInput, PlaybackAction};
use rfp_core::{
    axis::AxisId,
    math::Interpolation,
    playback::{
        AxisControl, ScriptLinkChange, SmartLimitMode,
        providers::{PatternKind, ProviderBank, ProviderEdit},
    },
};

use crate::{app::Player, i18n::tr};

#[derive(Clone, Copy)]
pub(super) enum ChoiceSetting {
    Interpolation,
    SmartLimitInput,
    SmartLimitMode,
    ScriptLink,
    MotionProvider,
    MotionProviderInput,
    Pattern,
    LoopingScriptInterpolation,
    CurveInterpolation,
}

const INTERPOLATIONS: [(&str, Interpolation); 4] = [
    ("Linear", Interpolation::Linear),
    ("Pchip", Interpolation::Pchip),
    ("Makima", Interpolation::Makima),
    ("Step", Interpolation::Step),
];

pub(super) fn interpolation(label: &str) -> Option<Interpolation> {
    INTERPOLATIONS
        .iter()
        .find(|(name, _)| *name == label)
        .map(|(_, mode)| *mode)
}

/// The saved name of an interpolation, as the original choice list has it.
pub(super) fn interpolation_id(mode: Interpolation) -> &'static str {
    INTERPOLATIONS
        .iter()
        .find(|(_, choice)| *choice == mode)
        .map_or(INTERPOLATIONS[0].0, |(name, _)| name)
}

const SMART_MODES: [(&str, SmartLimitMode); 2] = [
    ("Value", SmartLimitMode::Value),
    ("Speed", SmartLimitMode::Speed),
];

const PATTERNS: [(&str, PatternKind); 6] = [
    ("Triangle", PatternKind::Triangle),
    ("Sine", PatternKind::Sine),
    ("DoubleBounce", PatternKind::DoubleBounce),
    ("SharpBounce", PatternKind::SharpBounce),
    ("Saw", PatternKind::Saw),
    ("Square", PatternKind::Square),
];

impl ChoiceSetting {
    pub(super) fn axis_label(self) -> String {
        if matches!(self, Self::ScriptLink) {
            tr().msg_shortcut_source_axis()
        } else {
            tr().msg_shortcut_target_axis()
        }
    }

    pub(super) fn choice_label(self) -> String {
        let tr = tr();
        match self {
            Self::Interpolation => tr.msg_shortcut_interpolation(),
            Self::LoopingScriptInterpolation | Self::CurveInterpolation => {
                tr.msg_shortcut_interpolation_type()
            }
            Self::Pattern => tr.msg_shortcut_pattern(),
            Self::SmartLimitMode => tr.msg_shortcut_smart_limit_mode(),
            Self::MotionProvider => tr.msg_shortcut_motion_provider(),
            Self::ScriptLink => tr.msg_shortcut_target_axis(),
            Self::SmartLimitInput | Self::MotionProviderInput => tr.msg_shortcut_input_axis(),
        }
    }

    /// The shown name of a saved choice. Axes and unknown names show as saved.
    pub(super) fn display(self, choice: &str) -> String {
        let tr = tr();
        let shown = match self {
            Self::Interpolation | Self::LoopingScriptInterpolation | Self::CurveInterpolation => {
                interpolation(choice).map(crate::app::motion::interpolation_name)
            }
            Self::Pattern => {
                PATTERNS
                    .iter()
                    .find(|(name, _)| *name == choice)
                    .and_then(|(_, kind)| match kind {
                        PatternKind::Triangle => Some(tr.msg_shortcut_choice_triangle()),
                        PatternKind::Sine => Some(tr.msg_shortcut_choice_sine()),
                        PatternKind::DoubleBounce => Some(tr.msg_shortcut_choice_double_bounce()),
                        PatternKind::SharpBounce => Some(tr.msg_shortcut_choice_sharp_bounce()),
                        PatternKind::Saw => Some(tr.msg_shortcut_choice_saw()),
                        PatternKind::Square => Some(tr.msg_shortcut_choice_square()),
                        PatternKind::Unknown(_) => None,
                    })
            }
            Self::SmartLimitMode => {
                SMART_MODES
                    .iter()
                    .find(|(name, _)| *name == choice)
                    .map(|(_, mode)| match mode {
                        SmartLimitMode::Value => tr.msg_shortcut_value(),
                        SmartLimitMode::Speed => tr.msg_shortcut_speed(),
                    })
            }
            // The saved names of ProviderBank::NAMES.
            Self::MotionProvider => match choice {
                "Custom Curve" => Some(tr.msg_shortcut_provider_custom_curve()),
                "Looping Script" => Some(tr.msg_shortcut_provider_looping_script()),
                "Pattern" => Some(tr.msg_shortcut_pattern()),
                "Random" => Some(tr.msg_shortcut_provider_random()),
                _ => None,
            },
            _ => None,
        };
        shown.unwrap_or_else(|| choice.to_owned())
    }

    pub(super) fn default_choice(self) -> Option<&'static str> {
        match self {
            Self::Interpolation | Self::LoopingScriptInterpolation | Self::CurveInterpolation => {
                Some(INTERPOLATIONS[0].0)
            }
            Self::Pattern => Some(PATTERNS[0].0),
            Self::SmartLimitMode => Some(SMART_MODES[0].0),
            _ => None,
        }
    }

    pub(super) fn items(self, axes: &[String]) -> Vec<String> {
        match self {
            Self::Interpolation | Self::LoopingScriptInterpolation | Self::CurveInterpolation => {
                INTERPOLATIONS
                    .iter()
                    .map(|(label, _)| (*label).into())
                    .collect()
            }
            Self::Pattern => PATTERNS.iter().map(|(label, _)| (*label).into()).collect(),
            Self::SmartLimitMode => SMART_MODES
                .iter()
                .map(|(label, _)| (*label).into())
                .collect(),
            Self::MotionProvider => ProviderBank::NAMES
                .iter()
                .map(|label| (*label).into())
                .collect(),
            _ => axes.to_vec(),
        }
    }

    pub(super) fn accepts(self, choice: Option<&str>) -> bool {
        match (self, choice) {
            (_, None) => true,
            (
                Self::Interpolation | Self::LoopingScriptInterpolation | Self::CurveInterpolation,
                Some(value),
            ) => INTERPOLATIONS.iter().any(|(label, _)| *label == value),
            (Self::Pattern, Some(value)) => PATTERNS.iter().any(|(label, _)| *label == value),
            (Self::SmartLimitMode, Some(value)) => {
                SMART_MODES.iter().any(|(label, _)| *label == value)
            }
            (Self::MotionProvider, Some(_)) => true,
            (_, Some(value)) => value.parse::<AxisId>().is_ok(),
        }
    }

    pub(super) fn command(
        self,
        player: &Player,
        target: Option<AxisId>,
        choice: Option<&str>,
    ) -> Option<PlaybackAction> {
        let axis = target.filter(|axis| player.axes.iter().any(|model| model.id == *axis))?;
        let control = match self {
            Self::Interpolation | Self::LoopingScriptInterpolation | Self::CurveInterpolation => {
                let value = choice.or_else(|| self.default_choice())?;
                let kind = interpolation(value)?;
                let edit = match self {
                    Self::LoopingScriptInterpolation => ProviderEdit::ScriptInterpolation(kind),
                    Self::CurveInterpolation => ProviderEdit::CurveInterpolation(kind),
                    _ => {
                        return Some(PlaybackAction::AxisControl {
                            axis,
                            control: AxisControl::Interpolation(kind),
                        });
                    }
                };
                return Some(PlaybackAction::ConfigureMotionProvider { axis, edit });
            }
            Self::Pattern => {
                let value = choice.or_else(|| self.default_choice())?;
                let (_, kind) = PATTERNS.iter().find(|(label, _)| *label == value)?;
                return Some(PlaybackAction::ConfigureMotionProvider {
                    axis,
                    edit: ProviderEdit::Pattern(*kind),
                });
            }
            Self::SmartLimitMode => {
                let value = choice.or_else(|| self.default_choice())?;
                let (_, mode) = SMART_MODES.iter().find(|(label, _)| *label == value)?;
                AxisControl::SmartLimitMode(*mode)
            }
            Self::MotionProvider => AxisControl::SelectMotionProvider(
                ProviderBank::recognized_name(choice).map(str::to_owned),
            ),
            Self::SmartLimitInput | Self::MotionProviderInput => {
                return Some(PlaybackAction::SetAxisInput {
                    axis,
                    input: input_axis(player, axis, choice)?,
                    kind: if matches!(self, Self::SmartLimitInput) {
                        AxisInput::SmartLimit
                    } else {
                        AxisInput::MotionProvider
                    },
                });
            }
            Self::ScriptLink => {
                return Some(PlaybackAction::ConfigureScriptLink {
                    axis,
                    change: ScriptLinkChange::Target(input_axis(player, axis, choice)?),
                    preferred: player.preferred_link_script(axis),
                });
            }
        };
        Some(PlaybackAction::AxisControl { axis, control })
    }
}

fn input_axis(player: &Player, axis: AxisId, choice: Option<&str>) -> Option<Option<AxisId>> {
    match choice {
        None => Some(None),
        Some(choice) => {
            let input = choice.parse::<AxisId>().ok()?;
            (input != axis && player.axes.iter().any(|model| model.id == input))
                .then_some(Some(input))
        }
    }
}
