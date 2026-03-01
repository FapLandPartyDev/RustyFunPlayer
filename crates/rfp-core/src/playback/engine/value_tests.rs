//! Output polling must retain the original partial-commit witness. Complete
//! UI snapshots deliberately cannot represent this intermediate state.

use super::{Engine, EngineError};
use crate::axis::AxisId;

#[test]
fn external_transition_is_clamped_and_remains_subject_to_motion_limits()
-> Result<(), Box<dyn std::error::Error>> {
    use crate::playback::providers::ProviderBank;

    let id = AxisId::STROKE;
    let mut engine = Engine::new([(id, 0.5)])?;
    let axis = engine.axis_mut(id).ok_or("missing axis")?;
    axis.settings.auto_home_enabled = false;
    axis.settings.speed_limit_enabled = true;
    axis.settings.speed_limit_units_per_second = 0.1;
    engine.set_axis_value(id, 0.25)?;
    let values = engine.live_values();
    engine.set_axis_transition(id, 2.0, 1.0)?;
    assert_eq!(values.get(id), Some(0.25));
    assert!(matches!(
        engine.set_axis_transition(id, 0.0, f64::NAN),
        Err(EngineError::InvalidTransition(axis)) if axis == id
    ));

    let mut providers = ProviderBank::new([(id, 0)])?;
    engine.tick(0.25, &mut providers)?;
    let axis = engine.axis(id).ok_or("missing axis")?.state();
    assert_eq!(axis.transition_value, 0.4375);
    assert_eq!(values.get(id), Some(0.275));
    assert!(axis.is_speed_limited);
    engine
        .axis_mut(id)
        .ok_or("missing axis")?
        .settings
        .speed_limit_enabled = false;
    engine.set_axis_transition(id, f64::NEG_INFINITY, -0.125)?;
    engine.tick(0.25, &mut providers)?;
    assert_eq!(values.get(id), Some(0.0));
    engine.set_axis_transition(id, f64::NAN, 0.125)?;
    engine.tick(0.25, &mut providers)?;
    assert_eq!(values.get(id), Some(0.0));
    assert!(
        engine
            .axis(id)
            .ok_or("missing axis")?
            .state()
            .transition_value
            .is_nan()
    );
    Ok(())
}

#[test]
fn relative_transitions_append_to_the_current_target_and_keep_remaining_time()
-> Result<(), Box<dyn std::error::Error>> {
    use crate::playback::providers::ProviderBank;

    let id = AxisId::STROKE;
    let mut engine = Engine::new([(id, 0.5)])?;
    let mut providers = ProviderBank::new([(id, 0)])?;
    engine
        .axis_mut(id)
        .ok_or("missing axis")?
        .settings
        .auto_home_enabled = false;
    engine.set_axis_value(id, 0.25)?;
    let values = engine.live_values();
    engine.set_axis_transition(id, 0.5, 1.0)?;
    engine.tick(0.25, &mut providers)?;
    assert_eq!(values.get(id), Some(0.3125));

    engine.offset_axis_transition(id, 0.25, 0.5)?;
    engine.tick(0.25, &mut providers)?;
    assert_eq!(values.get(id), Some(0.4));
    engine.tick(1.0, &mut providers)?;
    assert_eq!(values.get(id), Some(0.75));

    engine.offset_axis_transition(id, -0.5, 0.0)?;
    engine.tick(0.25, &mut providers)?;
    assert_eq!(values.get(id), Some(0.25));
    Ok(())
}

#[test]
fn independent_axis_commits_publish_before_the_remaining_axes()
-> Result<(), Box<dyn std::error::Error>> {
    let first = AxisId::STROKE;
    let second = "R0".parse()?;
    let mut engine = Engine::new([(first, 0.5), (second, 0.5)])?;
    for axis in &mut engine.axes {
        axis.state.value = 0.25;
        axis.context.value = 0.75;
        axis.context.index = axis.state.index;
    }
    let values = engine.live_values();
    let same_values = engine.live_values();
    assert!(std::sync::Arc::ptr_eq(&values.0, &same_values.0));
    let last = engine.axes[0].state;
    engine.axes[0].commit(&last, 0.01, Some(&values.0[0].bits))?;
    assert_eq!(values.get(first), Some(0.75));
    assert_eq!(values.get(second), Some(0.25));
    assert_eq!(engine.axes[1].state.value, 0.25);
    let last = engine.axes[1].state;
    engine.axes[1].commit(&last, 0.01, Some(&values.0[1].bits))?;
    assert_eq!(values.get(second), Some(0.75));
    Ok(())
}

#[test]
fn output_provider_clamps_before_default_fallback_and_preserves_nan_and_zero_bits()
-> Result<(), Box<dyn std::error::Error>> {
    let id = AxisId::STROKE;
    for (input, expected) in [
        (f64::INFINITY.to_bits(), 1.0_f64.to_bits()),
        (f64::NEG_INFINITY.to_bits(), 0),
        (0, 0),
        (1_u64 << 63, 1_u64 << 63),
        (0.25_f64.to_bits(), 0.25_f64.to_bits()),
        (0x7ff8_0000_0000_1234, 0x7ff8_0000_0000_1234),
        (0xfff0_0000_0000_5678, 0xfff0_0000_0000_5678),
    ] {
        let mut engine = Engine::new([(id, 0.5)])?;
        engine.axes[0].state.value = f64::from_bits(input);
        let values = engine.live_values();
        assert_eq!(values.get(id).ok_or("missing axis")?.to_bits(), expected);
        assert_eq!(engine.axes[0].state.value.to_bits(), input);
        assert_eq!(values.get("Z9".parse()?), None);
    }
    Ok(())
}

#[test]
fn host_value_assignment_is_immediate_and_raw_replay_is_closed_after_attachment()
-> Result<(), Box<dyn std::error::Error>> {
    let id = AxisId::STROKE;
    let mut engine = Engine::new([(id, 0.5)])?;
    engine.set_axis_value(id, 0.25)?;
    let values = engine.live_values();
    engine.set_axis_value(id, 0.75)?;
    assert_eq!(values.get(id), Some(0.75));
    assert!(matches!(
        engine.initialize_axis_state(id, Default::default()),
        Err(EngineError::LiveValuesAttached)
    ));
    assert_eq!(values.get(id), Some(0.75));
    engine.set_axis_value(id, f64::INFINITY)?;
    assert_eq!(
        engine.axis(id).ok_or("missing axis")?.state().value,
        f64::INFINITY
    );
    assert_eq!(values.get(id), Some(1.0));
    Ok(())
}

#[test]
fn quiescence_waits_for_auto_home_transitions_and_playback()
-> Result<(), Box<dyn std::error::Error>> {
    use crate::playback::providers::ProviderBank;

    let id = AxisId::STROKE;
    let mut engine = Engine::new([(id, 0.5)])?;
    engine.sync.duration = 0.0;
    let axis = engine.axis_mut(id).ok_or("missing axis")?;
    axis.settings.selected_motion_provider = None;
    axis.settings.auto_home_enabled = true;
    axis.settings.auto_home_delay = 0.05;
    axis.settings.auto_home_duration = 0.05;
    axis.settings.auto_home_target = 0.5;
    engine.set_axis_value(id, 0.25)?;
    let mut providers = ProviderBank::new([(id, 0)])?;
    // The delay changes no value, but a later tick still starts homing.
    engine.tick(0.01, &mut providers)?;
    assert!(!engine.is_quiescent());
    for _ in 0..20 {
        engine.tick(0.01, &mut providers)?;
    }
    assert_eq!(engine.axis(id).ok_or("missing axis")?.state().value, 0.5);
    // A settled auto-home timer still accumulates, so it keeps the cadence.
    assert!(!engine.is_quiescent());
    engine
        .axis_mut(id)
        .ok_or("missing axis")?
        .settings
        .auto_home_enabled = false;
    assert!(engine.is_quiescent());

    engine.set_axis_transition(id, 0.75, 0.05)?;
    assert!(!engine.is_quiescent());
    for _ in 0..30 {
        engine.tick(0.01, &mut providers)?;
    }
    // Completed transitions resume the quiescent state.
    assert!(engine.is_quiescent());
    engine.playing = true;
    assert!(!engine.is_quiescent());
    Ok(())
}

#[test]
fn settled_auto_home_time_keeps_accumulating_for_later_setting_changes()
-> Result<(), Box<dyn std::error::Error>> {
    use crate::playback::providers::ProviderBank;

    let id = AxisId::STROKE;
    let mut engine = Engine::new([(id, 0.5)])?;
    engine.sync.duration = 0.0;
    let axis = engine.axis_mut(id).ok_or("missing axis")?;
    axis.settings.selected_motion_provider = None;
    axis.settings.auto_home_enabled = true;
    axis.settings.auto_home_delay = 0.05;
    axis.settings.auto_home_duration = 0.05;
    axis.settings.auto_home_target = 0.5;
    engine.set_axis_value(id, 0.25)?;
    let mut providers = ProviderBank::new([(id, 0)])?;
    // A long settled pause at the original 10 ms paused cadence.
    for _ in 0..300 {
        engine.tick(0.01, &mut providers)?;
    }
    let state = *engine.axis(id).ok_or("missing axis")?.state();
    assert_eq!(state.value, 0.5);
    assert!((state.auto_home_time - 3.0).abs() < 1e-9);
    // The original compares a longer duration with the whole pause, so the
    // axis remains at the target instead of homing again from 0.25.
    engine
        .axis_mut(id)
        .ok_or("missing axis")?
        .settings
        .auto_home_duration = 2.0;
    engine.tick(0.01, &mut providers)?;
    assert_eq!(engine.axis(id).ok_or("missing axis")?.state().value, 0.5);
    Ok(())
}

#[test]
fn settings_changes_advance_the_settings_revision_and_ticks_do_not()
-> Result<(), Box<dyn std::error::Error>> {
    use crate::playback::{AxisControl, providers::ProviderBank};

    let id = AxisId::STROKE;
    let mut engine = Engine::new([(id, 0.5)])?;
    let mut providers = ProviderBank::new([(id, 0)])?;
    let revision = |engine: &Engine| engine.axis(id).map(|axis| axis.settings_revision());
    let mut previous = revision(&engine);
    engine.tick(0.01, &mut providers)?;
    assert_eq!(revision(&engine), previous);

    engine.control_axis(id, AxisControl::AutoHomeDelay(2.0))?;
    assert_ne!(revision(&engine), previous);
    previous = revision(&engine);
    engine.set_all_script_locks(Some(true));
    assert_ne!(revision(&engine), previous);
    previous = revision(&engine);
    engine.axis_mut(id).ok_or("missing axis")?.settings.offset = 0.25;
    assert_ne!(revision(&engine), previous);
    Ok(())
}

#[test]
fn scene_joins_move_from_the_current_value_instead_of_synchronizing()
-> Result<(), Box<dyn std::error::Error>> {
    use std::{convert::Infallible, sync::Arc};

    use crate::{
        keyframes::{Keyframe, Keyframes},
        math::Interpolation,
        playback::providers::ProviderBank,
        script::{Origin, Resource, ResourceKind},
    };

    let id = AxisId::STROKE;
    let mut engine = Engine::new([(id, 0.5)])?;
    let mut providers = ProviderBank::new([(id, 0)])?;
    let settings = &mut engine.axis_mut(id).ok_or("missing axis")?.settings;
    settings.auto_home_enabled = false;
    settings.interpolation = Interpolation::Linear;
    engine.set_scene_joins(true);
    engine.set_axis_value(id, 0.9)?;
    let values = engine.live_values();
    let frames = [(0.0, 0.0), (1.0, 1.0), (2.0, 0.0), (3.0, 1.0), (4.0, 0.0)]
        .map(|(position, value)| Keyframe::new(position, value));
    let script = Arc::new(Resource {
        kind: ResourceKind::Script,
        origin: Origin::new(Some("scene.funscript"), None),
        keyframes: Some(Arc::new(Keyframes::from_frames(frames))),
        chapters: None,
        bookmarks: None,
    });
    engine.set_script(id, Some(script), &mut |_, _| Ok::<_, Infallible>(()))?;
    engine.media_playing_changed(true)?;
    engine.media_position_changed(1.25, true)?;
    let mut value_at = |engine: &mut Engine, elapsed| -> Result<f64, Box<dyn std::error::Error>> {
        engine.tick(elapsed, &mut providers)?;
        Ok(values.get(id).ok_or("no value")?)
    };
    // The scene starts where the axis is.
    assert_eq!(value_at(&mut engine, 0.25)?, 0.9);
    // It moves to the next point, 0 at 2 s, instead of the script's 0.25.
    assert_eq!(value_at(&mut engine, 0.25)?, 0.45);
    assert_eq!(
        engine.axis(id).ok_or("missing axis")?.state().sync_time,
        0.0
    );
    assert_eq!(value_at(&mut engine, 0.25)?, 0.0);

    // A point nearer than the previous one gives way to the one after it,
    // so the axis holds at 0 until 4 s instead of rising to 1 at 3 s.
    engine.media_position_changed(2.625, true)?;
    assert_eq!(value_at(&mut engine, 0.125)?, 0.0);
    assert_eq!(value_at(&mut engine, 0.25)?, 0.0);
    assert_eq!(
        engine.axis(id).ok_or("missing axis")?.state().sync_time,
        0.0
    );

    // Pausing holds the value without synchronizing.
    engine.media_playing_changed(false)?;
    assert_eq!(value_at(&mut engine, 0.5)?, 0.0);
    assert_eq!(
        engine.axis(id).ok_or("missing axis")?.state().sync_time,
        0.0
    );
    Ok(())
}

#[test]
fn a_scene_join_starts_where_a_value_smart_limit_holds_the_axis()
-> Result<(), Box<dyn std::error::Error>> {
    use std::{convert::Infallible, sync::Arc};

    use crate::{
        keyframes::{Keyframe, Keyframes},
        math::Interpolation,
        playback::{LimitPoint, SmartLimitMode, providers::ProviderBank},
        script::{Origin, Resource, ResourceKind},
    };

    let (id, input) = (AxisId::STROKE, AxisId::SR6[3]);
    let mut engine = Engine::new([(id, 0.5), (input, 0.5)])?;
    let mut providers = ProviderBank::new([(id, 0), (input, 0)])?;
    for axis in [id, input] {
        engine
            .axis_mut(axis)
            .ok_or("missing axis")?
            .settings
            .auto_home_enabled = false;
    }
    let settings = &mut engine.axis_mut(id).ok_or("missing axis")?.settings;
    settings.interpolation = Interpolation::Linear;
    // Half way between the script and 0.5, whatever the input.
    settings.smart_limit_input_axis = Some(input);
    settings.smart_limit_mode = SmartLimitMode::Value;
    settings.smart_limit_target = 0.5;
    settings.smart_limit_points = vec![
        LimitPoint {
            input: 0.0,
            output: 50.0,
        },
        LimitPoint {
            input: 100.0,
            output: 50.0,
        },
    ];
    engine.set_scene_joins(true);
    engine.set_axis_value(input, 0.5)?;
    engine.set_axis_value(id, 0.7)?;
    let values = engine.live_values();
    let frames = [(0.0, 0.0), (1.0, 1.0), (2.0, 0.0)]
        .map(|(position, value)| Keyframe::new(position, value));
    let script = Arc::new(Resource {
        kind: ResourceKind::Script,
        origin: Origin::new(Some("scene.funscript"), None),
        keyframes: Some(Arc::new(Keyframes::from_frames(frames))),
        chapters: None,
        bookmarks: None,
    });
    engine.set_script(id, Some(script), &mut |_, _| Ok::<_, Infallible>(()))?;
    engine.media_playing_changed(true)?;
    engine.media_position_changed(1.25, true)?;
    engine.tick(0.25, &mut providers)?;
    // The limit applies once: the join does not jump to 0.6.
    let value = values.get(id).ok_or("no value")?;
    assert!((value - 0.7).abs() < 1e-9, "{value}");
    Ok(())
}

#[test]
fn a_scene_join_near_the_last_point_still_moves_to_it() -> Result<(), Box<dyn std::error::Error>> {
    use std::{convert::Infallible, sync::Arc};

    use crate::{
        keyframes::{Keyframe, Keyframes},
        math::Interpolation,
        playback::providers::ProviderBank,
        script::{Origin, Resource, ResourceKind},
    };

    let id = AxisId::STROKE;
    let mut engine = Engine::new([(id, 0.5)])?;
    let mut providers = ProviderBank::new([(id, 0)])?;
    let settings = &mut engine.axis_mut(id).ok_or("missing axis")?.settings;
    settings.auto_home_enabled = false;
    settings.interpolation = Interpolation::Step;
    engine.set_scene_joins(true);
    engine.set_axis_value(id, 0.2)?;
    let values = engine.live_values();
    let frames = [(0.0, 0.0), (1.0, 1.0)].map(|(position, value)| Keyframe::new(position, value));
    let script = Arc::new(Resource {
        kind: ResourceKind::Script,
        origin: Origin::new(Some("scene.funscript"), None),
        keyframes: Some(Arc::new(Keyframes::from_frames(frames))),
        chapters: None,
        bookmarks: None,
    });
    engine.set_script(id, Some(script), &mut |_, _| Ok::<_, Infallible>(()))?;
    engine.media_playing_changed(true)?;
    // The last point is nearer than the previous one, but nothing follows
    // it, so the join moves to it instead of jumping to the script's value.
    engine.media_position_changed(0.75, true)?;
    engine.tick(0.0, &mut providers)?;
    let value = values.get(id).ok_or("no value")?;
    assert!((value - 0.2).abs() < 1e-9, "{value}");
    // Reaching the last point exactly, the join ends at it even where plain
    // sampling, here a step, has no next point to move to.
    engine.tick(0.25, &mut providers)?;
    assert_eq!(values.get(id), Some(1.0));
    Ok(())
}

#[test]
fn external_motion_takes_precedence_over_a_selected_motion_provider()
-> Result<(), Box<dyn std::error::Error>> {
    use crate::playback::providers::ProviderBank;

    let id: AxisId = "R0".parse()?;
    let mut engine = Engine::new([(id, 0.5)])?;
    let axis = engine.axis_mut(id).ok_or("missing axis")?;
    assert!(axis.settings.selected_motion_provider.is_some());
    axis.settings.auto_home_enabled = false;
    engine.set_axis_value(id, 0.5)?;
    let values = engine.live_values();
    let mut providers = ProviderBank::new([(id, 0)])?;

    // As in the original, a transition defers to the selected provider.
    engine.set_axis_transition(id, 1.0, 0.0)?;
    engine.tick(0.01, &mut providers)?;
    assert_eq!(values.get(id), Some(0.5));

    engine.set_axis_external_motion(id, 0.0, 0.1)?;
    engine.tick(0.05, &mut providers)?;
    assert_eq!(values.get(id), Some(0.25));
    engine.tick(0.05, &mut providers)?;
    assert_eq!(values.get(id), Some(0.0));
    // A completed move leaves the axis where it ended.
    engine.tick(0.05, &mut providers)?;
    assert_eq!(values.get(id), Some(0.0));
    Ok(())
}
