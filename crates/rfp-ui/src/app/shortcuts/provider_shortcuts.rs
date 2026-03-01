//! Original common provider parameters share one typed action implementation.

use rfp_adapters::{
    playback::{PlaybackAction, ProviderParameter},
    plugin_host::{NumericActionSetting, ShortcutGesture},
};
use rfp_core::{
    axis::AxisId,
    playback::providers::{ProviderEdit, ProviderKind, Random},
};

use crate::{app::Player, i18n::L10nLanguage};

use super::{ActionBinding, Text};

#[derive(Clone, Copy)]
pub(super) enum ProviderNumeric {
    CurveDuration,
    Octaves,
    Persistence,
    Lacunarity,
}

impl ProviderNumeric {
    fn metadata(self) -> (Text, f64, f64, f64, Option<&'static str>) {
        match self {
            Self::CurveDuration => (
                L10nLanguage::msg_shortcut_duration,
                1.0,
                60.0,
                1.0,
                Some("{0:F2}s"),
            ),
            Self::Octaves => (
                L10nLanguage::msg_shortcut_octaves,
                1.0,
                f64::from(Random::MAX_REALTIME_OCTAVES),
                1.0,
                Some("{0:F0}"),
            ),
            Self::Persistence => (
                L10nLanguage::msg_shortcut_persistence,
                0.01,
                f64::MAX,
                0.01,
                None,
            ),
            Self::Lacunarity => (L10nLanguage::msg_shortcut_lacunarity, 0.1, 2.0, 0.01, None),
        }
    }

    pub(super) fn setting(self) -> NumericActionSetting {
        let (label, minimum, maximum, interval, format) = self.metadata();
        NumericActionSetting {
            label: Some(label(&crate::i18n::tr())),
            description: None,
            default_value: minimum,
            minimum,
            maximum,
            interval,
            format: format.map(str::to_owned),
        }
    }

    pub(super) fn command(
        self,
        player: &Player,
        binding: &ActionBinding,
    ) -> Option<PlaybackAction> {
        let setting = binding.axis_number()?;
        let axis = setting
            .axis
            .filter(|axis| player.axes.iter().any(|model| model.id == *axis))?;
        let (_, minimum, maximum, _, _) = self.metadata();
        let value = setting.value.clamp(minimum, maximum);
        let edit = match self {
            Self::CurveDuration => ProviderEdit::CurveDuration(value),
            Self::Octaves => ProviderEdit::Octaves(value as i32),
            Self::Persistence => ProviderEdit::Persistence(value),
            Self::Lacunarity => ProviderEdit::Lacunarity(value),
        };
        Some(PlaybackAction::ConfigureMotionProvider { axis, edit })
    }
}

#[derive(Clone, Copy)]
enum Operation {
    Set,
    Offset,
    Drive,
}

#[derive(Clone, Copy)]
pub(super) struct ProviderShortcut {
    provider: ProviderKind,
    parameter: ProviderParameter,
    operation: Operation,
}

macro_rules! parameter_actions {
    ($name:literal, $kind:ident, $parameter:ident, $setting:literal) => {
        [
            (
                concat!("MotionProvider::", $name, "::", $setting, "::Set"),
                ProviderShortcut {
                    provider: ProviderKind::$kind,
                    parameter: ProviderParameter::$parameter,
                    operation: Operation::Set,
                },
            ),
            (
                concat!("MotionProvider::", $name, "::", $setting, "::Offset"),
                ProviderShortcut {
                    provider: ProviderKind::$kind,
                    parameter: ProviderParameter::$parameter,
                    operation: Operation::Offset,
                },
            ),
            (
                concat!("MotionProvider::", $name, "::", $setting, "::Drive"),
                ProviderShortcut {
                    provider: ProviderKind::$kind,
                    parameter: ProviderParameter::$parameter,
                    operation: Operation::Drive,
                },
            ),
        ]
    };
}

macro_rules! provider_actions {
    ($name:literal, $kind:ident) => {
        [
            parameter_actions!($name, $kind, Speed, "Speed"),
            parameter_actions!($name, $kind, Minimum, "Minimum"),
            parameter_actions!($name, $kind, Maximum, "Maximum"),
        ]
    };
}

pub(super) fn actions() -> impl Iterator<Item = (&'static str, ProviderShortcut)> {
    [
        provider_actions!("Custom Curve", CustomCurve),
        provider_actions!("Looping Script", LoopingScript),
        provider_actions!("Pattern", Pattern),
        provider_actions!("Random", Random),
    ]
    .into_iter()
    .flatten()
    .flatten()
}

impl ProviderShortcut {
    pub(super) fn uses_axis_gesture(self) -> bool {
        matches!(self.operation, Operation::Drive)
    }

    pub(super) fn setting(self) -> Option<NumericActionSetting> {
        if self.uses_axis_gesture() {
            return None;
        }
        let relative = matches!(self.operation, Operation::Offset);
        let (minimum, maximum) = match (self.parameter, relative) {
            (ProviderParameter::Speed, false) => (0.01, f64::MAX),
            (ProviderParameter::Speed, true) => (-f64::MAX, f64::MAX),
            (_, false) => (0.0, 1.0),
            (_, true) => (-1.0, 1.0),
        };
        Some(NumericActionSetting {
            label: Some(if relative {
                crate::i18n::tr().msg_shortcut_value_offset()
            } else {
                crate::i18n::tr().msg_shortcut_value()
            }),
            description: None,
            default_value: 0.0_f64.clamp(minimum, maximum),
            minimum,
            maximum,
            interval: 0.01,
            format: Some("{0:P0}".into()),
        })
    }

    pub(super) fn command(
        self,
        player: &Player,
        binding: &ActionBinding,
        gesture: ShortcutGesture,
    ) -> Option<PlaybackAction> {
        let (axis, value, relative) = if self.uses_axis_gesture() {
            let axis = binding.text()?.parse::<AxisId>().ok()?;
            let ShortcutGesture::Axis {
                value_or_delta_bits,
                is_absolute,
                ..
            } = gesture
            else {
                return None;
            };
            (axis, f64::from_bits(value_or_delta_bits), !is_absolute)
        } else {
            let setting = binding.axis_number()?;
            (
                setting.axis?,
                setting.value,
                matches!(self.operation, Operation::Offset),
            )
        };
        player.axes.iter().any(|model| model.id == axis).then_some(
            PlaybackAction::SetProviderParameter {
                axis,
                provider: self.provider,
                parameter: self.parameter,
                value,
                relative,
            },
        )
    }
}
