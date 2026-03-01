use rfp_core::tcode::input::Gesture;

use super::{
    ActionBinding, ActionValue, CAPTURE_TIME, Capture, Duration, GestureValue, InputGesture,
    InputOwner, Instant, OutputId, ShortcutBinding, ShortcutInput, ThresholdMode, Trigger, native,
};
use crate::app::settings::OutputKind;

#[test]
fn source_auto_connect_actions_keep_the_original_boolean_contract() {
    for source in [
        "MPV",
        "Internal",
        "OFS",
        "VLC",
        "MPC-HC",
        "Whirligig",
        "DeoVR",
        "HereSphere",
        "Emby",
        "Jellyfin",
        "Plex",
    ] {
        let set = format!("{source}::AutoConnectEnabled::Set");
        let toggle = format!("{source}::AutoConnectEnabled::Toggle");
        assert!(native::catalog().contains_key(&toggle));
        assert_eq!(
            native::boolean_label(&set).map(|label| label(&crate::i18n::tr())),
            Some("Enable auto connect".to_owned())
        );
        assert!(native::source_auto_connect_setting(&set));
        assert!(native::rejects_numeric_value(&set));
        assert!(native::rejects_numeric_value(&toggle));
        assert!(native::boolean_label(&toggle).is_none());
    }
    assert!(!native::catalog().contains_key("Web::AutoConnectEnabled::Set"));
}

#[test]
fn sync_bindings_keep_legacy_numeric_values_and_validate_typed_axes() -> serde_json::Result<()> {
    for name in [
        "Axis::Sync",
        "Axis::Sync::Cancel",
        "Axis::SyncAll",
        "Axis::SyncAll::Cancel",
    ] {
        let legacy = ActionBinding {
            name: name.into(),
            value: Some(ActionValue::Number(-0.0)),
            enabled: false,
        };
        assert!(legacy.valid_clipboard());
        assert!(!legacy.compatible_with_native());
        let restored: ActionBinding = serde_json::from_str(&serde_json::to_string(&legacy)?)?;
        assert_eq!(
            restored.number().map(f64::to_bits),
            Some((-0.0f64).to_bits())
        );
        assert!(!restored.enabled);
    }

    let mut target = ActionBinding {
        name: "Axis::Sync".into(),
        value: Some(ActionValue::Text("L1".into())),
        enabled: true,
    };
    assert!(target.valid_clipboard());
    assert!(target.compatible_with_native());
    target.value = Some(ActionValue::Text("l1".into()));
    assert!(!target.valid_clipboard());
    Ok(())
}

#[test]
fn custom_curve_shortcut_clipboard_preserves_its_time_domain() -> serde_json::Result<()> {
    let make_action = |duration, points| {
        serde_json::from_value::<ActionBinding>(serde_json::json!({
            "name": "MotionProvider::Custom Curve::Points::Set",
            "value": {
                "axis": "R1",
                "duration": duration,
                "interpolation": "step",
                "points": points,
            }
        }))
    };
    let points = serde_json::json!([
        {"position": -0.0, "value": 0.1},
        {"position": 2.0, "value": 0.9},
    ]);
    let valid = make_action(2.0, points.clone())?;
    assert!(valid.valid_clipboard() && valid.compatible_with_native());
    let encoded = serde_json::to_value(valid)?;
    assert_eq!(encoded["value"]["points"], points);
    assert_eq!(
        encoded["value"]["points"][0]["position"]
            .as_f64()
            .map(f64::to_bits),
        Some((-0.0f64).to_bits()),
    );
    assert!(!make_action(1.0, points)?.valid_clipboard());
    assert!(!make_action(61.0, serde_json::json!([]))?.valid_clipboard());
    assert!(make_action(1.0, serde_json::json!([]))?.valid_clipboard());
    Ok(())
}

#[test]
fn smart_limit_shortcut_clipboard_requires_ordered_percentage_points() -> serde_json::Result<()> {
    let points = serde_json::json!({
        "axis": "L0",
        "points": [{"input": -0.0, "output": 100.0}, {"input": 100.0, "output": 0.0}],
    });
    let make_action = |value| {
        serde_json::from_value::<ActionBinding>(serde_json::json!({
            "name": "Axis::SmartLimitPoints::Set",
            "value": value,
        }))
    };
    let valid = make_action(points.clone())?;
    assert!(valid.valid_clipboard() && valid.compatible_with_native());
    let output = serde_json::to_value(valid)?;
    assert_eq!(output["value"], points);
    assert_eq!(
        output["value"]["points"][0]["input"]
            .as_f64()
            .map(f64::to_bits),
        Some((-0.0_f64).to_bits())
    );
    let reversed =
        serde_json::json!({"axis": "L0", "points": [points["points"][1], points["points"][0]]});
    assert!(!make_action(reversed)?.valid_clipboard());
    assert!(!make_action(serde_json::json!({"axis": null, "points": []}))?.valid_clipboard());
    Ok(())
}

#[test]
fn axis_set_clipboard_keeps_typed_flags_and_legacy_numbers() -> serde_json::Result<()> {
    let enabled = serde_json::json!({
        "name": "Axis::Bypass::Script::Set",
        "value": {"axis": "L1", "enabled": true}
    });
    let decoded: ActionBinding = serde_json::from_value(enabled.clone())?;
    assert!(decoded.valid_clipboard() && decoded.compatible_with_native());
    let decoded = serde_json::to_value(decoded)?;
    assert_eq!(decoded["value"], enabled["value"]);

    let unresolved: ActionBinding = serde_json::from_value(serde_json::json!({
        "name": "Axis::Bypass::MotionProvider::Set",
        "value": {"axis": null, "enabled": true}
    }))?;
    assert!(unresolved.valid_clipboard() && unresolved.compatible_with_native());
    assert!(
        unresolved
            .axis_flag()
            .is_some_and(|flag| flag.axis.is_none() && flag.enabled)
    );

    let mut wrong: ActionBinding = serde_json::from_value(enabled)?;
    wrong.name = "Media::Speed::Set".into();
    assert!(!wrong.valid_clipboard());

    let legacy: ActionBinding =
        serde_json::from_str(r#"{"name":"Axis::Bypass::Script::Set","value":-0.0}"#)?;
    assert!(legacy.valid_clipboard() && !legacy.compatible_with_native());
    assert_eq!(legacy.number().map(f64::to_bits), Some((-0.0f64).to_bits()));
    Ok(())
}

#[test]
fn axis_drive_filters_before_inversion_and_keeps_elapsed_bits() {
    use super::{DriveMode, ShortcutGesture};

    for (mode, value, delta, invert, expected) in [
        (
            DriveMode::RelativeNegativeOnly,
            0.25,
            -0.125,
            true,
            Some(0.125),
        ),
        (DriveMode::RelativeNegativeOnly, 0.25, 0.125, true, None),
        (
            DriveMode::RelativePositiveOnly,
            0.75,
            0.125,
            true,
            Some(-0.125),
        ),
        (DriveMode::RelativePositiveOnly, 0.75, -0.125, true, None),
        (
            DriveMode::RelativeJoystick,
            0.25,
            -0.125,
            false,
            Some(-0.125),
        ),
        (DriveMode::RelativeJoystick, 0.25, 0.125, false, None),
        (DriveMode::RelativeJoystick, 0.75, 0.125, false, Some(0.125)),
        (DriveMode::RelativeJoystick, 0.75, -0.125, false, None),
        (DriveMode::RelativeJoystick, 0.5, 0.125, false, None),
        (DriveMode::Relative, 0.75, 0.0, true, Some(-0.0)),
    ] {
        assert_eq!(
            mode.apply(value, delta, 0.0625, invert),
            expected.map(|value| ShortcutGesture::axis(value, 0.0625, false)),
        );
    }
}

#[test]
fn a_new_generation_resets_clicks_after_another_transport() {
    let start = Instant::now();
    let interval = Duration::from_millis(200);
    let mut pending = super::PendingButton::new(super::ButtonSequence::Click {
        state: Default::default(),
        count: 1,
        interval,
    });
    pending.observe_source(InputOwner::Output(OutputKind::Serial.into(), 1));
    pending.sequence.update(true, start);
    pending.observe_source(InputOwner::Output(OutputKind::Udp.into(), 1));
    pending.sequence.update(false, start);
    assert_eq!(pending.sequence.deadline(), Some(start + interval));
    pending.observe_source(InputOwner::Output(OutputKind::Serial.into(), 2));
    assert_eq!(pending.sequence.deadline(), None);
    assert!(!pending.sequence.complete(start + interval));
}

#[test]
fn a_new_serial_connection_preserves_another_ports_current_press() {
    let now = Instant::now();
    let interval = Duration::from_millis(200);
    let first = OutputId::serial(0);
    let second = OutputId::serial(1);
    let mut pending = super::PendingButton::new(super::ButtonSequence::Click {
        state: Default::default(),
        count: 1,
        interval,
    });
    pending.observe_source(InputOwner::Output(first, 1));
    pending.sequence.update(true, now);
    pending.sequence.update(false, now);
    assert!(pending.sequence.complete(now + interval));

    pending.observe_source(InputOwner::Output(second, 1));
    pending.sequence.update(true, now + interval);
    pending.observe_source(InputOwner::Output(first, 2));
    assert!(pending.sequence.is_pressed());
    pending.sequence.update(false, now + interval);
    assert!(pending.sequence.complete(now + interval * 2));
}

#[test]
fn capture_uses_serial_receipt_time_and_extends_only_for_new_gestures() {
    let start = Instant::now();
    let mut capture = Capture::new(start);
    let input = |name: &str, received_at| InputGesture {
        owner: InputOwner::Output(OutputKind::Serial.into(), 1),
        name: name.into(),
        value: GestureValue::Button(false),
        received_at,
        editor_generation: 0,
    };
    assert!(!capture.record(input("STALE", start - Duration::from_millis(1))));
    assert!(!capture.record(input("LATE", start + CAPTURE_TIME)));
    let first = start + Duration::from_secs(2);
    assert!(capture.record(input("RESET", first)));
    assert!(!capture.record(input("RESET", first + Duration::from_secs(1))));
    assert_eq!(capture.window.end, first + CAPTURE_TIME);
    assert!(capture.record(input("NEXT", start + CAPTURE_TIME)));
    assert_eq!(
        capture
            .gestures
            .iter()
            .map(|gesture| gesture.name.as_str())
            .collect::<Vec<_>>(),
        ["RESET", "NEXT"]
    );
}

#[test]
fn delayed_input_cannot_cross_editor_lifetimes()
-> Result<(), tokio::sync::mpsc::error::TryRecvError> {
    let (input, mut events) = ShortcutInput::channel();
    input.publish(
        OutputKind::Serial.into(),
        1,
        Gesture::Button {
            name: "RESET",
            pressed: true,
        },
    );
    input.editor_changed();
    let pre_open = events.try_recv()?;
    assert!(!input.accepts(&pre_open));
    input.publish(
        OutputKind::Serial.into(),
        1,
        Gesture::Button {
            name: "RESET",
            pressed: true,
        },
    );
    input.editor_changed();
    let during_edit = events.try_recv()?;
    assert!(!input.accepts(&during_edit));
    input.editor_changed();
    assert!(!input.accepts(&during_edit));
    input.publish(
        OutputKind::Udp.into(),
        1,
        Gesture::Button {
            name: "RESET",
            pressed: false,
        },
    );
    assert!(input.accepts(&events.try_recv()?));
    Ok(())
}

#[test]
fn older_bindings_default_to_enabled_and_disabled_bindings_round_trip()
-> Result<(), serde_json::Error> {
    let mut action: ActionBinding =
        serde_json::from_str(r#"{"name":"Example::Set","value":6.25}"#)?;
    assert!(action.enabled);

    action.enabled = false;
    let restored: ActionBinding = serde_json::from_value(serde_json::to_value(action)?)?;
    assert!(!restored.enabled);
    assert_eq!(restored.name, "Example::Set");
    assert_eq!(restored.number(), Some(6.25));
    Ok(())
}

#[test]
fn the_same_tcode_button_shares_edges_and_recovers_across_reconnects()
-> Result<(), serde_json::Error> {
    let mut shortcut: ShortcutBinding = serde_json::from_str(
        r#"{"button":"RESET","name":null,"handle_repeating":false,"actions":[]}"#,
    )?;
    let input = |kind, generation, pressed| InputGesture {
        owner: InputOwner::Output(kind, generation),
        name: "RESET".into(),
        value: GestureValue::Button(pressed),
        received_at: Instant::now(),
        editor_generation: 0,
    };
    assert!(shortcut.triggered(&input(OutputKind::Serial.into(), 1, true)));
    assert!(!shortcut.triggered(&input(OutputKind::Udp.into(), 1, true)));
    assert!(!shortcut.triggered(&input(OutputKind::Serial.into(), 1, true)));
    assert!(shortcut.triggered(&input(OutputKind::Serial.into(), 2, true)));
    assert!(!shortcut.triggered(&input(OutputKind::Udp.into(), 2, true)));
    assert!(!shortcut.triggered(&input(OutputKind::Udp.into(), 2, false)));
    assert!(shortcut.triggered(&input(OutputKind::Serial.into(), 2, true)));
    Ok(())
}

#[test]
fn threshold_keeps_strict_previous_boundaries_and_original_both_mode() {
    let threshold = 0.5;
    assert!(ThresholdMode::Rising.crosses(threshold, 0.5, 0.25));
    assert!(!ThresholdMode::Rising.crosses(threshold, 0.75, 0.25));
    assert!(ThresholdMode::Falling.crosses(threshold, 0.5, -0.25));
    assert!(!ThresholdMode::Falling.crosses(threshold, 0.25, -0.25));
    assert!(ThresholdMode::Both.crosses(threshold, 0.25, 0.125));
}

#[test]
fn release_requires_press_in_live_owner_and_axis_of_same_name_is_distinct()
-> Result<(), serde_json::Error> {
    let mut shortcut: ShortcutBinding = serde_json::from_str(
        r#"{"button":"KNOB","name":null,"handle_repeating":false,"actions":[]}"#,
    )?;
    assert_eq!(shortcut.trigger, Trigger::ButtonPress);
    shortcut.trigger = Trigger::ButtonRelease;
    let event = |generation, value| InputGesture {
        owner: InputOwner::Output(OutputKind::Serial.into(), generation),
        name: "KNOB".into(),
        value,
        received_at: Instant::now(),
        editor_generation: 0,
    };
    assert!(!shortcut.triggered(&event(1, GestureValue::Button(false))));
    assert!(!shortcut.triggered(&event(1, GestureValue::Button(true))));
    assert!(!shortcut.triggered(&event(
        1,
        GestureValue::Axis {
            value: 0.7,
            delta: 0.5,
            elapsed: 0.0,
        }
    )));
    assert!(shortcut.triggered(&event(1, GestureValue::Button(false))));
    assert!(!shortcut.triggered(&event(1, GestureValue::Button(true))));
    assert!(!shortcut.triggered(&event(2, GestureValue::Button(false))));
    shortcut.handle_repeating = true;
    assert!(shortcut.triggered(&event(2, GestureValue::Button(false))));
    Ok(())
}
