//! The saved shortcut model: gesture triggers, bindings and the values their
//! actions carry.

use super::*;

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(super) enum Trigger {
    #[default]
    ButtonPress,
    ButtonRelease,
    ButtonClick {
        count: u32,
        maximum_interval_ms: u32,
    },
    ButtonHold {
        minimum_duration_ms: u32,
        maximum_duration_ms: i32,
        mode: HoldMode,
    },
    AxisThreshold {
        threshold: f64,
        mode: ThresholdMode,
    },
    AxisOffset {
        mode: OffsetMode,
        speed: f64,
        invert: bool,
    },
    AxisDrive {
        mode: DriveMode,
        invert: bool,
    },
}

impl Trigger {
    pub(super) fn label(self) -> String {
        let tr = crate::i18n::tr();
        match self {
            Self::ButtonPress => tr.msg_shortcut_trigger_button_press(),
            Self::ButtonRelease => tr.msg_shortcut_trigger_button_release(),
            Self::ButtonClick { .. } => tr.msg_shortcut_trigger_button_click(),
            Self::ButtonHold { .. } => tr.msg_shortcut_trigger_button_hold(),
            Self::AxisThreshold { .. } => tr.msg_shortcut_trigger_axis_threshold(),
            Self::AxisDrive { .. } => tr.msg_shortcut_trigger_axis_drive(),
            Self::AxisOffset { .. } => tr.msg_shortcut_trigger_axis_offset(),
        }
    }

    pub(super) fn is_axis(self) -> bool {
        matches!(
            self,
            Self::AxisThreshold { .. } | Self::AxisDrive { .. } | Self::AxisOffset { .. }
        )
    }

    pub(super) fn axis_percentage(mut self) -> Option<f64> {
        self.axis_percentage_mut().copied()
    }

    pub(super) fn axis_percentage_mut(&mut self) -> Option<&mut f64> {
        match self {
            Self::AxisThreshold { threshold, .. } => Some(threshold),
            Self::AxisOffset { speed, .. } => Some(speed),
            _ => None,
        }
    }

    pub(super) fn action_kind(self) -> ShortcutGestureKind {
        if matches!(self, Self::AxisDrive { .. } | Self::AxisOffset { .. }) {
            ShortcutGestureKind::Axis
        } else {
            ShortcutGestureKind::Empty
        }
    }

    pub(super) fn choices(axis: bool) -> &'static [Self] {
        if axis {
            &[
                Self::AxisDrive {
                    mode: DriveMode::Relative,
                    invert: false,
                },
                Self::AxisOffset {
                    mode: OffsetMode::AbsoluteJoystick,
                    speed: 0.1,
                    invert: false,
                },
                Self::AxisThreshold {
                    threshold: 0.5,
                    mode: ThresholdMode::Rising,
                },
            ]
        } else {
            &[
                Self::ButtonPress,
                Self::ButtonRelease,
                Self::ButtonHold {
                    minimum_duration_ms: 1000,
                    maximum_duration_ms: -1,
                    mode: HoldMode::OnRelease,
                },
                Self::ButtonClick {
                    count: 1,
                    maximum_interval_ms: 200,
                },
            ]
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum DriveMode {
    Absolute,
    Relative,
    RelativePositiveOnly,
    RelativeNegativeOnly,
    RelativeJoystick,
}

impl DriveMode {
    pub(super) const ALL: [Self; 5] = [
        Self::Absolute,
        Self::Relative,
        Self::RelativePositiveOnly,
        Self::RelativeNegativeOnly,
        Self::RelativeJoystick,
    ];

    /// The name of the mode in the original settings.
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Absolute => "Absolute",
            Self::Relative => "Relative",
            Self::RelativePositiveOnly => "RelativePositiveOnly",
            Self::RelativeNegativeOnly => "RelativeNegativeOnly",
            Self::RelativeJoystick => "RelativeJoystick",
        }
    }

    pub(super) fn label(self) -> String {
        let tr = crate::i18n::tr();
        match self {
            Self::Absolute => tr.msg_shortcut_drive_absolute(),
            Self::Relative => tr.msg_shortcut_drive_relative(),
            Self::RelativePositiveOnly => tr.msg_shortcut_drive_positive(),
            Self::RelativeNegativeOnly => tr.msg_shortcut_drive_negative(),
            Self::RelativeJoystick => tr.msg_shortcut_drive_joystick(),
        }
    }

    pub(super) fn apply(
        self,
        value: f64,
        delta: f64,
        elapsed: f64,
        invert: bool,
    ) -> Option<ShortcutGesture> {
        let relative = match self {
            Self::Absolute => {
                return Some(ShortcutGesture::axis(
                    if invert { 1.0 - value } else { value },
                    elapsed,
                    true,
                ));
            }
            Self::Relative => true,
            Self::RelativePositiveOnly => delta > 0.0,
            Self::RelativeNegativeOnly => delta < 0.0,
            Self::RelativeJoystick => (value < 0.5 && delta < 0.0) || (value > 0.5 && delta > 0.0),
        };
        relative.then_some(ShortcutGesture::axis(
            delta * if invert { -1.0 } else { 1.0 },
            elapsed,
            false,
        ))
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum ThresholdMode {
    Rising,
    Falling,
    Both,
}

impl ThresholdMode {
    pub(super) const ALL: [Self; 3] = [Self::Rising, Self::Falling, Self::Both];

    /// The name of the mode in the original settings.
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Rising => "Rising",
            Self::Falling => "Falling",
            Self::Both => "Both",
        }
    }

    pub(super) fn label(self) -> String {
        let tr = crate::i18n::tr();
        match self {
            Self::Rising => tr.msg_shortcut_threshold_rising(),
            Self::Falling => tr.msg_shortcut_threshold_falling(),
            Self::Both => tr.msg_shortcut_threshold_both(),
        }
    }

    pub(super) fn crosses(self, threshold: f64, value: f64, delta: f64) -> bool {
        let previous = value - delta;
        match self {
            Self::Rising => delta > 0.0 && value >= threshold && previous < threshold,
            Self::Falling => delta < 0.0 && value <= threshold && previous > threshold,
            // The original Both arm triggers on every published axis gesture.
            Self::Both => true,
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub(in crate::app) struct ShortcutSettings {
    pub buttons: Vec<ShortcutBinding>,
    #[serde(default, skip_serializing_if = "mouse::Preferences::is_default")]
    pub(in crate::app) mouse: mouse::Preferences,
    #[serde(default, skip_serializing_if = "gamepad::Preferences::is_default")]
    pub(in crate::app) gamepad: gamepad::Preferences,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub(in crate::app) struct ShortcutBinding {
    #[serde(rename = "button")]
    pub(super) input: String,
    #[serde(default, skip_serializing_if = "InputKind::is_tcode")]
    pub(super) input_kind: InputKind,
    #[serde(default)]
    pub(super) trigger: Trigger,
    pub name: Option<String>,
    #[serde(default = "enabled_by_default")]
    pub enabled: bool,
    pub handle_repeating: bool,
    pub actions: Vec<ActionBinding>,
    #[serde(skip)]
    pub(super) scheduled: Arc<AtomicBool>,
    #[serde(skip)]
    pub(super) last_press: Option<InputOwner>,
}

impl ShortcutBinding {
    pub(super) fn valid(&self) -> bool {
        !self.input.is_empty()
            && !(self.input_kind.is_keyboard() && self.trigger.is_axis())
            && !matches!(self.trigger, Trigger::AxisThreshold { threshold, .. }
                if !(0.0..=1.0).contains(&threshold))
            && !matches!(self.trigger, Trigger::ButtonClick { count, maximum_interval_ms }
                if !(1..=i32::MAX as u32).contains(&count)
                    || !(1..=i32::MAX as u32).contains(&maximum_interval_ms))
            && !matches!(self.trigger, Trigger::ButtonHold { minimum_duration_ms, maximum_duration_ms, .. }
                if !(1..=i32::MAX as u32).contains(&minimum_duration_ms) || maximum_duration_ms < -1)
            && !matches!(self.trigger, Trigger::AxisOffset { speed, .. }
                if !(0.0..=1.0).contains(&speed))
            && self.actions.iter().all(ActionBinding::valid)
    }

    pub(super) fn triggered(&mut self, event: &InputGesture) -> bool {
        match (self.trigger, event.value) {
            (
                Trigger::AxisThreshold { threshold, mode },
                GestureValue::Axis { value, delta, .. },
            ) => mode.crosses(threshold, value, delta),
            (Trigger::ButtonPress | Trigger::ButtonRelease, GestureValue::Button(pressed)) => {
                // Preserve shared button edges while a new generation of the
                // owner can recover an edge missed on the previous connection.
                let was_pressed = self
                    .last_press
                    .is_some_and(|previous| event.owner.continues(previous));
                if !pressed {
                    self.last_press = None;
                } else if !was_pressed {
                    self.last_press = Some(event.owner);
                }
                match self.trigger {
                    Trigger::ButtonPress => pressed && (!was_pressed || self.handle_repeating),
                    Trigger::ButtonRelease => !pressed && (was_pressed || self.handle_repeating),
                    Trigger::ButtonClick { .. }
                    | Trigger::ButtonHold { .. }
                    | Trigger::AxisThreshold { .. }
                    | Trigger::AxisDrive { .. }
                    | Trigger::AxisOffset { .. } => false,
                }
            }
            _ => false,
        }
    }
}

fn enabled_by_default() -> bool {
    true
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub(in crate::app) struct ActionBinding {
    pub name: String,
    pub value: Option<ActionValue>,
    #[serde(default = "enabled_by_default")]
    pub enabled: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(untagged)]
pub(in crate::app) enum ActionValue {
    Number(f64),
    Text(String),
    Boolean(bool),
    DebugLog(DebugLogSettings),
    LoopBounds(LoopBounds),
    NamedFlag(NamedFlag),
    AxisFlag(AxisFlagValue),
    AxisNumber(AxisNumberValue),
    OutputRange(RangeShortcutValue),
    AxisChoice(AxisChoiceValue),
    AxisText(AxisTextValue),
    AxisLimitPoints(AxisLimitPoints),
    AxisCurvePoints(AxisCurvePoints),
    HandyKey(HandyKeyRef),
    ServerKey(ServerKeyRef),
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(in crate::app) struct DebugLogSettings {
    pub(super) level: crate::logging::LogLevel,
    pub(super) message: String,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(in crate::app) struct LoopBounds {
    pub start: f64,
    pub end: f64,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(in crate::app) struct NamedFlag {
    pub(super) name: String,
    pub(super) enabled: bool,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(in crate::app) struct AxisFlagValue {
    pub axis: Option<rfp_core::axis::AxisId>,
    pub enabled: bool,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(in crate::app) struct AxisNumberValue {
    pub axis: Option<rfp_core::axis::AxisId>,
    pub value: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration: Option<f64>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(in crate::app) struct AxisChoiceValue {
    pub axis: Option<rfp_core::axis::AxisId>,
    pub choice: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(in crate::app) struct AxisTextValue {
    pub axis: Option<rfp_core::axis::AxisId>,
    pub text: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(in crate::app) struct AxisLimitPoints {
    pub axis: Option<rfp_core::axis::AxisId>,
    pub points: Vec<LimitPoint>,
}

impl Default for AxisLimitPoints {
    fn default() -> Self {
        Self {
            axis: None,
            points: vec![LimitPoint {
                input: 50.0,
                output: 50.0,
            }],
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(in crate::app) struct AxisCurvePoints {
    pub axis: Option<rfp_core::axis::AxisId>,
    pub points: Arc<[Keyframe]>,
    pub duration: f64,
    pub interpolation: Interpolation,
}

impl AxisCurvePoints {
    pub(super) fn valid(&self) -> bool {
        (1.0..=60.0).contains(&self.duration)
            && CustomCurve::valid_points(&self.points, self.duration)
    }
}

impl Default for AxisCurvePoints {
    fn default() -> Self {
        Self {
            axis: None,
            points: Arc::from([Keyframe::new(0.5, 0.5)]),
            duration: 1.0,
            interpolation: Interpolation::Linear,
        }
    }
}

impl ActionBinding {
    pub(super) fn valid(&self) -> bool {
        if OutputCommand::is_handy_key_setting(&self.name) {
            return matches!(self.value, None | Some(ActionValue::HandyKey(_)));
        }
        if native::server_key_label(&self.name).is_some() {
            return matches!(self.value, None | Some(ActionValue::ServerKey(_)));
        }
        !self.name.trim().is_empty()
            && match &self.value {
                Some(ActionValue::Number(value)) => value.is_finite(),
                Some(ActionValue::Text(value)) => {
                    if native::server_endpoint_setting(&self.name) {
                        rfp_adapters::sources::media_server::normalize_endpoint(value).is_ok()
                    } else if native::axis_setting(&self.name) {
                        value.parse::<rfp_core::axis::AxisId>().is_ok()
                    } else {
                        native::text_setting(&self.name).is_some_and(|setting| !setting.targeted)
                    }
                }
                Some(ActionValue::Boolean(_)) => native::boolean_label(&self.name).is_some(),
                Some(ActionValue::DebugLog(_)) => self.name == native::DEBUG_LOG,
                Some(ActionValue::LoopBounds(bounds)) => {
                    native::loop_pair(&self.name).is_some()
                        && bounds.start.is_finite()
                        && bounds.end.is_finite()
                }
                Some(ActionValue::NamedFlag(_)) => native::named_flag_setting(&self.name),
                Some(ActionValue::AxisFlag(_)) => native::axis_flag_label(&self.name).is_some(),
                Some(ActionValue::AxisNumber(setting)) => {
                    setting.value.is_finite()
                        && (!native::integer_setting(&self.name) || setting.value.fract() == 0.0)
                        && native::axis_number_setting(&self.name)
                        && setting.duration.is_none_or(|duration| {
                            native::axis_duration_setting(&self.name)
                                && duration.is_finite()
                                && duration >= 0.0
                        })
                }
                Some(ActionValue::OutputRange(setting)) => OutputCommand::range(&self.name)
                    .is_some_and(|shortcut| shortcut.accepts(*setting)),
                Some(ActionValue::AxisChoice(setting)) => native::axis_choice_setting(&self.name)
                    .is_some_and(|kind| kind.accepts(setting.choice.as_deref())),
                Some(ActionValue::AxisText(_)) => {
                    native::text_setting(&self.name).is_some_and(|setting| setting.targeted)
                }
                Some(ActionValue::AxisCurvePoints(setting)) => {
                    native::curve_points_setting(&self.name) && setting.valid()
                }
                Some(ActionValue::AxisLimitPoints(setting)) => {
                    native::axis_limit_points_setting(&self.name)
                        && LimitPoint::valid_curve(&setting.points)
                }
                Some(ActionValue::HandyKey(_) | ActionValue::ServerKey(_)) => false,
                None => true,
            }
    }

    pub(super) fn compatible_with_native(&self) -> bool {
        if native::server_key_label(&self.name).is_some() {
            return self.valid();
        }
        self.number().is_none_or(|value| {
            native::text_setting(&self.name).is_none()
                && !native::rejects_numeric_value(&self.name)
                && (!native::integer_setting(&self.name) || native::marker_index(value).is_some())
        })
    }

    pub(super) fn valid_clipboard(&self) -> bool {
        !matches!(
            self.value,
            Some(ActionValue::HandyKey(_) | ActionValue::ServerKey(_))
        ) && self.valid()
            && (self.compatible_with_native() || native::rejects_numeric_value(&self.name))
    }

    pub(super) fn shortcut_key(&self) -> Option<ShortcutKeyRef> {
        match self.value {
            Some(ActionValue::HandyKey(reference))
                if OutputCommand::is_handy_key_setting(&self.name) =>
            {
                Some(ShortcutKeyRef::Handy(reference))
            }
            Some(ActionValue::ServerKey(reference))
                if native::server_key_label(&self.name).is_some() =>
            {
                Some(ShortcutKeyRef::Server(reference))
            }
            _ => None,
        }
    }

    pub(super) fn axis_flag(&self) -> Option<AxisFlagValue> {
        match self.value {
            Some(ActionValue::AxisFlag(value)) => Some(value),
            _ => None,
        }
    }

    pub(super) fn boolean(&self) -> Option<bool> {
        match self.value {
            Some(ActionValue::Boolean(value)) => Some(value),
            _ => None,
        }
    }

    pub(super) fn loop_bounds(&self) -> Option<LoopBounds> {
        match self.value {
            Some(ActionValue::LoopBounds(bounds)) => Some(bounds),
            _ => None,
        }
    }

    pub(super) fn named_flag(&self) -> Option<&NamedFlag> {
        match &self.value {
            Some(ActionValue::NamedFlag(flag)) => Some(flag),
            _ => None,
        }
    }

    pub(super) fn debug_log(&self) -> Option<&DebugLogSettings> {
        match &self.value {
            Some(ActionValue::DebugLog(settings)) => Some(settings),
            _ => None,
        }
    }

    pub(super) fn edit_debug_log(&mut self, edit: impl FnOnce(&mut DebugLogSettings)) {
        if self.debug_log().is_none() {
            self.value = Some(ActionValue::DebugLog(DebugLogSettings::default()));
        }
        if let Some(ActionValue::DebugLog(settings)) = &mut self.value {
            edit(settings);
        }
    }

    pub(super) fn edit_named_flag(&mut self, edit: impl FnOnce(&mut NamedFlag)) {
        if self.named_flag().is_none() {
            self.value = Some(ActionValue::NamedFlag(NamedFlag::default()));
        }
        if let Some(ActionValue::NamedFlag(flag)) = &mut self.value {
            edit(flag);
        }
    }

    pub(super) fn axis_number(&self) -> Option<AxisNumberValue> {
        match self.value {
            Some(ActionValue::AxisNumber(setting)) => Some(setting),
            _ => None,
        }
    }

    pub(super) fn output_range(&self) -> Option<RangeShortcutValue> {
        match self.value {
            Some(ActionValue::OutputRange(settings)) => Some(settings),
            _ => None,
        }
    }

    pub(super) fn edit_output_range(
        &mut self,
        range: RangeShortcut,
        edit: impl FnOnce(&mut RangeShortcutValue),
    ) {
        let mut settings = self.output_range().unwrap_or_else(|| range.default_value());
        edit(&mut settings);
        self.value = Some(ActionValue::OutputRange(settings));
    }

    pub(super) fn axis_choice(&self) -> Option<&AxisChoiceValue> {
        match &self.value {
            Some(ActionValue::AxisChoice(setting)) => Some(setting),
            _ => None,
        }
    }

    pub(super) fn axis_text(&self) -> Option<&AxisTextValue> {
        match &self.value {
            Some(ActionValue::AxisText(setting)) => Some(setting),
            _ => None,
        }
    }

    pub(super) fn edit_curve_points(&mut self, edit: impl FnOnce(&mut AxisCurvePoints)) {
        if self.axis_curve_points().is_none() {
            self.value = Some(ActionValue::AxisCurvePoints(AxisCurvePoints::default()));
        }
        if let Some(ActionValue::AxisCurvePoints(setting)) = &mut self.value {
            edit(setting);
        }
    }

    pub(super) fn axis_curve_points(&self) -> Option<&AxisCurvePoints> {
        match &self.value {
            Some(ActionValue::AxisCurvePoints(setting)) => Some(setting),
            _ => None,
        }
    }

    pub(super) fn axis_limit_points(&self) -> Option<&AxisLimitPoints> {
        match &self.value {
            Some(ActionValue::AxisLimitPoints(setting)) => Some(setting),
            _ => None,
        }
    }

    pub(super) fn configured_number(&self) -> Option<f64> {
        self.axis_number()
            .map(|setting| setting.value)
            .or_else(|| self.number())
    }

    pub(super) fn set_configured_number(&mut self, value: f64, targeted: bool) {
        self.value = Some(if targeted {
            ActionValue::AxisNumber(AxisNumberValue {
                value,
                ..self.axis_number().unwrap_or_default()
            })
        } else {
            ActionValue::Number(value)
        });
    }

    pub(super) fn number(&self) -> Option<f64> {
        match self.value {
            Some(ActionValue::Number(value)) => Some(value),
            _ => None,
        }
    }

    pub(super) fn text(&self) -> Option<&str> {
        match &self.value {
            Some(ActionValue::Text(value)) => Some(value),
            _ => None,
        }
    }
}

impl ShortcutSettings {
    pub fn validate(&self) -> io::Result<()> {
        self.mouse.validate()?;
        self.gamepad.validate()?;
        if self.buttons.iter().any(|binding| !binding.valid()) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Invalid shortcut",
            ));
        }
        Ok(())
    }
}
