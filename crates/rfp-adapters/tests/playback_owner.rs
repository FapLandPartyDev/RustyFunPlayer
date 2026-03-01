use std::{
    error::Error,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use rfp_adapters::playback::{
    AxisFlag, AxisInput, MediaUpdate, PlaybackAction, PlaybackClient, PlaybackDispatch,
    PlaybackError, PlaybackOwner, PlaybackStatus, ScriptAssignmentToken,
};
use rfp_core::{
    axis::AxisId,
    keyframes::{Keyframe, Keyframes},
    playback::{
        AxisControl, CadenceEvent, Engine, EngineError, ScriptChange, ScriptChangeError,
        providers::ProviderBank,
    },
    script::{Origin, Resource, Script},
    time::TimeSpan,
};

#[derive(Clone, Debug, thiserror::Error)]
#[error("observer failure")]
struct ObserverError;

#[derive(Debug)]
struct Dispatch {
    durations: Arc<Mutex<Vec<f64>>>,
    fail_script: Arc<AtomicBool>,
    dropped: Arc<AtomicBool>,
    ui_began: Arc<AtomicBool>,
    slow_ui: bool,
    fail_ui: bool,
    reenter_client: Arc<Mutex<Option<PlaybackClient<ObserverError>>>>,
    reentry_checked: Arc<AtomicBool>,
    source_generation: Option<u64>,
}

impl PlaybackDispatch for Dispatch {
    type Error = ObserverError;

    fn script_changed(&self, engine: &mut Engine, change: ScriptChange) -> Result<(), Self::Error> {
        let assigned = engine
            .axis(change.axis)
            .ok_or(ObserverError)?
            .script
            .as_ref();
        match (assigned, &change.script) {
            (Some(assigned), Some(message)) => assert!(Arc::ptr_eq(assigned, message)),
            (None, None) => {}
            _ => panic!("script notification precedes assignment"),
        }
        if self.fail_script.swap(false, Ordering::AcqRel) {
            Err(ObserverError)
        } else {
            Ok(())
        }
    }
    fn reload_scripts(&self, engine: &mut Engine) -> Result<(), Self::Error> {
        assert!(engine.sync_bypass);
        Ok(())
    }
    fn duration_changed(&self, engine: &mut Engine) -> Result<(), Self::Error> {
        self.durations
            .lock()
            .map_err(|_| ObserverError)?
            .push(engine.media_duration);
        Ok(())
    }

    fn source_is_current(&self, generation: u64) -> bool {
        self.source_generation == Some(generation)
    }

    fn change_speed(&self, _: &mut Engine, _: f64, _: Option<u64>) -> Result<(), Self::Error> {
        Ok(())
    }

    fn effect(
        &self,
        engine: &mut Engine,
        effect: CadenceEvent,
        _: Option<u64>,
    ) -> Result<(), Self::Error> {
        if effect == CadenceEvent::RefreshUi {
            self.ui_began.store(true, Ordering::Release);
            let client = self
                .reenter_client
                .lock()
                .map_err(|_| ObserverError)?
                .clone();
            if let Some(client) = client {
                assert!(matches!(
                    client.queue(PlaybackAction::ClearLoop),
                    Err(PlaybackError::ReentrantRequest)
                ));
                engine.media_loop.clear();
                self.reentry_checked.store(true, Ordering::Release);
            }
            if self.slow_ui {
                std::thread::sleep(Duration::from_millis(40));
            }
            if self.fail_ui {
                return Err(ObserverError);
            }
        }
        Ok(())
    }
    fn play_pause(&self, _: &mut Engine, _: bool, _: Option<u64>) -> Result<(), Self::Error> {
        Ok(())
    }
}

impl Drop for Dispatch {
    fn drop(&mut self) {
        self.dropped.store(true, Ordering::Release);
    }
}

fn dispatch() -> Dispatch {
    Dispatch {
        durations: Arc::new(Mutex::new(Vec::new())),
        fail_script: Arc::new(AtomicBool::new(false)),
        dropped: Arc::new(AtomicBool::new(false)),
        ui_began: Arc::new(AtomicBool::new(false)),
        slow_ui: false,
        fail_ui: false,
        reenter_client: Arc::new(Mutex::new(None)),
        reentry_checked: Arc::new(AtomicBool::new(false)),
        source_generation: None,
    }
}

#[tokio::test]
async fn script_changes_from_a_retired_source_cannot_reach_the_replacement()
-> Result<(), Box<dyn Error>> {
    let axis = AxisId::STROKE;
    let (engine, providers) = engine(&[axis])?;
    let mut observer = dispatch();
    observer.source_generation = Some(2);
    let owner = PlaybackOwner::start(engine, providers, observer)?;
    let client = owner.client();
    let script = Arc::new(Resource {
        origin: Origin::new(Some("replacement"), None),
        ..Resource::default()
    });
    client
        .queue_for_source(
            PlaybackAction::ChangeScripts(vec![(axis, Some(script.clone()))]),
            2,
        )?
        .wait()
        .await?;
    client
        .queue_for_source(PlaybackAction::ChangeScripts(vec![(axis, None)]), 1)?
        .wait()
        .await?;
    let snapshot = client.snapshot();
    let retained = snapshot.axis(axis).and_then(|axis| axis.script.as_ref());
    assert!(retained.is_some_and(|resource| Arc::ptr_eq(resource, &script)));
    owner.shutdown()?;
    Ok(())
}

#[tokio::test]
async fn managed_adjustments_apply_only_to_the_current_script_assignment()
-> Result<(), Box<dyn Error>> {
    let id = AxisId::STROKE;
    let (mut engine, providers) = engine(&[id])?;
    let script = |name| {
        Arc::new(Resource {
            origin: Origin::new(Some(name), None),
            ..Resource::default()
        })
    };
    engine.set_script(id, Some(script("old")), &mut |_, _| {
        Ok::<_, ObserverError>(())
    })?;
    let first = engine.axis(id).ok_or("missing axis")?.script_revision();
    let owner = PlaybackOwner::start(engine, providers, dispatch())?;
    let client = owner.client();
    let adjust = |revision, scale| PlaybackAction::PluginScriptParameter {
        axis: id,
        control: AxisControl::ScaleChanged(scale),
        assignment: Some(ScriptAssignmentToken { axis: id, revision }),
    };
    let scale = || {
        client
            .snapshot()
            .axis(id)
            .map(|axis| axis.settings.script_scale)
    };

    client.queue(adjust(first, 0.5))?.wait().await?;
    assert_eq!(scale(), Some(0.5));

    let replacement = client.queue(PlaybackAction::ChangeScripts(vec![(
        id,
        Some(script("new")),
    )]))?;
    let superseded = client.queue(adjust(first, 0.25))?;
    replacement.wait().await?;
    superseded.wait().await?;
    assert_eq!(scale(), Some(0.5));

    client
        .queue(PlaybackAction::ClearScript(id))?
        .wait()
        .await?;
    // Clearing invalidates the previous callback and supplies a revision of
    // its own, which remains current while the next source has no assignment.
    client.queue(adjust(first + 1, 0.75))?.wait().await?;
    assert_eq!(scale(), Some(0.5));
    client
        .queue_for_source(adjust(first + 2, 1.0), 7)?
        .wait()
        .await?;
    assert_eq!(scale(), Some(1.0));

    owner.shutdown()?;
    Ok(())
}

#[tokio::test]
async fn playlist_end_uses_the_current_items_ab_range() -> Result<(), Box<dyn Error>> {
    let (mut engine, providers) = engine(&[AxisId::STROKE])?;
    engine.media_item_revision = Some(3);
    engine.media_duration = 1.25;
    engine.media_loop.set_start(Some(0.25));
    engine.media_loop.set_end(Some(1.25));
    let owner = PlaybackOwner::start(engine, providers, dispatch())?;
    let client = owner.client();
    for (revision, expected) in [(3, Some(TimeSpan::from_seconds(0.25)?)), (2, None)] {
        let (repeat, decision) = tokio::sync::oneshot::channel();
        client
            .queue(PlaybackAction::ResolvePlaylistEnd { revision, repeat })?
            .wait()
            .await?;
        assert_eq!(decision.await?, expected);
    }
    client.queue(PlaybackAction::ClearLoop)?.wait().await?;
    let (repeat, decision) = tokio::sync::oneshot::channel();
    client
        .queue(PlaybackAction::ResolvePlaylistEnd {
            revision: 3,
            repeat,
        })?
        .wait()
        .await?;
    assert_eq!(decision.await?, None);
    owner.shutdown()?;
    Ok(())
}

#[tokio::test]
async fn cycling_uses_the_loop_state_after_each_queued_action() -> Result<(), Box<dyn Error>> {
    let (mut engine, providers) = engine(&[AxisId::STROKE])?;
    engine.media_position = 2.0;
    engine.media_duration = 10.0;
    engine.media_loop.set_start(Some(1.0));
    engine.media_loop.set_end(Some(4.0));
    let owner = PlaybackOwner::start(engine, providers, dispatch())?;
    let client = owner.client();

    let clear = client.queue(PlaybackAction::ClearLoop)?;
    let cycle = client.queue(PlaybackAction::CycleLoopAtCurrentPosition)?;
    clear.wait().await?;
    cycle.wait().await?;
    let segment = client.snapshot().media_loop;
    assert_eq!(segment.start(), Some(2.0));
    assert_eq!(segment.end(), None);

    let position = client.queue(PlaybackAction::Media(MediaUpdate::Position {
        time: TimeSpan::from_seconds(3.0)?,
        force_seek: true,
    }))?;
    let cycle = client.queue(PlaybackAction::CycleLoopAtCurrentPosition)?;
    position.wait().await?;
    cycle.wait().await?;
    assert_eq!(client.snapshot().media_loop.positions(), Some((2.0, 3.0)));

    client
        .queue(PlaybackAction::CycleLoopAtCurrentPosition)?
        .wait()
        .await?;
    assert!(client.snapshot().media_loop.start().is_none());
    assert!(client.snapshot().media_loop.end().is_none());
    owner.shutdown()?;
    Ok(())
}

#[tokio::test]
async fn output_sync_barrier_preserves_scripts_and_media_and_targets_requested_axes()
-> Result<(), Box<dyn Error>> {
    let second = "R0".parse()?;
    let (mut engine, providers) = engine(&[AxisId::STROKE, second])?;
    engine.sync.duration = 3600.0;
    engine.media_duration = 30.0;
    let script = Arc::new(Resource {
        keyframes: Some(Arc::new(Keyframes::from_frames([
            Keyframe::new(0.0, 0.2),
            Keyframe::new(30.0, 0.8),
        ]))),
        ..Resource::default()
    });
    engine.set_script(AxisId::STROKE, Some(script.clone()), &mut |_, _| {
        Ok::<_, ObserverError>(())
    })?;
    engine.reset_sync(false, None)?;
    let owner = PlaybackOwner::start(engine, providers, dispatch())?;
    let client = owner.client();
    client
        .queue(PlaybackAction::Sync {
            axes: Some(Vec::new()),
        })?
        .wait()
        .await?;
    assert_eq!(
        client
            .snapshot()
            .axis(second)
            .ok_or("missing second axis")?
            .state
            .sync_time,
        0.0
    );
    client
        .queue(PlaybackAction::Sync {
            axes: Some(vec![AxisId::STROKE]),
        })?
        .wait()
        .await?;
    let snapshot = client.snapshot();
    let stroke = snapshot.axis(AxisId::STROKE).ok_or("missing stroke")?;
    assert!(stroke.state.sync_time > 3500.0);
    assert!(Arc::ptr_eq(
        stroke.script.as_ref().ok_or("missing script")?,
        &script
    ));
    assert_eq!(
        snapshot
            .axis(second)
            .ok_or("missing second axis")?
            .state
            .sync_time,
        0.0
    );
    assert_eq!(snapshot.duration, 30.0);
    client
        .queue(PlaybackAction::Sync { axes: None })?
        .wait()
        .await?;
    assert!(
        client
            .snapshot()
            .axes
            .iter()
            .all(|axis| axis.state.sync_time > 3500.0)
    );
    owner.shutdown()?;
    Ok(())
}

#[tokio::test]
async fn selecting_repository_groups_respects_locks_and_refreshes_missing_links()
-> Result<(), Box<dyn Error>> {
    let stroke = AxisId::STROKE;
    let surge = "L1".parse()?;
    let sway = "L2".parse()?;
    let (mut engine, providers) = engine(&[stroke, surge, sway])?;
    engine
        .axis_mut(stroke)
        .ok_or("missing stroke")?
        .settings
        .lock_script = true;
    engine
        .axis_mut(sway)
        .ok_or("missing sway")?
        .settings
        .link_axis = Some(surge);
    let original = Arc::new(Resource {
        origin: Origin::new(Some("original"), None),
        ..Resource::default()
    });
    let replacement = Arc::new(Resource {
        origin: Origin::new(Some("replacement"), None),
        ..Resource::default()
    });
    for axis in [stroke, surge, sway] {
        engine.set_script(axis, Some(Arc::clone(&original)), &mut |_, _| {
            Ok::<_, ObserverError>(())
        })?;
    }
    let owner = PlaybackOwner::start(engine, providers, dispatch())?;
    let client = owner.client();

    client
        .queue(PlaybackAction::SelectRepositoryScript {
            id: stroke,
            script: Arc::clone(&replacement),
            defaults: Some(vec![(surge, Some(Arc::clone(&replacement))), (sway, None)]),
        })?
        .wait()
        .await?;
    assert!(client.snapshot().axes.iter().all(|axis| {
        axis.script
            .as_ref()
            .is_some_and(|script| Arc::ptr_eq(script, &original))
    }));

    client
        .queue(PlaybackAction::SelectRepositoryScript {
            id: surge,
            script: Arc::clone(&replacement),
            defaults: Some(vec![(stroke, Some(Arc::clone(&replacement))), (sway, None)]),
        })?
        .wait()
        .await?;
    let snapshot = client.snapshot();
    let script = |id| {
        snapshot
            .axis(id)
            .and_then(|axis| axis.script.as_ref())
            .ok_or("missing script")
    };
    assert!(Arc::ptr_eq(script(stroke)?, &original));
    assert!(Arc::ptr_eq(script(surge)?, &replacement));
    assert!(script(sway)?.is_linked());
    assert_eq!(script(sway)?.origin, replacement.origin);
    owner.shutdown()?;
    Ok(())
}

#[tokio::test]
async fn rapid_invert_clicks_resolve_on_the_owner_and_invalid_axes_do_not_stop_it()
-> Result<(), Box<dyn Error>> {
    let (engine, providers) = engine(&[AxisId::STROKE])?;
    let owner = PlaybackOwner::start(engine, providers, dispatch())?;
    let client = owner.client();
    // Admit a whole batch without waiting for presentation or reading a newer
    // snapshot. Treating every click as InvertChecked(!old_snapshot) loses them.
    let completions = (0..513)
        .map(|_| client.queue(PlaybackAction::ToggleAxisInvert(AxisId::STROKE)))
        .collect::<Result<Vec<_>, _>>()?;
    for completion in completions {
        completion.wait().await?;
    }
    assert!(
        client
            .snapshot()
            .axis(AxisId::STROKE)
            .ok_or("missing axis")?
            .settings
            .invert_script
    );
    let unknown = "Z9".parse()?;
    assert!(matches!(
        client.queue(PlaybackAction::ToggleAxisInvert(unknown))?.wait().await,
        Err(PlaybackError::Engine(EngineError::UnknownAxis(axis))) if axis == unknown
    ));
    client
        .queue(PlaybackAction::ToggleAxisInvert(AxisId::STROKE))?
        .wait()
        .await?;
    assert!(
        !client
            .snapshot()
            .axis(AxisId::STROKE)
            .ok_or("missing axis")?
            .settings
            .invert_script
    );
    owner.shutdown()?;
    Ok(())
}

#[tokio::test]
async fn all_axis_lock_actions_set_and_invert_each_axis_on_the_owner() -> Result<(), Box<dyn Error>>
{
    let stroke = AxisId::STROKE;
    let surge = "L1".parse()?;
    let (engine, providers) = engine(&[stroke, surge])?;
    let owner = PlaybackOwner::start(engine, providers, dispatch())?;
    let client = owner.client();
    let actions = [
        PlaybackAction::SetAllScriptLocks(Some(false)),
        PlaybackAction::SetAxisFlag {
            axis: stroke,
            flag: AxisFlag::LockScript,
            enabled: Some(true),
        },
        PlaybackAction::SetAllScriptLocks(None),
    ];
    let completions = actions
        .into_iter()
        .map(|action| client.queue(action))
        .collect::<Result<Vec<_>, _>>()?;
    for completion in completions {
        completion.wait().await?;
    }
    let states = || {
        let snapshot = client.snapshot();
        Ok::<_, Box<dyn Error>>([
            snapshot
                .axis(stroke)
                .ok_or("missing stroke")?
                .settings
                .lock_script,
            snapshot
                .axis(surge)
                .ok_or("missing surge")?
                .settings
                .lock_script,
        ])
    };
    assert_eq!(states()?, [false, true]);
    for enabled in [true, false] {
        client
            .queue(PlaybackAction::SetAllScriptLocks(Some(enabled)))?
            .wait()
            .await?;
        assert_eq!(states()?, [enabled; 2]);
    }
    owner.shutdown()?;
    Ok(())
}

#[tokio::test]
async fn explicit_input_choices_resynchronize_only_the_requested_axis_on_repeat()
-> Result<(), Box<dyn Error>> {
    let stroke = AxisId::STROKE;
    let surge = "L1".parse()?;
    let (mut engine, providers) = engine(&[stroke, surge])?;
    engine.sync.duration = 1.0;
    let owner = PlaybackOwner::start(engine, providers, dispatch())?;
    let client = owner.client();
    for kind in [AxisInput::SmartLimit, AxisInput::MotionProvider] {
        for input in [surge, surge, stroke] {
            client
                .queue(PlaybackAction::CancelSync { axes: None })?
                .wait()
                .await?;
            client
                .queue(PlaybackAction::SetAxisInput {
                    axis: stroke,
                    input: Some(input),
                    kind,
                })?
                .wait()
                .await?;
            let snapshot = client.snapshot();
            let target = snapshot.axis(stroke).ok_or("missing stroke")?;
            assert_eq!(target.state.sync_time > 0.0, input == surge);
            assert_eq!(
                snapshot.axis(surge).ok_or("missing surge")?.state.sync_time,
                0.0
            );
            assert_eq!(
                match kind {
                    AxisInput::SmartLimit => target.settings.smart_limit_input_axis,
                    AxisInput::MotionProvider => target.settings.update_motion_provider_with_axis,
                },
                Some(surge),
            );
        }
    }
    owner.shutdown()?;
    Ok(())
}

#[tokio::test]
async fn over_budget_callbacks_cannot_starve_an_admitted_correction() -> Result<(), Box<dyn Error>>
{
    let (mut engine, providers) = engine(&[AxisId::STROKE])?;
    engine.reset_media_clock(0.0);
    engine.playing = true;
    let mut dispatch = dispatch();
    dispatch.slow_ui = true;
    let began = dispatch.ui_began.clone();
    let owner = PlaybackOwner::start(engine, providers, dispatch)?;
    let client = owner.client();
    tokio::time::timeout(Duration::from_secs(2), async {
        while !began.load(Ordering::Acquire) {
            tokio::task::yield_now().await;
        }
    })
    .await?;
    tokio::time::timeout(
        Duration::from_secs(2),
        client
            .queue(PlaybackAction::Media(MediaUpdate::Playing(false)))?
            .wait(),
    )
    .await??;
    assert!(!client.snapshot().playing);
    owner.shutdown()?;
    Ok(())
}

#[tokio::test]
async fn retaining_a_delivered_snapshot_does_not_hold_the_worker_publication_lock()
-> Result<(), Box<dyn Error>> {
    let (mut engine, providers) = engine(&[AxisId::STROKE])?;
    engine.reset_media_clock(0.0);
    engine.playing = true;
    let owner = PlaybackOwner::start(engine, providers, dispatch())?;
    let client = owner.client();
    let mut updates = client.subscribe();
    let held = tokio::time::timeout(Duration::from_secs(2), updates.next()).await??;
    let later = tokio::time::timeout(Duration::from_secs(2), updates.next()).await??;
    assert!(later.position > held.position);
    tokio::time::timeout(
        Duration::from_secs(2),
        client
            .queue(PlaybackAction::Media(MediaUpdate::Duration(
                TimeSpan::from_ticks(10_000_000),
            )))?
            .wait(),
    )
    .await??;
    assert!(held.duration.is_nan());
    assert_eq!(client.snapshot().duration.to_bits(), 1.0_f64.to_bits());
    owner.shutdown()?;
    Ok(())
}

#[tokio::test]
async fn callbacks_get_direct_engine_reentry_and_cannot_queue_a_same_owner_deadlock()
-> Result<(), Box<dyn Error>> {
    let (engine, providers) = engine(&[AxisId::STROKE])?;
    let dispatch = dispatch();
    let injected_client = dispatch.reenter_client.clone();
    let checked = dispatch.reentry_checked.clone();
    let owner = PlaybackOwner::start(engine, providers, dispatch)?;
    let client = owner.client();
    *injected_client.lock().map_err(|_| "injection poisoned")? = Some(client.clone());
    tokio::time::timeout(Duration::from_secs(2), async {
        while !checked.load(Ordering::Acquire) {
            tokio::task::yield_now().await;
        }
    })
    .await?;
    owner.shutdown()?;
    Ok(())
}

#[tokio::test]
async fn terminal_failure_reaches_supervision_and_keeps_the_typed_shutdown_cause()
-> Result<(), Box<dyn Error>> {
    let (engine, providers) = engine(&[AxisId::STROKE])?;
    let mut dispatch = dispatch();
    dispatch.fail_ui = true;
    let owner = PlaybackOwner::start(engine, providers, dispatch)?;
    let client = owner.client();
    let mut statuses = client.subscribe_status();
    let status = if client.status() == PlaybackStatus::Running {
        tokio::time::timeout(Duration::from_secs(2), statuses.next()).await??
    } else {
        client.status()
    };
    assert!(
        matches!(status, PlaybackStatus::Failed(message) if message.contains("observer failure"))
    );
    assert!(matches!(owner.shutdown(), Err(PlaybackError::Cadence(_))));
    Ok(())
}

fn engine(axes: &[AxisId]) -> Result<(Engine, ProviderBank), Box<dyn Error>> {
    let mut engine = Engine::new(axes.iter().map(|&axis| (axis, 0.5)))?;
    engine.sync.duration = 0.0;
    for &id in axes {
        let axis = engine.axis_mut(id).ok_or("missing axis")?;
        axis.settings.selected_motion_provider = None;
        axis.settings.auto_home_enabled = false;
    }
    Ok((
        engine,
        ProviderBank::new(axes.iter().map(|&axis| (axis, 193)))?,
    ))
}

fn constant_script() -> Script {
    Script::Single(Resource {
        keyframes: Some(Arc::new(Keyframes::from_frames([
            Keyframe::new(0.0, 0.25),
            Keyframe::new(10.0, 0.25),
        ]))),
        ..Resource::default()
    })
}

#[tokio::test]
async fn admission_order_survives_dropped_completions_and_shutdown_joins_with_live_clients()
-> Result<(), Box<dyn Error>> {
    let dispatch = dispatch();
    let recorded = dispatch.durations.clone();
    let dropped = dispatch.dropped.clone();
    let (engine, providers) = engine(&[AxisId::STROKE])?;
    let owner = PlaybackOwner::start(engine, providers, dispatch)?;
    let client = owner.client();
    let mut last = None;
    for second in 0..512 {
        last = Some(client.queue(PlaybackAction::Media(MediaUpdate::Duration(
            TimeSpan::from_ticks(second * 10_000_000),
        )))?);
    }
    tokio::time::timeout(
        Duration::from_secs(2),
        last.ok_or("missing completion")?.wait(),
    )
    .await??;
    assert_eq!(
        *recorded.lock().map_err(|_| "recording poisoned")?,
        (0..512).map(f64::from).collect::<Vec<_>>()
    );
    assert_eq!(client.snapshot().duration.to_bits(), 511.0_f64.to_bits());
    owner.shutdown()?;
    assert!(dropped.load(Ordering::Acquire));
    assert!(matches!(
        client.queue(PlaybackAction::ClearLoop),
        Err(PlaybackError::Stopped)
    ));
    Ok(())
}

#[tokio::test]
async fn real_thread_advances_media_and_samples_the_assigned_script_without_ui_polling()
-> Result<(), Box<dyn Error>> {
    let (engine, providers) = engine(&[AxisId::STROKE])?;
    let owner = PlaybackOwner::start(engine, providers, dispatch())?;
    let client = owner.client();
    client
        .queue(PlaybackAction::ReadScript {
            axis: AxisId::STROKE,
            script: constant_script(),
        })?
        .wait()
        .await?;
    client
        .queue(PlaybackAction::Media(MediaUpdate::Position {
            time: TimeSpan::from_ticks(0),
            force_seek: false,
        }))?
        .wait()
        .await?;
    client
        .queue(PlaybackAction::Media(MediaUpdate::Playing(true)))?
        .wait()
        .await?;
    let mut updates = client.subscribe();
    tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            if updates.next().await?.position > 0.025 {
                return Ok::<_, tokio::sync::watch::error::RecvError>(());
            }
        }
    })
    .await??;
    let snapshot = client.snapshot();
    assert!(snapshot.playing);
    assert!(snapshot.position > 0.0 && snapshot.position < 10.0);
    assert_eq!(
        client
            .axis_value(AxisId::STROKE)
            .ok_or("missing axis")?
            .to_bits(),
        0.25_f64.to_bits()
    );
    owner.shutdown()?;
    Ok(())
}

#[tokio::test]
async fn observer_failure_retains_assignment_and_stops_dependent_links_before_the_next_command()
-> Result<(), Box<dyn Error>> {
    let rotation: AxisId = "R0".parse()?;
    let (mut engine, providers) = engine(&[AxisId::STROKE, rotation])?;
    engine
        .axis_mut(rotation)
        .ok_or("missing rotation")?
        .settings
        .link_axis = Some(AxisId::STROKE);
    let dispatch = dispatch();
    dispatch.fail_script.store(true, Ordering::Release);
    let dropped = dispatch.dropped.clone();
    let owner = PlaybackOwner::start(engine, providers, dispatch)?;
    let client = owner.client();
    let result = client
        .queue(PlaybackAction::ReadScript {
            axis: AxisId::STROKE,
            script: constant_script(),
        })?
        .wait()
        .await;
    assert!(matches!(
        result,
        Err(PlaybackError::Script(ScriptChangeError::Observer(_)))
    ));
    let snapshot = client.snapshot();
    assert!(
        snapshot
            .axis(AxisId::STROKE)
            .ok_or("missing stroke")?
            .script
            .is_some()
    );
    assert!(
        snapshot
            .axis(rotation)
            .ok_or("missing rotation")?
            .script
            .is_none()
    );
    client
        .queue(PlaybackAction::ReadScript {
            axis: AxisId::STROKE,
            script: constant_script(),
        })?
        .wait()
        .await?;
    assert!(
        client
            .snapshot()
            .axis(rotation)
            .ok_or("missing rotation")?
            .script
            .as_ref()
            .is_some_and(|script| script.is_linked())
    );
    drop(owner);
    assert!(dropped.load(Ordering::Acquire));
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn quiescent_owner_answers_the_first_request_at_once_and_clamps_its_elapsed_time()
-> Result<(), Box<dyn Error>> {
    // The owner's quiescent wakeup bound, from `playback.rs`.
    const QUIESCENT_SLEEP: Duration = Duration::from_millis(250);
    let axis = AxisId::STROKE;
    let (engine, providers) = engine(&[axis])?;
    assert!(engine.is_quiescent());
    let owner = PlaybackOwner::start(engine, providers, dispatch())?;
    let client = owner.client();
    // Let the paused owner enter its long quiescent sleep. A barrier ends a
    // quiescent sleep and its reply precedes the next one, so the timed
    // request below arrives about 20 ms into a fresh 250 ms sleep. Without the
    // early wakeup it would wait about 230 ms; the bound leaves the rest for
    // scheduling delay on a loaded machine.
    tokio::time::sleep(QUIESCENT_SLEEP * 2).await;
    client.queue(PlaybackAction::Barrier)?.wait().await?;
    tokio::time::sleep(Duration::from_millis(20)).await;
    let started = std::time::Instant::now();
    client.queue(PlaybackAction::Barrier)?.wait().await?;
    let latency = started.elapsed();
    assert!(
        latency < QUIESCENT_SLEEP * 4 / 5,
        "first request took {latency:?}"
    );

    // The barrier restarted the quiescent sleep. Request a slow linear
    // transition most of that sleep later: its first tick must receive at
    // most the original 10 ms idle interval, not the whole quiescent gap.
    tokio::time::sleep(QUIESCENT_SLEEP * 4 / 5).await;
    let duration = 1000.0;
    let requested = std::time::Instant::now();
    client
        .queue(PlaybackAction::AxisTransition {
            axis,
            target: 1.0,
            duration,
            relative: false,
        })?
        .wait()
        .await?;
    tokio::time::sleep(Duration::from_millis(50)).await;
    let value = client.axis_value(axis).ok_or("missing axis")?;
    let wall = requested.elapsed().as_secs_f64();
    let advanced = (value - 0.5) / 0.5 * duration;
    assert!(advanced > 0.0, "the transition did not start: {value}");
    // Unclamped, the first tick alone would add the ~200 ms quiescent gap.
    // The engine only accumulates measured time, so load cannot raise the
    // advance above the wall time.
    assert!(
        advanced < wall + 0.1,
        "transition advanced {advanced} s in {wall} s"
    );
    owner.shutdown()?;
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_settled_auto_home_timer_keeps_the_whole_pause_for_later_setting_changes()
-> Result<(), Box<dyn Error>> {
    let axis = AxisId::STROKE;
    let (mut engine, providers) = engine(&[axis])?;
    let settings = &mut engine.axis_mut(axis).ok_or("missing axis")?.settings;
    settings.auto_home_enabled = true;
    settings.auto_home_delay = 0.05;
    settings.auto_home_duration = 0.05;
    settings.auto_home_target = 0.5;
    engine.set_axis_value(axis, 0.25)?;
    let owner = PlaybackOwner::start(engine, providers, dispatch())?;
    let client = owner.client();
    // Homing settles within about 100 ms of accumulated time. The rest of
    // this pause still counts towards the auto-home timer, as it does in the
    // original's uninterrupted 10 ms paused cadence.
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert_eq!(client.axis_value(axis), Some(0.5));
    // Upstream compares the longer duration with the whole pause and keeps
    // the target. A timer that stopped at settlement would home again from
    // 0.25 and move the axis.
    client
        .queue(PlaybackAction::AxisControl {
            axis,
            control: AxisControl::AutoHomeDuration(1.0),
        })?
        .wait()
        .await?;
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(client.axis_value(axis), Some(0.5));
    owner.shutdown()?;
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn inputs_read_and_move_the_owners_axes() -> Result<(), Box<dyn Error>> {
    use rfp_adapters::inputs::MotionSink;

    let twist: AxisId = "R0".parse()?;
    let (mut engine, providers) = engine(&[AxisId::STROKE, twist])?;
    engine.set_axis_value(AxisId::STROKE, 0.25)?;
    engine.set_axis_value(twist, 0.5)?;
    let owner = PlaybackOwner::start(engine, providers, dispatch())?;
    let client = owner.client();
    assert_eq!(MotionSink::axes(&client), [AxisId::STROKE, twist]);
    assert_eq!(MotionSink::value(&client, AxisId::STROKE), Some(0.25));
    assert_eq!(MotionSink::value(&client, "L2".parse()?), None);
    MotionSink::transition(&client, AxisId::STROKE, 0.8, 0.0);
    // Inputs do not await the motion; a later barrier follows it.
    client.queue(PlaybackAction::Barrier)?.wait().await?;
    let deadline = std::time::Instant::now() + Duration::from_secs(2);
    while client.axis_value(AxisId::STROKE) != Some(0.8) && std::time::Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(MotionSink::value(&client, AxisId::STROKE), Some(0.8));
    assert_eq!(MotionSink::value(&client, twist), Some(0.5));
    owner.shutdown()?;
    Ok(())
}

#[tokio::test]
async fn extending_a_live_script_does_not_resynchronize() -> Result<(), Box<dyn Error>> {
    let id = AxisId::STROKE;
    let (mut engine, providers) = engine(&[id])?;
    engine.sync.duration = 1000.0;
    let live = |frames: &[(f64, f64)]| {
        Arc::new(Resource {
            origin: Origin::new(Some("live.funscript"), Some("ws://127.0.0.1:8080/ofs")),
            keyframes: Some(Arc::new(Keyframes::from_frames(
                frames.iter().map(|&(at, value)| Keyframe::new(at, value)),
            ))),
            ..Resource::default()
        })
    };
    engine.set_script(id, Some(live(&[(0.0, 0.0), (1.0, 1.0)])), &mut |_, _| {
        Ok::<_, ObserverError>(())
    })?;
    engine.reset_sync(false, None)?;
    let owner = PlaybackOwner::start(engine, providers, dispatch())?;
    let client = owner.client();
    let sync_time = || client.snapshot().axis(id).map(|axis| axis.state.sync_time);

    let extended = live(&[(0.0, 0.0), (1.0, 1.0), (2.0, 0.0)]);
    client
        .queue(PlaybackAction::ExtendScripts(vec![(id, extended.clone())]))?
        .wait()
        .await?;
    let snapshot = client.snapshot();
    let assigned = snapshot.axis(id).and_then(|axis| axis.script.as_ref());
    assert!(assigned.is_some_and(|script| Arc::ptr_eq(script, &extended)));
    assert_eq!(sync_time(), Some(0.0));

    // Replacing the script still blends in.
    client
        .queue(PlaybackAction::ChangeScripts(vec![(
            id,
            Some(live(&[(0.0, 1.0), (2.0, 0.0)])),
        )]))?
        .wait()
        .await?;
    assert!(sync_time().is_some_and(|time| time > 900.0));
    owner.shutdown()?;
    Ok(())
}
