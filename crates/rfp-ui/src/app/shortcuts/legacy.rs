//! Original 1.32.1 Shortcut.Shortcuts records. The settings migration archives
//! the source file before saving the native bindings produced here.

use std::collections::{BTreeMap, BTreeSet};

use rfp_adapters::plugin_host::{NumericActionSetting, ShortcutGestureKind};
use rfp_core::{axis::AxisId, keyframes::Keyframe, playback::LimitPoint};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Map, Value};
use xkeysym::key;

use crate::app::{output::RangeOperation, settings::DesktopSettings};

use super::{
    ActionBinding, ActionValue, AxisChoiceValue, AxisCurvePoints, AxisFlagValue, AxisLimitPoints,
    AxisNumberValue, AxisTextValue, DebugLogSettings, DriveMode, HoldMode, InputKind, LoopBounds,
    NamedFlag, OffsetMode, OutputCommand, OutputConnectionAction, ShortcutBinding, ThresholdMode,
    Trigger,
    choices::{ChoiceSetting, interpolation},
    native,
};

const DEVICE_AXIS: &str = "MultiFunPlayer.Common.DeviceAxis";
const INTERPOLATION: &str = "MultiFunPlayer.Common.InterpolationType";
const POINT_COLLECTION: &str = "MultiFunPlayer.Common.ObservableConcurrentCollection`1[[System.Windows.Point, WindowsBase]], MultiFunPlayer";
const CURVE: &str = "MultiFunPlayer.MotionProvider.ViewModels.CustomCurveMotionProvider+PointsActionSettingsViewModel";

#[derive(Deserialize)]
#[serde(transparent)]
pub(in crate::app) struct LegacyShortcuts(Value);

impl LegacyShortcuts {
    pub(in crate::app) fn apply(self, settings: &mut DesktopSettings) {
        let Some(records) = self.0.get("Shortcuts").and_then(Value::as_array) else {
            return;
        };

        let (device, preview) = settings.devices.active();
        let axes = if preview {
            BTreeSet::new()
        } else {
            device
                .active_axes()
                .unwrap_or_default()
                .into_iter()
                .map(|(id, _)| id)
                .collect()
        };
        // Native defaults can contain cards absent from the source profile.
        // Only saved output identities had these actions registered upstream.
        let outputs = settings
            .output_order
            .iter()
            .copied()
            .flat_map(|id| {
                OutputCommand::all()
                    .filter(move |command| command.supported(id.kind))
                    .map(move |command| OutputConnectionAction {
                        id,
                        command,
                        // Migration uses the registration metadata only.
                        instance: 0,
                    })
            })
            .map(|action| (action.name(), action))
            .collect();
        let catalog = ImportCatalog { axes, outputs };
        let mut bindings = records
            .iter()
            .map(|record| catalog.binding(record.as_object()?))
            .collect::<Vec<_>>();

        // Named actions address the first matching shortcut. A dropped target
        // must not allow a surviving sequence to address a later duplicate.
        let mut named = BTreeMap::new();
        for (index, record) in records.iter().enumerate() {
            if let Some(name) = record.get("Name").and_then(Value::as_str) {
                named.entry(name).or_insert(index);
            }
        }
        loop {
            let mut removed = false;
            for index in 0..bindings.len() {
                if bindings[index].as_ref().is_some_and(|binding| {
                    binding
                        .actions
                        .iter()
                        .filter_map(named_target)
                        .any(|target| {
                            named
                                .get(target)
                                .is_some_and(|&target| bindings[target].is_none())
                        })
                }) {
                    bindings[index] = None;
                    removed = true;
                }
            }
            if !removed {
                break;
            }
        }
        settings.shortcuts.buttons = bindings.into_iter().flatten().collect();
    }
}

fn named_target(action: &ActionBinding) -> Option<&str> {
    match action.name.as_str() {
        "Shortcut::Enabled::Set" => Some(action.named_flag()?.name.as_str()),
        "Shortcut::Enabled::Toggle" => action.text(),
        _ => None,
    }
}

struct ImportCatalog {
    axes: BTreeSet<AxisId>,
    outputs: BTreeMap<String, OutputConnectionAction>,
}

impl ImportCatalog {
    fn binding(&self, record: &Map<String, Value>) -> Option<ShortcutBinding> {
        let (input, input_kind, axis) = gesture(record.get("Gesture")?.as_object()?)?;
        let (trigger, handle_repeating) = trigger(record)?;
        if axis != trigger.is_axis() {
            return None;
        }
        let actions = match record.get("Actions") {
            None => &[][..],
            Some(actions) => actions.as_array()?.as_slice(),
        }
        .iter()
        .map(|action| self.action(action.as_object()?, trigger.action_kind()))
        .collect::<Option<Vec<_>>>()?;
        let binding = ShortcutBinding {
            input,
            input_kind,
            trigger,
            name: property(record, "Name", None)?,
            enabled: property(record, "Enabled", true)?,
            handle_repeating,
            actions,
            scheduled: Default::default(),
            last_press: None,
        };
        binding.valid().then_some(binding)
    }

    fn action(
        &self,
        record: &Map<String, Value>,
        gesture: ShortcutGestureKind,
    ) -> Option<ActionBinding> {
        let name = match record.get("Name")?.as_str()? {
            // Migration0044 renamed these actions, but looked for the old
            // Descriptor property after Migration0019 had renamed it to Name.
            "Axis::InvertValue::Set" => "Axis::InvertScript::Set",
            "Axis::InvertValue::Toggle" => "Axis::InvertScript::Toggle",
            // Migration0034 renamed these without converting their settings.
            "Axis::SpeedLimitSecondsPerStroke::Set" => "Axis::SpeedLimitSecondsPerUnit::Set",
            "Axis::SpeedLimitSecondsPerStroke::Offset" => "Axis::SpeedLimitSecondsPerUnit::Offset",
            name => name,
        };
        // The Linux-only script loader can reuse a plugin name. It has no
        // counterpart in the public 1.32.1 built-in registration set.
        if name == "Axis::Script::Load" || OutputCommand::is_handy_key_setting(name) {
            return None;
        }
        // 1.32.1 serializes only Name and Settings. A different record shape
        // could carry per-action flags with semantics this decoder doesn't know.
        if record.len() != 2 {
            return None;
        }
        let arguments = record.get("Settings")?.as_array()?;
        let value = if let Some(output) = self.outputs.get(name) {
            if output.command.gesture() != gesture {
                return None;
            }
            let value = self.output_value(name, arguments, output.command.setting().as_ref())?;
            if !output.accepts(value.as_ref()) {
                return None;
            }
            value
        } else {
            let (_, info) = native::catalog().get(name)?;
            if !info.accepts(gesture) {
                return None;
            }
            self.native_value(name, arguments, info.setting.as_ref())?
        };

        let action = ActionBinding {
            name: name.to_owned(),
            value,
            enabled: true,
        };
        (action.valid() && action.compatible_with_native()).then_some(action)
    }

    fn output_value(
        &self,
        name: &str,
        arguments: &[Value],
        setting: Option<&NumericActionSetting>,
    ) -> Option<Option<ActionValue>> {
        if let Some(range) = OutputCommand::range(name) {
            let (axis, rest) = arguments.split_first()?;
            let axis = self.axis(axis)?;
            return if matches!(range.operation, RangeOperation::Set) {
                let [value] = rest else { return None };
                Some(Some(ActionValue::AxisNumber(AxisNumberValue {
                    axis,
                    value: bounded(double(value)?, setting?)?,
                    duration: None,
                })))
            } else {
                if range.fields().count() != rest.len() {
                    return None;
                }
                let mut value = range.default_value();
                value.axis = axis;
                for (field, argument) in range.fields().zip(rest) {
                    field.save(
                        &mut value,
                        bounded(double(argument)?, &range.field_setting(field))?,
                    );
                }
                Some(Some(ActionValue::OutputRange(value)))
            };
        }
        if OutputCommand::is_auto_connect_setting(name) {
            let [value] = arguments else { return None };
            return Some(Some(ActionValue::Boolean(boolean(value)?)));
        }
        if OutputCommand::is_handy_source_axis_setting(name) {
            let [axis] = arguments else { return None };
            return Some(self.axis(axis)?.map(|id| ActionValue::Text(id.to_string())));
        }
        if OutputCommand::endpoint_setting(name).is_some()
            || OutputCommand::is_serial_port_setting(name)
        {
            let [value] = arguments else { return None };
            return Some(Some(ActionValue::Text(string(value)??.to_owned())));
        }
        arguments.is_empty().then_some(None)
    }

    fn native_value(
        &self,
        name: &str,
        arguments: &[Value],
        setting: Option<&NumericActionSetting>,
    ) -> Option<Option<ActionValue>> {
        if let Some(choice) = native::axis_choice_setting(name) {
            let [axis, value] = arguments else {
                return None;
            };
            return Some(Some(ActionValue::AxisChoice(AxisChoiceValue {
                axis: self.axis(axis)?,
                choice: self.choice(choice, value)?,
            })));
        }
        if native::axis_setting(name) {
            let [axis] = arguments else { return None };
            return Some(self.axis(axis)?.map(|id| ActionValue::Text(id.to_string())));
        }
        if native::axis_flag_label(name).is_some() {
            let [axis, enabled] = arguments else {
                return None;
            };
            return Some(Some(ActionValue::AxisFlag(AxisFlagValue {
                axis: self.axis(axis)?,
                enabled: boolean(enabled)?,
            })));
        }
        if native::axis_number_setting(name) {
            let (axis, value, duration) = match arguments {
                [axis, value, duration] if native::axis_duration_setting(name) => (
                    axis,
                    value,
                    Some(bounded(double(duration)?, &native::duration_setting())?),
                ),
                [axis, value] if !native::axis_duration_setting(name) => (axis, value, None),
                _ => return None,
            };
            return Some(Some(ActionValue::AxisNumber(AxisNumberValue {
                axis: self.axis(axis)?,
                value: number(name, value, setting?)?,
                duration,
            })));
        }
        if native::axis_limit_points_setting(name) {
            let [axis, points] = arguments else {
                return None;
            };
            let points = points.as_object()?;
            if points.get("$type")?.as_str()? != POINT_COLLECTION {
                return None;
            }
            return Some(Some(ActionValue::AxisLimitPoints(AxisLimitPoints {
                axis: self.axis(axis)?,
                points: points
                    .get("Value")?
                    .as_array()?
                    .iter()
                    .map(|point| {
                        let (input, output) = coordinates(point)?;
                        Some(LimitPoint { input, output })
                    })
                    .collect::<Option<_>>()?,
            })));
        }
        if native::curve_points_setting(name) {
            let [axis, curve] = arguments else {
                return None;
            };
            let curve = curve.as_object()?;
            if mfp_type(curve)? != CURVE {
                return None;
            }
            let points = curve
                .get("Points")?
                .as_array()?
                .iter()
                .map(|point| {
                    let (time, position) = coordinates(point)?;
                    Some(Keyframe::new(time, position))
                })
                .collect::<Option<Vec<_>>>()?;
            return Some(Some(ActionValue::AxisCurvePoints(AxisCurvePoints {
                axis: self.axis(axis)?,
                points: points.into(),
                duration: curve.get("Duration")?.as_f64()?,
                interpolation: interpolation(curve.get("InterpolationType")?.as_str()?)?,
            })));
        }
        native_value(name, arguments, setting, self)
    }

    fn axis(&self, argument: &Value) -> Option<Option<AxisId>> {
        let object = argument.as_object()?;
        if mfp_type(object)? != DEVICE_AXIS {
            return None;
        }
        match object.get("Value")? {
            Value::Null => Some(None),
            value => {
                let axis = value.as_str()?.parse().ok()?;
                self.axes.contains(&axis).then_some(Some(axis))
            }
        }
    }

    fn choice(&self, kind: ChoiceSetting, value: &Value) -> Option<Option<String>> {
        let label = match kind {
            ChoiceSetting::Interpolation
            | ChoiceSetting::CurveInterpolation
            | ChoiceSetting::LoopingScriptInterpolation => enum_label(value, INTERPOLATION)?,
            ChoiceSetting::Pattern => enum_label(
                value,
                "MultiFunPlayer.MotionProvider.ViewModels.PatternType",
            )?,
            ChoiceSetting::SmartLimitMode => enum_label(
                value,
                "MultiFunPlayer.UI.Controls.ViewModels.SmartLimitMode",
            )?,
            ChoiceSetting::MotionProvider => {
                return Some(string(value)?.map(str::to_owned));
            }
            ChoiceSetting::ScriptLink
            | ChoiceSetting::SmartLimitInput
            | ChoiceSetting::MotionProviderInput => {
                return Some(self.axis(value)?.map(|axis| axis.to_string()));
            }
        };
        kind.accepts(Some(label)).then(|| Some(label.to_owned()))
    }
}

fn native_value(
    name: &str,
    arguments: &[Value],
    setting: Option<&NumericActionSetting>,
    catalog: &ImportCatalog,
) -> Option<Option<ActionValue>> {
    let value = if name == native::DEBUG_LOG {
        let [level, message] = arguments else {
            return None;
        };
        let level = level.as_object()?;
        if level.get("$type")?.as_str()? != "NLog.LogLevel, NLog" {
            return None;
        }
        let label = level.get("Value")?.as_str()?;
        let level = crate::logging::LogLevel::ALL
            .into_iter()
            .find(|&level| nlog_name(level).eq_ignore_ascii_case(label))?;
        ActionValue::DebugLog(DebugLogSettings {
            level,
            message: string(message)??.to_owned(),
        })
    } else if native::boolean_label(name).is_some() {
        let [enabled] = arguments else { return None };
        ActionValue::Boolean(boolean(enabled)?)
    } else if native::loop_pair(name).is_some() {
        let [start, end] = arguments else { return None };
        ActionValue::LoopBounds(LoopBounds {
            start: double(start)?,
            end: double(end)?,
        })
    } else if native::named_flag_setting(name) {
        let [target, enabled] = arguments else {
            return None;
        };
        ActionValue::NamedFlag(NamedFlag {
            name: string(target)??.to_owned(),
            enabled: boolean(enabled)?,
        })
    } else if let Some(text) = native::text_setting(name) {
        if text.targeted {
            let [axis, value] = arguments else {
                return None;
            };
            let value = string(value)??;
            if value.is_empty() || windows_path(value) {
                return None;
            }
            ActionValue::AxisText(AxisTextValue {
                axis: catalog.axis(axis)?,
                text: value.to_owned(),
            })
        } else {
            let [value] = arguments else { return None };
            let value = string(value)??;
            if matches!(name, "Media::Path::Set" | "Internal::Playlist::PlayByName")
                && windows_path(value)
            {
                return None;
            }
            ActionValue::Text(value.to_owned())
        }
    } else if let Some(setting) = setting {
        let [value] = arguments else { return None };
        ActionValue::Number(number(name, value, setting)?)
    } else {
        return arguments.is_empty().then_some(None);
    };
    Some(Some(value))
}

fn windows_path(path: &str) -> bool {
    matches!(path.as_bytes(), [b'a'..=b'z' | b'A'..=b'Z', b':', ..])
        || path.starts_with('\\')
        || path.starts_with("//")
}

fn trigger(record: &Map<String, Value>) -> Option<(Trigger, bool)> {
    let mut repeating = false;
    let trigger = match mfp_type(record)?.strip_prefix("MultiFunPlayer.Shortcut.")? {
        kind @ ("ButtonPressShortcut" | "ButtonReleaseShortcut") => {
            repeating = property(record, "HandleRepeating", false)?;
            if kind == "ButtonPressShortcut" {
                Trigger::ButtonPress
            } else {
                Trigger::ButtonRelease
            }
        }
        "ButtonClickShortcut" => Trigger::ButtonClick {
            count: property(record, "ClickCount", 1)?,
            maximum_interval_ms: property(record, "MaximumClickInterval", 200)?,
        },
        "ButtonHoldShortcut" => Trigger::ButtonHold {
            minimum_duration_ms: property(record, "MinimumHoldDuration", 1000)?,
            maximum_duration_ms: property(record, "MaximumHoldDuration", -1)?,
            mode: mode(
                record,
                "InvokeType",
                HoldMode::OnRelease,
                &HoldMode::ALL,
                HoldMode::name,
            )?,
        },
        "AxisThresholdShortcut" => Trigger::AxisThreshold {
            threshold: property(record, "Threshold", 0.5)?,
            mode: mode(
                record,
                "TriggerMode",
                ThresholdMode::Rising,
                &ThresholdMode::ALL,
                ThresholdMode::name,
            )?,
        },
        "AxisDriveShortcut" => Trigger::AxisDrive {
            mode: mode(
                record,
                "DriveMode",
                DriveMode::Relative,
                &DriveMode::ALL,
                DriveMode::name,
            )?,
            invert: property(record, "Invert", false)?,
        },
        "AxisOffsetShortcut" => Trigger::AxisOffset {
            mode: mode(
                record,
                "OffsetMode",
                OffsetMode::AbsoluteJoystick,
                &OffsetMode::ALL,
                OffsetMode::name,
            )?,
            speed: property(record, "Speed", 0.1)?,
            invert: property(record, "Invert", false)?,
        },
        _ => return None,
    };
    Some((trigger, repeating))
}

fn gesture(record: &Map<String, Value>) -> Option<(String, InputKind, bool)> {
    // The supported descriptors serialize as $type and one control field.
    // Extra fields may carry an identity the native input stream discards.
    if record.len() != 2 {
        return None;
    }
    match mfp_type(record)?.strip_prefix("MultiFunPlayer.Input.")? {
        "TCode.TCodeButtonGestureDescriptor" => {
            Some((tcode_name(record.get("Button")?)?, InputKind::TCode, false))
        }
        "TCode.TCodeAxisGestureDescriptor" => {
            Some((tcode_name(record.get("Axis")?)?, InputKind::TCode, true))
        }
        "RawInput.KeyboardGestureDescriptor" => {
            let keys = record.get("Keys")?.as_array()?;
            let chord = keys
                .iter()
                .map(|key| keyboard_symbol(key.as_str()?))
                .collect::<Option<BTreeSet<_>>>()?;
            let input = chord
                .into_iter()
                .map(|symbol| symbol.to_string())
                .collect::<Vec<_>>()
                .join(",");
            (!input.is_empty()).then_some((input, InputKind::Keyboard, false))
        }
        "RawInput.MouseButtonGestureDescriptor" => {
            let name = record.get("Button")?.as_str()?;
            matches!(name, "Left" | "Middle" | "Right" | "XButton1" | "XButton2")
                .then(|| (name.to_owned(), InputKind::Mouse, false))
        }
        "RawInput.MouseAxisGestureDescriptor" => {
            let name = record.get("Axis")?.as_str()?;
            matches!(name, "X" | "Y" | "MouseWheel" | "MouseHorizontalWheel")
                .then(|| (name.to_owned(), InputKind::Mouse, true))
        }
        // XInput adds UserIndex to both descriptors. Linux allocates gamepad
        // slots in discovery order, so even UserIndex 0 has no portable owner.
        _ => None,
    }
}

fn tcode_name(value: &Value) -> Option<String> {
    let name = value.as_str()?;
    (!name.is_empty() && !name.contains('\n')).then(|| name.to_owned())
}

/// Map WPF key identities to the unshifted symbols used by native chord capture.
/// Layout-specific and IME keys, or keys without a distinct native identity,
/// keep the original binding in the migration archive.
fn keyboard_symbol(name: &str) -> Option<u32> {
    match name.as_bytes() {
        [letter @ b'A'..=b'Z'] => return Some(u32::from(letter.to_ascii_lowercase())),
        [b'D', digit @ b'0'..=b'9'] => return Some(u32::from(*digit)),
        [b'F', ..] => {
            if let Ok(number @ 1..=24) = name[1..].parse::<u32>()
                && name.len() == if number < 10 { 2 } else { 3 }
            {
                return Some(key::F1 + number - 1);
            }
        }
        _ => {}
    }
    Some(match name {
        "LeftCtrl" => key::Control_L,
        "RightCtrl" => key::Control_R,
        "LeftShift" => key::Shift_L,
        "RightShift" => key::Shift_R,
        "LeftAlt" => key::Alt_L,
        "RightAlt" => key::Alt_R,
        "LWin" => key::Super_L,
        "RWin" => key::Super_R,
        "Apps" => key::Menu,
        "Return" | "Enter" => key::Return,
        "Back" => key::BackSpace,
        "Tab" => key::Tab,
        "Escape" => key::Escape,
        "Space" => key::space,
        "Prior" | "PageUp" => key::Page_Up,
        "Next" | "PageDown" => key::Page_Down,
        "Home" => key::Home,
        "End" => key::End,
        "Insert" => key::Insert,
        "Delete" => key::Delete,
        "Left" => key::Left,
        "Right" => key::Right,
        "Up" => key::Up,
        "Down" => key::Down,
        "Capital" | "CapsLock" => key::Caps_Lock,
        "NumLock" => key::Num_Lock,
        "Scroll" => key::Scroll_Lock,
        "Snapshot" | "PrintScreen" => key::Print,
        "Pause" => key::Pause,
        _ => return None,
    })
}

fn property<T: DeserializeOwned>(record: &Map<String, Value>, key: &str, default: T) -> Option<T> {
    match record.get(key) {
        None => Some(default),
        Some(value) => T::deserialize(value).ok(),
    }
}

fn mode<T: Copy>(
    record: &Map<String, Value>,
    key: &str,
    default: T,
    choices: &[T],
    label: impl Fn(T) -> &'static str,
) -> Option<T> {
    match record.get(key) {
        None => Some(default),
        Some(value) => {
            let name = value.as_str()?;
            choices
                .iter()
                .copied()
                .find(|&choice| label(choice) == name)
        }
    }
}

/// The name of a log level in NLog, which the original settings save.
fn nlog_name(level: crate::logging::LogLevel) -> &'static str {
    use crate::logging::LogLevel;

    match level {
        LogLevel::Trace => "Trace",
        LogLevel::Debug => "Debug",
        LogLevel::Info => "Info",
        LogLevel::Warn => "Warn",
        LogLevel::Error => "Error",
        LogLevel::Fatal => "Fatal",
        LogLevel::Off => "Off",
    }
}

fn mfp_type(record: &Map<String, Value>) -> Option<&str> {
    record
        .get("$type")?
        .as_str()?
        .strip_suffix(", MultiFunPlayer")
}

fn enum_label<'a>(argument: &'a Value, type_name: &str) -> Option<&'a str> {
    let record = argument.as_object()?;
    (mfp_type(record)? == type_name).then_some(())?;
    record.get("Value")?.as_str()
}

fn primitive<'a>(argument: &'a Value, type_name: &str) -> Option<&'a Value> {
    let record = argument.as_object()?;
    let (name, assembly) = record.get("$type")?.as_str()?.split_once(", ")?;
    if name != type_name || !matches!(assembly, "System.Private.CoreLib" | "mscorlib") {
        return None;
    }
    record.get("Value")
}

fn boolean(argument: &Value) -> Option<bool> {
    primitive(argument, "System.Boolean")?.as_bool()
}

fn double(argument: &Value) -> Option<f64> {
    primitive(argument, "System.Double")?
        .as_f64()
        .filter(|value| value.is_finite())
}

fn string(argument: &Value) -> Option<Option<&str>> {
    match primitive(argument, "System.String")? {
        Value::Null => Some(None),
        value => Some(Some(value.as_str()?)),
    }
}

fn number(name: &str, value: &Value, setting: &NumericActionSetting) -> Option<f64> {
    let value = if native::integer_setting(name) {
        f64::from(i32::try_from(primitive(value, "System.Int32")?.as_i64()?).ok()?)
    } else {
        double(value)?
    };
    bounded(value, setting)
}

fn bounded(value: f64, setting: &NumericActionSetting) -> Option<f64> {
    (setting.minimum..=setting.maximum)
        .contains(&value)
        .then_some(value)
}

fn coordinates(value: &Value) -> Option<(f64, f64)> {
    let (x, y) = value.as_str()?.split_once(',')?;
    let (x, y) = (x.trim().parse::<f64>().ok()?, y.trim().parse::<f64>().ok()?);
    (x.is_finite() && y.is_finite()).then_some((x, y))
}

#[cfg(test)]
mod tests {
    use std::{fs, io};

    use rfp_adapters::storage::SettingsFile;
    use serde_json::json;

    use super::*;

    fn shortcut(kind: &str, gesture: Value, actions: &[Value]) -> Value {
        json!({
            "$type": format!("MultiFunPlayer.Shortcut.{kind}Shortcut, MultiFunPlayer"),
            "Gesture": gesture,
            "Actions": actions
        })
    }

    fn tcode_button() -> Value {
        json!({
            "$type": "MultiFunPlayer.Input.TCode.TCodeButtonGestureDescriptor, MultiFunPlayer",
            "Button": "Motion Arm"
        })
    }

    fn tcode_axis() -> Value {
        json!({
            "$type": "MultiFunPlayer.Input.TCode.TCodeAxisGestureDescriptor, MultiFunPlayer",
            "Axis": "Test Dial"
        })
    }

    fn mouse_gesture(control: &str, name: &str) -> Value {
        json!({
            "$type": format!("MultiFunPlayer.Input.RawInput.Mouse{control}GestureDescriptor, MultiFunPlayer"),
            (control): name
        })
    }

    fn action(name: &str, settings: &[Value]) -> Value {
        json!({"Name": name, "Settings": settings})
    }

    fn scalar(kind: &str, value: Value) -> Value {
        json!({"$type": format!("System.{kind}, System.Private.CoreLib"), "Value": value})
    }

    fn axis(value: Value) -> Value {
        json!({"$type": format!("{DEVICE_AXIS}, MultiFunPlayer"), "Value": value})
    }

    #[test]
    fn original_debug_log_keeps_level_and_message() {
        let binding = |level| {
            shortcut(
                "ButtonPress",
                tcode_button(),
                &[action(
                    native::DEBUG_LOG,
                    &[
                        json!({"$type": "NLog.LogLevel, NLog", "Value": level}),
                        scalar("String", json!("Playback resumed")),
                    ],
                )],
            )
        };
        let mut settings = DesktopSettings::default();
        LegacyShortcuts(json!({"Shortcuts": [binding("Warn"), binding("Unknown")]}))
            .apply(&mut settings);
        let [button] = settings.shortcuts.buttons.as_slice() else {
            panic!("only the binding with a representable log level should migrate");
        };
        let Some(log) = button.actions[0].debug_log() else {
            panic!("expected the typed log configuration");
        };
        assert_eq!(log.level, crate::logging::LogLevel::Warn);
        assert_eq!(log.message, "Playback resumed");
    }

    #[test]
    fn indexed_output_settings_keep_original_argument_types() {
        use crate::app::settings::{OutputId, OutputKind};

        let mut settings = DesktopSettings::default();
        settings.output_order.extend([
            OutputId::serial(0),
            OutputKind::Pipe.into(),
            OutputKind::Buttplug.into(),
            OutputKind::Handy.into(),
        ]);
        let record = shortcut(
            "ButtonPress",
            tcode_button(),
            &[
                action(
                    "Serial/0::SerialPort::Set",
                    &[scalar("String", json!("serial-id"))],
                ),
                action(
                    "Pipe/0::PipeName::Set",
                    &[scalar("String", json!("output pipe"))],
                ),
                action(
                    "Buttplug.io/0::Endpoint::Set",
                    &[scalar("String", json!("[::1]:12345"))],
                ),
                action("The Handy/0::SourceAxis::Set", &[axis(json!("L0"))]),
                action("The Handy/0::SourceAxis::Set", &[axis(Value::Null)]),
            ],
        );
        LegacyShortcuts(json!({"Shortcuts": [record]})).apply(&mut settings);
        let [button] = settings.shortcuts.buttons.as_slice() else {
            panic!("expected the saved ordered output binding");
        };
        assert_eq!(
            button
                .actions
                .iter()
                .map(ActionBinding::text)
                .collect::<Vec<_>>(),
            [
                Some("serial-id"),
                Some("output pipe"),
                Some("[::1]:12345"),
                Some("L0"),
                None
            ]
        );
    }

    #[test]
    fn original_profile_loads_ordered_native_bindings_and_archives_source() -> io::Result<()> {
        let mut held = shortcut(
            "ButtonHold",
            json!({
                "$type": "MultiFunPlayer.Input.RawInput.KeyboardGestureDescriptor, MultiFunPlayer",
                "Keys": ["LeftCtrl", "RightShift", "K"]
            }),
            &[
                action(
                    "Media::ScriptOffset::Set",
                    &[scalar("Double", json!(0.125))],
                ),
                action("Media::PlayPause::Set", &[scalar("Boolean", json!(false))]),
                action(
                    "Media::ScriptOffset::Set",
                    &[scalar("Double", json!(0.375))],
                ),
            ],
        );
        held["Name"] = json!("");
        held["Enabled"] = json!(false);
        held["InvokeType"] = json!("WhileHolding");
        held["MinimumHoldDuration"] = json!(230);
        held["MaximumHoldDuration"] = json!(987);

        let mut drive = shortcut(
            "AxisDrive",
            tcode_axis(),
            &[action("Axis::Value::Drive", &[axis(json!("L0"))])],
        );
        drive["DriveMode"] = json!("RelativeNegativeOnly");
        drive["Invert"] = json!(true);

        let mut press = shortcut(
            "ButtonPress",
            tcode_button(),
            &[
                action(
                    "Axis::Value::Set",
                    &[
                        axis(json!("L0")),
                        scalar("Double", json!(0.28125)),
                        scalar("Double", json!(0)),
                    ],
                ),
                action(
                    "Script::SkipGap",
                    &[axis(Value::Null), scalar("Double", json!(1.5))],
                ),
                action("Media::PlayPause::Toggle", &[]),
            ],
        );
        press["HandleRepeating"] = json!(true);

        let unsupported = shortcut(
            "ButtonPress",
            tcode_button(),
            &[
                action(
                    "Axis::Value::Set",
                    &[
                        axis(json!("L0")),
                        scalar("Double", json!(0.5)),
                        scalar("Double", json!(1)),
                    ],
                ),
                action("Extension::Stop", &[]),
            ],
        );
        let credential = shortcut(
            "ButtonPress",
            tcode_button(),
            &[action(
                "The Handy/1::ConnectionKey::Set",
                &[scalar("String", json!("private-shortcut-fixture"))],
            )],
        );
        let profile = json!({
            "ConfigVersion": 44,
            "OutputTarget": {"Items": [{
                "$type": "MultiFunPlayer.OutputTarget.ViewModels.TheHandyOutputTarget, MultiFunPlayer",
                "$index": 1
            }]},
            "Shortcut": {"Shortcuts": [held, drive, unsupported, credential, press]}
        });
        let mut bytes = b"\xEF\xBB\xBF".to_vec();
        bytes.extend(serde_json::to_vec_pretty(&profile)?);
        let dir = tempfile::tempdir()?;
        fs::write(dir.path().join("MultiFunPlayer.config.json"), &bytes)?;
        let storage = SettingsFile::new(dir.path().join("settings.json"));
        let migrated = DesktopSettings::load(&storage)?;
        assert!(!fs::read_to_string(storage.path())?.contains("private-shortcut-fixture"));
        assert_eq!(migrated.global_offset, 0.0);
        let actual = serde_json::to_value(&migrated.shortcuts.buttons)?;
        assert_eq!(
            actual,
            json!([
                {
                    "button": format!("107,{},{}", key::Shift_R, key::Control_L),
                    "input_kind": "keyboard",
                    "trigger": {"kind": "button_hold", "minimum_duration_ms": 230, "maximum_duration_ms": 987, "mode": "while_holding"},
                    "name": "", "enabled": false, "handle_repeating": false,
                    "actions": [
                        {"name": "Media::ScriptOffset::Set", "value": 0.125, "enabled": true},
                        {"name": "Media::PlayPause::Set", "value": false, "enabled": true},
                        {"name": "Media::ScriptOffset::Set", "value": 0.375, "enabled": true}
                    ]
                },
                {
                    "button": "Test Dial",
                    "trigger": {"kind": "axis_drive", "mode": "relative_negative_only", "invert": true},
                    "name": null, "enabled": true, "handle_repeating": false,
                    "actions": [{"name": "Axis::Value::Drive", "value": "L0", "enabled": true}]
                },
                {
                    "button": "Motion Arm",
                    "trigger": {"kind": "button_press"},
                    "name": null, "enabled": true, "handle_repeating": true,
                    "actions": [
                        {"name": "Axis::Value::Set", "value": {"axis": "L0", "value": 0.28125, "duration": 0.0}, "enabled": true},
                        {"name": "Script::SkipGap", "value": {"axis": null, "value": 1.5}, "enabled": true},
                        {"name": "Media::PlayPause::Toggle", "value": null, "enabled": true}
                    ]
                }
            ])
        );
        let archived: Vec<_> = fs::read_dir(dir.path())?
            .collect::<io::Result<Vec<_>>>()?
            .into_iter()
            .filter(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .starts_with("settings-before-legacy-44-")
            })
            .collect();
        assert_eq!(archived.len(), 1);
        assert!(fs::read(archived[0].path())? == bytes);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(archived[0].metadata()?.permissions().mode() & 0o777, 0o600);
        }
        assert_eq!(
            serde_json::to_value(DesktopSettings::load(&storage)?.shortcuts.buttons)?,
            actual
        );
        Ok(())
    }

    #[test]
    fn original_raw_input_mouse_descriptors_migrate_in_profile_order() -> io::Result<()> {
        // The RawInput records expose only Button or Axis. Bootstrapper's
        // StringEnumConverter writes their exact enum names as strings.
        let buttons = ["XButton2", "Left", "Right", "Middle", "XButton1"];
        let axes = ["MouseHorizontalWheel", "Y", "MouseWheel", "X"];
        let mut records: Vec<_> = buttons
            .iter()
            .map(|name| {
                shortcut(
                    "ButtonRelease",
                    mouse_gesture("Button", name),
                    &[
                        action(
                            "Axis::InvertValue::Set",
                            &[axis(json!("L0")), scalar("Boolean", json!(false))],
                        ),
                        action("Media::PlayPause::Toggle", &[]),
                        action("Axis::InvertValue::Toggle", &[axis(json!("L0"))]),
                        action(
                            "Axis::SpeedLimitSecondsPerStroke::Offset",
                            &[axis(json!("L0")), scalar("Double", json!(-0.125))],
                        ),
                    ],
                )
            })
            .collect();
        records[0]["Enabled"] = json!(false);
        records[0]["Name"] = json!("Spare mouse button");
        records[0]["HandleRepeating"] = json!(true);
        for (name, mode) in axes.into_iter().zip(DriveMode::ALL) {
            let mut record = shortcut(
                "AxisDrive",
                mouse_gesture("Axis", name),
                &[action("Axis::Value::Drive", &[axis(json!("L0"))])],
            );
            record["DriveMode"] = json!(mode.name());
            record["Invert"] = json!(true);
            records.push(record);
        }

        let profile = json!({"ConfigVersion": 44, "Shortcut": {"Shortcuts": records}});
        let dir = tempfile::tempdir()?;
        fs::write(
            dir.path().join("MultiFunPlayer.config.json"),
            serde_json::to_vec(&profile)?,
        )?;
        let storage = SettingsFile::new(dir.path().join("settings.json"));
        let settings = DesktopSettings::load(&storage)?;
        let bindings = &settings.shortcuts.buttons;
        assert_eq!(
            bindings
                .iter()
                .map(|binding| binding.input.as_str())
                .collect::<Vec<_>>(),
            buttons.into_iter().chain(axes).collect::<Vec<_>>(),
        );
        assert!(
            bindings
                .iter()
                .all(|binding| binding.input_kind == InputKind::Mouse)
        );
        assert_eq!(bindings[0].name.as_deref(), Some("Spare mouse button"));
        assert!(!bindings[0].enabled);
        assert!(bindings[0].handle_repeating);
        assert_eq!(bindings[0].trigger, Trigger::ButtonRelease);
        assert_eq!(
            serde_json::to_value(&bindings[0].actions)?,
            json!([
                {"name": "Axis::InvertScript::Set", "value": {"axis": "L0", "enabled": false}, "enabled": true},
                {"name": "Media::PlayPause::Toggle", "value": null, "enabled": true},
                {"name": "Axis::InvertScript::Toggle", "value": "L0", "enabled": true},
                {"name": "Axis::SpeedLimitSecondsPerUnit::Offset", "value": {"axis": "L0", "value": -0.125}, "enabled": true}
            ]),
        );
        for (binding, mode) in bindings[buttons.len()..].iter().zip(DriveMode::ALL) {
            assert_eq!(binding.trigger, Trigger::AxisDrive { mode, invert: true });
            assert_eq!(binding.actions[0].text(), Some("L0"));
        }
        assert_eq!(
            serde_json::to_value(DesktopSettings::load(&storage)?.shortcuts.buttons)?,
            serde_json::to_value(bindings)?,
        );
        Ok(())
    }

    #[test]
    fn original_bindings_with_unowned_or_unknown_controls_are_archived_intact() -> io::Result<()> {
        let toggle = action("Media::PlayPause::Toggle", &[]);
        let mut device_specific = mouse_gesture("Button", "Left");
        device_specific["DeviceId"] = json!(r"HID\VID_1234&PID_5678");
        // GamepadButtonGesture.cs and GamepadAxisGesture.cs both serialize
        // UserIndex. Even 0 describes a Windows slot, with no Linux device ID.
        let gamepad_button = json!({
            "$type": "MultiFunPlayer.Input.XInput.GamepadButtonGestureDescriptor, MultiFunPlayer",
            "UserIndex": 0,
            "Buttons": ["A", "B"],
        });
        let gamepad_axis = json!({
            "$type": "MultiFunPlayer.Input.XInput.GamepadAxisGestureDescriptor, MultiFunPlayer",
            "UserIndex": 3,
            "Axis": "RightThumbY",
        });
        let mut controller = shortcut("ButtonPress", gamepad_button, std::slice::from_ref(&toggle));
        controller["Name"] = json!("Old controller");
        controller["Enabled"] = json!(false);
        let records = [
            controller,
            shortcut("AxisThreshold", gamepad_axis, std::slice::from_ref(&toggle)),
            shortcut(
                "ButtonPress",
                device_specific,
                std::slice::from_ref(&toggle),
            ),
            shortcut(
                "ButtonPress",
                mouse_gesture("Button", "Button6"),
                std::slice::from_ref(&toggle),
            ),
            shortcut(
                "AxisThreshold",
                mouse_gesture("Axis", "Z"),
                std::slice::from_ref(&toggle),
            ),
            shortcut(
                "ButtonPress",
                mouse_gesture("Axis", "X"),
                std::slice::from_ref(&toggle),
            ),
            shortcut(
                "ButtonUnknown",
                mouse_gesture("Button", "Left"),
                std::slice::from_ref(&toggle),
            ),
            shortcut(
                "ButtonPress",
                mouse_gesture("Button", "Middle"),
                &[
                    toggle.clone(),
                    action(
                        "Axis::InvertValue::Set",
                        &[axis(json!("L0")), scalar("Int32", json!(1))],
                    ),
                ],
            ),
            shortcut(
                "ButtonPress",
                mouse_gesture("Button", "Right"),
                &[
                    toggle.clone(),
                    action(
                        "Shortcut::Enabled::Toggle",
                        &[scalar("String", json!("Old controller"))],
                    ),
                ],
            ),
            shortcut(
                "ButtonPress",
                mouse_gesture("Button", "XButton1"),
                &[toggle],
            ),
        ];
        let profile = json!({"ConfigVersion": 44, "Shortcut": {"Shortcuts": records}});
        let bytes = serde_json::to_vec(&profile)?;
        let dir = tempfile::tempdir()?;
        fs::write(dir.path().join("MultiFunPlayer.config.json"), &bytes)?;
        let storage = SettingsFile::new(dir.path().join("settings.json"));
        let migrated = DesktopSettings::load(&storage)?;
        let [binding] = migrated.shortcuts.buttons.as_slice() else {
            panic!("expected only the portable mouse binding");
        };
        assert_eq!(binding.input, "XButton1");
        let entries = fs::read_dir(dir.path())?.collect::<io::Result<Vec<_>>>()?;
        let [archive] = entries
            .iter()
            .filter(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .starts_with("settings-before-legacy-44-")
            })
            .collect::<Vec<_>>()[..]
        else {
            panic!("expected one original profile archive");
        };
        assert_eq!(fs::read(archive.path())?, bytes);
        Ok(())
    }

    #[test]
    fn original_indexed_ranges_and_flattened_curves_use_native_action_settings()
    -> Result<(), serde_json::Error> {
        let mut offset = shortcut(
            "AxisOffset",
            tcode_axis(),
            &[action(
                "Serial/2::Axis::Range::Middle::Drive",
                &[
                    axis(json!("L0")),
                    scalar("Double", json!(0.125)),
                    scalar("Double", json!(0.875)),
                ],
            )],
        );
        offset["OffsetMode"] = json!("AbsoluteJoystick");
        offset["Speed"] = json!(0.15625);
        offset["Invert"] = json!(true);
        let release = shortcut(
            "ButtonRelease",
            tcode_button(),
            &[action(
                "MotionProvider::Custom Curve::Points::Set",
                &[
                    axis(json!("L0")),
                    json!({
                        "$type": format!("{CURVE}, MultiFunPlayer"),
                        "Points": ["0,0", "1.5,0.875"],
                        "Duration": 2.0,
                        "InterpolationType": "Pchip"
                    }),
                ],
            )],
        );
        let missing_output = shortcut(
            "ButtonPress",
            tcode_button(),
            &[
                action("Serial/3::Connection::Connect", &[]),
                action("Media::PlayPause::Toggle", &[]),
            ],
        );
        let mut settings = DesktopSettings::default();
        settings
            .output_order
            .push(super::super::OutputId::serial(2));
        LegacyShortcuts(json!({"Shortcuts": [offset, release, missing_output]}))
            .apply(&mut settings);
        let [offset, release] = settings.shortcuts.buttons.as_slice() else {
            panic!("expected the range and curve bindings");
        };
        assert_eq!(
            serde_json::to_value(offset.trigger)?,
            json!({
                "kind": "axis_offset", "mode": "absolute_joystick", "speed": 0.15625, "invert": true,
            })
        );
        assert_eq!(
            serde_json::to_value(&offset.actions[0].value)?,
            json!({
                "axis": "L0", "minimum_limit": 0.125, "maximum_limit": 0.875
            })
        );
        let Some(curve) = release.actions[0].axis_curve_points() else {
            panic!("expected a native curve setting");
        };
        assert_eq!(curve.axis, Some(AxisId::STROKE));
        assert_eq!(curve.duration, 2.0);
        assert_eq!(curve.interpolation, rfp_core::math::Interpolation::Pchip);
        assert_eq!(
            &*curve.points,
            &[Keyframe::new(0.0, 0.0), Keyframe::new(1.5, 0.875)]
        );
        Ok(())
    }

    #[test]
    fn rejects_missing_typed_values_unknown_modes_mismatched_gestures_and_partial_sequences()
    -> Result<(), serde_json::Error> {
        let mut wrong_trigger = shortcut("AxisOffset", tcode_axis(), &[]);
        wrong_trigger["OffsetMode"] = json!("Unrecognized");
        let invalid_axis = json!({"$type": format!("{DEVICE_AXIS}, MultiFunPlayer")});
        let scope = action(
            "Script::SkipGap",
            &[invalid_axis, scalar("Double", json!(1))],
        );
        let plugin = action("Volatile plugin", &[]);
        let mut unsupported = shortcut("ButtonPress", tcode_button(), &[plugin]);
        unsupported["Name"] = json!("Duplicate");
        let mut duplicate = shortcut("ButtonClick", tcode_button(), &[]);
        duplicate["Name"] = json!("Duplicate");
        let references_duplicate = shortcut(
            "ButtonPress",
            tcode_button(),
            &[
                action(
                    "Shortcut::Enabled::Toggle",
                    &[scalar("String", json!("Duplicate"))],
                ),
                action("Media::PlayPause::Toggle", &[]),
            ],
        );
        let mut null_flag = shortcut("ButtonPress", tcode_button(), &[]);
        null_flag["Enabled"] = Value::Null;
        let profile = json!({"Shortcuts": [
            wrong_trigger,
            shortcut("AxisDrive", tcode_button(), &[]),
            shortcut("ButtonPress", tcode_button(), &[scope]),
            shortcut("ButtonPress", tcode_button(), &[action("Axis::Value::Drive", &[axis(json!("L0"))])]),
            null_flag,
            references_duplicate,
            unsupported,
            duplicate
        ]});
        let mut settings = DesktopSettings::default();
        LegacyShortcuts(profile).apply(&mut settings);
        assert_eq!(settings.shortcuts.buttons.len(), 1);
        assert_eq!(
            settings.shortcuts.buttons[0].name.as_deref(),
            Some("Duplicate")
        );
        let saved = serde_json::to_value(settings.shortcuts.buttons[0].trigger)?;
        assert_eq!(
            saved,
            json!({"kind": "button_click", "count": 1, "maximum_interval_ms": 200})
        );
        Ok(())
    }
}
