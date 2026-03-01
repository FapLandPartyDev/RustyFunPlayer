use std::time::Duration;

use gpui::Task;
use rfp_core::math::{lerp, unlerp};
use serde::{Deserialize, Serialize};

use super::InputOwner;

pub(super) const PERIOD: Duration = Duration::from_millis(100);

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum OffsetMode {
    Absolute,
    AbsoluteJoystick,
}

impl OffsetMode {
    pub const ALL: [Self; 2] = [Self::Absolute, Self::AbsoluteJoystick];

    /// The name of the mode in the original settings.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Absolute => "Absolute",
            Self::AbsoluteJoystick => "AbsoluteJoystick",
        }
    }

    pub fn label(self) -> String {
        let tr = crate::i18n::tr();
        match self {
            Self::Absolute => tr.msg_shortcut_offset_absolute(),
            Self::AbsoluteJoystick => tr.msg_shortcut_offset_joystick(),
        }
    }

    pub fn amount(self, value: f64, speed: f64, invert: bool) -> f64 {
        let scaled = match self {
            Self::Absolute => value,
            Self::AbsoluteJoystick if value > 0.5 => lerp(0.0, 1.0, unlerp(0.5, 1.0, value)),
            Self::AbsoluteJoystick if value < 0.5 => lerp(0.0, -1.0, unlerp(0.5, 0.0, value)),
            Self::AbsoluteJoystick => 0.0,
        };
        scaled * speed * if invert { -1.0 } else { 1.0 }
    }
}

pub(super) struct OffsetRepeat {
    pub amount: f64,
    pub owner: InputOwner,
    pub _task: Task<()>,
}

#[cfg(test)]
mod tests {
    use super::OffsetMode;

    #[test]
    fn offsets_match_the_original_center_and_inversion() {
        for (mode, value, invert, expected) in [
            (OffsetMode::Absolute, 0.0, false, 0.0_f64),
            (OffsetMode::Absolute, 0.25, false, 0.125),
            (OffsetMode::Absolute, 0.25, true, -0.125),
            (OffsetMode::AbsoluteJoystick, 0.0, false, -0.5),
            (OffsetMode::AbsoluteJoystick, 0.25, false, -0.25),
            (OffsetMode::AbsoluteJoystick, 0.5, false, 0.0),
            (OffsetMode::AbsoluteJoystick, 0.75, false, 0.25),
            (OffsetMode::AbsoluteJoystick, 1.0, true, -0.5),
        ] {
            assert_eq!(
                mode.amount(value, 0.5, invert).to_bits(),
                expected.to_bits()
            );
        }
    }
}
