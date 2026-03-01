//! Owner-side application of admitted playback requests. Each action keeps
//! the original side-effect order; a resulting seek is published last.

use std::{cmp::Reverse, path::PathBuf, sync::Arc};

use rfp_core::{
    axis::AxisId,
    keyframes::Keyframe,
    math::Interpolation,
    playback::{
        AxisControl, AxisSettings, CadenceEvent, Engine, EngineError, LimitPoint, ScriptChange,
        ScriptChangeError, ScriptLinkChange,
        providers::{CustomCurve, ProviderBank, ProviderEdit, ProviderKind},
    },
    script::Resource,
    text::ClrString,
    time::TimeSpan,
};
use tokio::sync::oneshot;

use super::{
    AxisFlag, AxisInput, AxisParameter, EventPublisher, LoopEndpoint, MediaUpdate, PlaybackAction,
    PlaybackDispatch, PlaybackError, ProviderParameter, Request, ScriptAssignmentToken,
    SnapshotPublisher,
};

pub(super) fn service_request<D: PlaybackDispatch>(
    engine: &mut Engine,
    providers: &mut ProviderBank,
    dispatch: &D,
    publisher: &mut SnapshotPublisher,
    events: &mut EventPublisher,
    request: Request<D::Error>,
) {
    if request.item_revision.is_some_and(|revision| {
        engine.media_item_revision != Some(revision)
            || request
                .source_generation
                .is_some_and(|generation| !dispatch.source_is_current(generation))
    }) || matches!(
        request.action,
        PlaybackAction::Media(_)
            | PlaybackAction::ChangeScripts(_)
            | PlaybackAction::ExtendScripts(_)
            | PlaybackAction::RepositoryScripts { .. }
            | PlaybackAction::SelectRepositoryScript { .. }
            | PlaybackAction::ResolvePlaylistEnd { .. }
    ) && request
        .source_generation
        .is_some_and(|generation| generation != 0 && !dispatch.source_is_current(generation))
    {
        let _ = request.reply.send(Ok(()));
        return;
    }
    if let PlaybackAction::AxisControl { axis, control } = &request.action {
        if let Some(affected) = engine.axis(*axis)
            && !matches!(control, AxisControl::MotionProviderInput(Some(input)) | AxisControl::SmartLimitInput(Some(input)) if engine.axis(*input).is_none())
            && !matches!(control, AxisControl::SmartLimitPoints(points) if !LimitPoint::valid_curve(points))
        {
            match control.changes_axis_projection(*axis, &affected.settings) {
                Some(true) => events.clear_axis_projection(engine, *axis),
                Some(false) => {}
                None => events.clear(),
            }
        }
    } else if matches!(
        request.action,
        PlaybackAction::Media(
            MediaUpdate::Resource { .. }
                | MediaUpdate::Reset
                | MediaUpdate::Position {
                    force_seek: true,
                    ..
                }
                | MediaUpdate::Speed(_)
                | MediaUpdate::DurationCleared
        ) | PlaybackAction::GlobalOffset(_)
            | PlaybackAction::ToggleAxisInvert(_)
            | PlaybackAction::ToggleAxisSpeedLimit(_)
            | PlaybackAction::ToggleAxisAutoHome(_)
            | PlaybackAction::ToggleAxisHomeInsideScript(_)
            | PlaybackAction::ReadScript { .. }
            | PlaybackAction::ChangeScripts(_)
            | PlaybackAction::RepositoryScripts { .. }
            | PlaybackAction::SelectRepositoryScript { .. }
            | PlaybackAction::ClearScript(_)
    ) {
        events.clear();
    } else if let PlaybackAction::Media(MediaUpdate::Playing(playing)) = request.action {
        if playing && !engine.playing {
            // Resuming projects the current segment again: a device that
            // `DSTOP` froze mid-move would otherwise wait for the next point.
            events.reproject();
        } else {
            events.clear_pending();
        }
    }
    let result = apply(
        engine,
        providers,
        dispatch,
        events,
        request.action,
        request.source_generation,
    );
    publisher.modify(engine, providers);
    let _ = request.reply.send(result);
}

fn selected_provider(engine: &Engine, axis: AxisId) -> Result<Option<ProviderKind>, EngineError> {
    let axis = engine.axis(axis).ok_or(EngineError::UnknownAxis(axis))?;
    if axis.settings.bypass_motion_provider {
        return Ok(None);
    }
    Ok(axis
        .settings
        .selected_motion_provider
        .as_deref()
        .and_then(ProviderKind::from_name))
}

/// A media seek requested by an action, published after the action applied.
type Seek = Option<TimeSpan>;

/// Every action is destructured here, so the compiler proves that each
/// handler receives exactly the fields of its own variant.
fn apply<D: PlaybackDispatch>(
    engine: &mut Engine,
    providers: &mut ProviderBank,
    dispatch: &D,
    events: &mut EventPublisher,
    action: PlaybackAction,
    source_generation: Option<u64>,
) -> Result<(), PlaybackError<D::Error>> {
    let mut observer = |engine: &mut Engine, change| {
        dispatch.script_changed_for_source(engine, change, source_generation)
    };
    let seek = match action {
        // Source transport.
        PlaybackAction::ConfigureAxes(axes) => {
            events.clear();
            engine.configure_axes(axes)?;
            providers.configure_axes(engine.axes().iter().map(|axis| axis.id()));
            None
        }
        PlaybackAction::Barrier => None,
        PlaybackAction::SetPlaying(playing) if engine.playing == playing => None,
        PlaybackAction::PlayPause(should_be_playing)
        | PlaybackAction::SetPlaying(should_be_playing) => {
            play_pause(engine, dispatch, should_be_playing, source_generation)?
        }
        PlaybackAction::MediaPath(path) => change_path(dispatch, path, source_generation)?,
        PlaybackAction::MediaSpeed { value, relative } => {
            change_speed(engine, dispatch, value, relative, source_generation)?
        }
        PlaybackAction::Media(update) => {
            media_update(engine, dispatch, events, update, source_generation)?
        }
        // Synchronization.
        PlaybackAction::Sync { axes } => no_seek(engine.reset_sync(true, axes.as_deref()))?,
        PlaybackAction::CancelSync { axes } => no_seek(engine.reset_sync(false, axes.as_deref()))?,
        PlaybackAction::SyncFor { reason, axes } => {
            no_seek(engine.reset_sync_for(reason, axes.as_deref()))?
        }
        PlaybackAction::ConfigureSync { duration, filter } => {
            no_seek(engine.configure_sync(duration, filter))?
        }
        PlaybackAction::SceneJoins(enabled) => {
            engine.set_scene_joins(enabled);
            None
        }
        PlaybackAction::GlobalOffset(offset) => no_seek(engine.set_global_offset(offset))?,
        // Axis controls.
        PlaybackAction::AxisTransition {
            axis,
            target,
            duration,
            relative,
        } => transition_axis(
            engine,
            dispatch,
            axis,
            target,
            duration,
            relative,
            source_generation,
        )?,
        PlaybackAction::ExternalMotion {
            axis,
            target,
            duration,
        } => no_seek(engine.set_axis_external_motion(axis, target, duration))?,
        PlaybackAction::AxisControl { axis, control } => {
            no_seek(engine.control_axis(axis, control))?
        }
        PlaybackAction::SetAxisFlag {
            axis,
            flag,
            enabled,
        } => set_axis_flag(engine, events, axis, flag, enabled)?,
        PlaybackAction::SetAllScriptLocks(enabled) => {
            engine.set_all_script_locks(enabled);
            None
        }
        PlaybackAction::SetAxisParameter {
            axis,
            parameter,
            value,
            relative,
        } => set_axis_parameter(engine, events, axis, parameter, value, relative)?,
        PlaybackAction::SetAxisInput { axis, input, kind } => {
            set_axis_input(engine, events, axis, input, kind)?
        }
        PlaybackAction::PluginScriptParameter {
            axis,
            control,
            assignment,
        } => plugin_script_parameter(
            engine,
            dispatch,
            events,
            axis,
            control,
            assignment,
            source_generation,
        )?,
        PlaybackAction::ToggleAxisInvert(axis) => toggle_axis(
            engine,
            axis,
            |settings| settings.invert_script,
            AxisControl::InvertChecked,
        )?,
        PlaybackAction::ToggleAxisScriptLock(axis) => toggle_axis_script_lock(engine, axis)?,
        PlaybackAction::ToggleAxisSpeedLimit(axis) => toggle_axis(
            engine,
            axis,
            |settings| settings.speed_limit_enabled,
            AxisControl::SpeedLimitEnabled,
        )?,
        PlaybackAction::ToggleAxisAutoHome(axis) => toggle_axis(
            engine,
            axis,
            |settings| settings.auto_home_enabled,
            AxisControl::AutoHomeEnabled,
        )?,
        PlaybackAction::ToggleAxisHomeInsideScript(axis) => toggle_axis(
            engine,
            axis,
            |settings| settings.auto_home_inside_script,
            AxisControl::AutoHomeInsideScript,
        )?,
        // Motion providers.
        PlaybackAction::ConfigureMotionProvider { axis, edit } => {
            configure_motion_provider(engine, providers, events, axis, edit)?
        }
        PlaybackAction::SetProviderParameter {
            axis,
            provider,
            parameter,
            value,
            relative,
        } => set_provider_parameter(
            engine, providers, axis, provider, parameter, value, relative,
        )?,
        PlaybackAction::LoadLoopingMotionScript { axis, path, script } => {
            load_looping_motion_script(engine, providers, events, axis, path, script)?
        }
        PlaybackAction::SetMotionCurvePoints {
            axis,
            points,
            shape,
        } => set_motion_curve_points(engine, providers, events, axis, points, shape)?,
        PlaybackAction::ResetMotionCurve { axis, sync } => {
            reset_motion_curve(engine, providers, events, axis, sync)?
        }
        // Scripts.
        PlaybackAction::ReadScript { axis, script } => {
            no_seek(engine.apply_reader(script, axis, &mut observer))?
        }
        PlaybackAction::ChangeScripts(scripts) => change_scripts(engine, scripts, &mut observer)?,
        PlaybackAction::ExtendScripts(scripts) => {
            extend_scripts(engine, events, scripts, &mut observer)?
        }
        PlaybackAction::LoadShortcutScripts(scripts) => load_shortcut_scripts(
            engine,
            dispatch,
            events,
            scripts,
            source_generation,
            &mut observer,
        )?,
        PlaybackAction::ConfigureScriptLink {
            axis,
            change,
            preferred,
        } => configure_script_link(
            engine,
            dispatch,
            events,
            axis,
            change,
            preferred,
            source_generation,
        )?,
        PlaybackAction::RepositoryScripts { axes, scripts } => {
            repository_scripts(engine, axes, scripts, &mut observer)?
        }
        PlaybackAction::SelectRepositoryScript {
            id,
            script,
            defaults,
        } => select_repository_script(engine, id, script, defaults, &mut observer)?,
        PlaybackAction::ClearScript(axis) => no_seek(engine.set_script(axis, None, &mut observer))?,
        // Seeks and loops.
        PlaybackAction::ResolvePlaylistEnd { revision, repeat } => {
            resolve_playlist_end(engine, revision, repeat)?
        }
        PlaybackAction::SeekTime(time) => engine.seek_media_to_time(time)?,
        PlaybackAction::SeekPercent(percent) => engine.seek_media_to_percent(percent)?,
        PlaybackAction::SeekMarker(kind, selection) => engine.seek_media_marker(kind, selection)?,
        PlaybackAction::SeekScriptStart {
            offset,
            only_before,
        } => engine.seek_media_to_script_start(offset, only_before)?,
        PlaybackAction::SkipGap { axes, minimum } => engine.skip_gap(axes.as_deref(), minimum)?,
        PlaybackAction::LoopStart(start) => engine.set_media_loop_start(start)?,
        PlaybackAction::LoopEnd(end) => engine.set_media_loop_end(end)?,
        PlaybackAction::LoopAtCurrentPosition(endpoint) => {
            loop_at_current_position(engine, dispatch, Some(endpoint), source_generation)?
        }
        PlaybackAction::CycleLoopAtCurrentPosition => {
            loop_at_current_position(engine, dispatch, None, source_generation)?
        }
        PlaybackAction::Loop {
            start,
            end,
            relative,
        } => set_loop(engine, start, end, relative)?,
        PlaybackAction::LoopChapter => engine.set_media_loop_from_current_chapter()?,
        PlaybackAction::ClearLoop => {
            engine.media_loop.clear();
            None
        }
    };
    if let Some(time) = seek {
        dispatch
            .effect(engine, CadenceEvent::Seek(time), source_generation)
            .map_err(PlaybackError::Observer)?;
    }
    Ok(())
}

/// Completes an engine call that requests no seek.
fn no_seek<T, X, E>(result: Result<T, X>) -> Result<Seek, PlaybackError<E>>
where
    PlaybackError<E>: From<X>,
{
    result?;
    Ok(None)
}

fn play_pause<D: PlaybackDispatch>(
    engine: &mut Engine,
    dispatch: &D,
    should_be_playing: bool,
    source_generation: Option<u64>,
) -> Result<Seek, PlaybackError<D::Error>> {
    dispatch
        .play_pause(engine, should_be_playing, source_generation)
        .map_err(PlaybackError::Observer)?;
    Ok(None)
}

fn change_path<D: PlaybackDispatch>(
    dispatch: &D,
    path: ClrString,
    source_generation: Option<u64>,
) -> Result<Seek, PlaybackError<D::Error>> {
    dispatch
        .change_path(path, source_generation)
        .map_err(PlaybackError::Observer)?;
    Ok(None)
}

fn change_speed<D: PlaybackDispatch>(
    engine: &mut Engine,
    dispatch: &D,
    value: f64,
    relative: bool,
    source_generation: Option<u64>,
) -> Result<Seek, PlaybackError<D::Error>> {
    let speed = if relative {
        engine.playback_speed + value
    } else {
        value
    };
    if speed.is_finite() {
        let speed = if (1.0 - speed).abs() < 0.01 {
            1.0
        } else {
            speed.max(0.01)
        };
        dispatch
            .change_speed(engine, speed, source_generation)
            .map_err(PlaybackError::Observer)?;
    }
    Ok(None)
}

fn media_update<D: PlaybackDispatch>(
    engine: &mut Engine,
    dispatch: &D,
    events: &mut EventPublisher,
    update: MediaUpdate,
    source_generation: Option<u64>,
) -> Result<Seek, PlaybackError<D::Error>> {
    let mut observer = |engine: &mut Engine, change| {
        dispatch.script_changed_for_source(engine, change, source_generation)
    };
    match update {
        MediaUpdate::Resource {
            resource,
            reload_scripts,
            item_revision,
        } => {
            engine.media_item_revision = item_revision;
            let previous_path = engine
                .media_resource
                .as_ref()
                .and_then(|resource| resource.original_path.as_ref());
            let next_path = resource
                .as_ref()
                .and_then(|resource| resource.original_path.as_ref());
            // mpv reports its first paused position before its path.
            // A later path replacement must wait for a new position.
            let replaces_clock = engine.media_resource.is_some()
                && (previous_path.is_none() || previous_path != next_path);
            if engine.media_resource_changed(
                resource,
                reload_scripts,
                &mut observer,
                &mut |engine, _| {
                    dispatch
                        .reload_scripts(engine)
                        .map_err(ScriptChangeError::Observer)
                },
            )? && replaces_clock
            {
                events.reset_position();
            }
        }
        MediaUpdate::Reset => {
            engine.media_item_revision = None;
            engine.media_reset(&mut observer)?;
            events.reset_position();
        }
        MediaUpdate::Playing(playing) => engine.media_playing_changed(playing)?,
        MediaUpdate::Duration(duration) => {
            let duration = duration.seconds();
            if engine.media_duration != duration {
                engine.media_duration = duration;
            }
            dispatch
                .duration_changed(engine)
                .map_err(PlaybackError::Observer)?;
        }
        MediaUpdate::DurationCleared => {
            engine.clear_media_duration();
            dispatch
                .duration_changed(engine)
                .map_err(PlaybackError::Observer)?;
        }
        MediaUpdate::Position { time, force_seek } => {
            let position = time.seconds();
            let update = engine.media_position_changed(position, force_seek)?;
            events.observe_position(engine, position, update, force_seek);
        }
        MediaUpdate::Speed(speed) => {
            if engine.playback_speed != speed {
                engine.playback_speed = speed;
            }
        }
    }
    Ok(None)
}

fn set_axis_flag<E>(
    engine: &mut Engine,
    events: &mut EventPublisher,
    axis: AxisId,
    flag: AxisFlag,
    enabled: Option<bool>,
) -> Result<Seek, PlaybackError<E>> {
    let settings = &engine
        .axis(axis)
        .ok_or(EngineError::UnknownAxis(axis))?
        .settings;
    if let Some(control) = flag.change(settings, enabled) {
        if !matches!(flag, AxisFlag::LockScript) {
            events.clear_axis_projection(engine, axis);
        }
        engine.control_axis(axis, control)?;
    }
    Ok(None)
}

fn set_axis_parameter<E>(
    engine: &mut Engine,
    events: &mut EventPublisher,
    axis: AxisId,
    parameter: AxisParameter,
    value: f64,
    relative: bool,
) -> Result<Seek, PlaybackError<E>> {
    let settings = &engine
        .axis(axis)
        .ok_or(EngineError::UnknownAxis(axis))?
        .settings;
    if let Some(control) = parameter.change(settings, value, relative) {
        events.clear_axis_projection(engine, axis);
        engine.control_axis(axis, control)?;
    }
    Ok(None)
}

fn set_axis_input<E>(
    engine: &mut Engine,
    events: &mut EventPublisher,
    axis: AxisId,
    input: Option<AxisId>,
    kind: AxisInput,
) -> Result<Seek, PlaybackError<E>> {
    if input != Some(axis) {
        let settings = &engine
            .axis(axis)
            .ok_or(EngineError::UnknownAxis(axis))?
            .settings;
        if let Some(input) = input
            && engine.axis(input).is_none()
        {
            return Err(EngineError::UnknownAxis(input).into());
        }
        let control = match kind {
            AxisInput::SmartLimit => AxisControl::SmartLimitInput(input),
            AxisInput::MotionProvider => AxisControl::MotionProviderInput(input),
        };
        if control.changes_axis_projection(axis, settings) == Some(true) {
            events.clear_axis_projection(engine, axis);
            engine.control_axis(axis, control)?;
        }
        // The original shortcut explicitly re-synchronizes even when
        // it reassigns the already-selected input.
        engine.reset_sync(true, Some(&[axis]))?;
    }
    Ok(None)
}

/// Resolves a checkbox toggle against the owner's current setting and applies
/// it through the matching axis control.
fn toggle_axis<E>(
    engine: &mut Engine,
    axis: AxisId,
    checked: impl FnOnce(&AxisSettings) -> bool,
    control: impl FnOnce(bool) -> AxisControl,
) -> Result<Seek, PlaybackError<E>> {
    let enabled = !checked(
        &engine
            .axis(axis)
            .ok_or(EngineError::UnknownAxis(axis))?
            .settings,
    );
    engine.control_axis(axis, control(enabled))?;
    Ok(None)
}

fn configure_motion_provider<E>(
    engine: &mut Engine,
    providers: &mut ProviderBank,
    events: &mut EventPublisher,
    axis: AxisId,
    edit: ProviderEdit,
) -> Result<Seek, PlaybackError<E>> {
    let selected = selected_provider(engine, axis)?;
    let provider = providers
        .axis_mut(axis)
        .ok_or(EngineError::UnknownAxis(axis))?;
    let before = provider.configuration();
    let mut after = before;
    after.apply(edit);
    if !after.valid() {
        return Err(PlaybackError::InvalidMotionProvider(axis));
    }
    if before != after {
        provider.configure(after);
        if selected == Some(edit.kind()) {
            events.clear_axis_projection(engine, axis);
        }
        engine.reset_sync(true, Some(&[axis]))?;
    }
    Ok(None)
}

fn set_provider_parameter<E>(
    engine: &mut Engine,
    providers: &mut ProviderBank,
    axis: AxisId,
    provider: ProviderKind,
    parameter: ProviderParameter,
    value: f64,
    relative: bool,
) -> Result<Seek, PlaybackError<E>> {
    if engine.axis(axis).is_none() {
        return Err(EngineError::UnknownAxis(axis).into());
    }
    let generators = providers
        .axis_mut(axis)
        .ok_or(EngineError::UnknownAxis(axis))?;
    let mut configuration = generators.configuration();
    if let Some(edit) = parameter.edit(provider, configuration.settings(provider), value, relative)
    {
        configuration.apply(edit);
        if !configuration.valid() {
            return Err(PlaybackError::InvalidMotionProvider(axis));
        }
        // Provider property changes request sync for their own axis.
        // Applying the configuration leaves the generator's phase intact.
        generators.configure(configuration);
        engine.reset_sync(true, Some(&[axis]))?;
    }
    Ok(None)
}

fn load_looping_motion_script<E>(
    engine: &mut Engine,
    providers: &mut ProviderBank,
    events: &mut EventPublisher,
    axis: AxisId,
    path: Arc<PathBuf>,
    script: Option<Resource>,
) -> Result<Seek, PlaybackError<E>> {
    let selected = selected_provider(engine, axis)?;
    let looping = &mut providers
        .axis_mut(axis)
        .ok_or(EngineError::UnknownAxis(axis))?
        .script;
    let loaded = if let Some(script) = script {
        looping.replace_file(path, script)
    } else {
        looping.remember_source_file(path);
        looping.load(None)
    };
    loaded.map_err(|source| PlaybackError::LoopingMotionScript { axis, source })?;
    if selected == Some(ProviderKind::LoopingScript) {
        events.clear_axis_projection(engine, axis);
    }
    engine.reset_sync(true, Some(&[axis]))?;
    Ok(None)
}

fn set_motion_curve_points<E>(
    engine: &mut Engine,
    providers: &mut ProviderBank,
    events: &mut EventPublisher,
    axis: AxisId,
    points: Arc<[Keyframe]>,
    shape: Option<(f64, Interpolation)>,
) -> Result<Seek, PlaybackError<E>> {
    let curve = &mut providers
        .axis_mut(axis)
        .ok_or(EngineError::UnknownAxis(axis))?
        .curve;
    let (duration, interpolation) = shape.unwrap_or((curve.duration(), curve.interpolation));
    if !(1.0..=60.0).contains(&duration) || !CustomCurve::valid_points(&points, duration) {
        return Err(PlaybackError::InvalidMotionProvider(axis));
    }
    if curve.duration() != duration || curve.interpolation != interpolation {
        curve.set_duration(duration);
        curve.interpolation = interpolation;
        engine.reset_sync(true, Some(&[axis]))?;
    }
    // The shortcut replaces the original observable collection even
    // when its values match. It leaves outstanding script ramps intact.
    let changed = curve.points() != Some(points.as_ref());
    if changed || shape.is_some() {
        curve.set_shared_points(Some(points));
    }
    if changed && shape.is_none() {
        events.clear_axis_projection(engine, axis);
    }
    Ok(None)
}

fn load_shortcut_scripts<D: PlaybackDispatch>(
    engine: &mut Engine,
    dispatch: &D,
    events: &mut EventPublisher,
    mut scripts: Vec<(AxisId, Arc<Resource>)>,
    source_generation: Option<u64>,
    mut observer: &mut impl FnMut(&mut Engine, ScriptChange) -> Result<(), D::Error>,
) -> Result<Seek, PlaybackError<D::Error>> {
    if source_generation.is_some_and(|source| source != 0 && !dispatch.source_is_current(source)) {
        return Err(PlaybackError::StaleShortcutSource);
    }
    for (id, _) in &scripts {
        let axis = engine.axis(*id).ok_or(EngineError::UnknownAxis(*id))?;
        if axis.settings.lock_script && axis.script.is_some() {
            return Err(PlaybackError::LockedShortcutAxis(*id));
        }
    }
    // Install initially empty locked targets before a linked source
    // can fill them. A locked dependent must precede its ancestors.
    scripts.sort_by_cached_key(|(id, _)| {
        let depth = engine
            .axis(*id)
            .filter(|axis| axis.settings.lock_script)
            .map_or(0, |axis| {
                std::iter::successors(Some(axis), |axis| engine.axis(axis.settings.link_axis?))
                    .take(engine.axes().len())
                    .count()
            });
        Reverse(depth)
    });
    events.clear();
    for (axis, script) in scripts {
        engine.set_script(axis, Some(script), &mut observer)?;
    }
    Ok(None)
}

fn repository_scripts<E>(
    engine: &mut Engine,
    axes: Vec<AxisId>,
    scripts: crate::script_directory::RepositoryScripts,
    mut observer: &mut impl FnMut(&mut Engine, ScriptChange) -> Result<(), E>,
) -> Result<Seek, PlaybackError<E>> {
    // Missing or priority-linked axes fall back to their link. Apply
    // local matches in discovery order, then refresh priority links.
    for &id in &axes {
        let axis = engine.axis(id).ok_or(EngineError::UnknownAxis(id))?;
        if !axis.settings.has_script_link_priority()
            && !scripts.iter().any(|(matched, _)| *matched == id)
        {
            engine.refresh_link(id, &mut observer)?;
        }
    }
    for (id, script) in scripts {
        let axis = engine.axis(id).ok_or(EngineError::UnknownAxis(id))?;
        if !axis.settings.has_script_link_priority() {
            engine.set_script(id, script, &mut observer)?;
        }
    }
    for id in axes {
        let axis = engine.axis(id).ok_or(EngineError::UnknownAxis(id))?;
        if axis.settings.has_script_link_priority() {
            engine.refresh_link(id, &mut observer)?;
        }
    }
    Ok(None)
}

fn select_repository_script<E>(
    engine: &mut Engine,
    id: AxisId,
    script: Arc<Resource>,
    defaults: Option<crate::script_directory::RepositoryScripts>,
    mut observer: &mut impl FnMut(&mut Engine, ScriptChange) -> Result<(), E>,
) -> Result<Seek, PlaybackError<E>> {
    let axis = engine.axis(id).ok_or(EngineError::UnknownAxis(id))?;
    if !axis.settings.has_script_link_priority()
        && (!axis.settings.lock_script || axis.script.is_none())
    {
        engine.set_script(id, Some(script), &mut observer)?;
        if let Some(defaults) = defaults {
            let mut linked = Vec::new();
            for (id, script) in defaults {
                let axis = engine.axis(id).ok_or(EngineError::UnknownAxis(id))?;
                if axis.settings.has_script_link_priority() {
                    linked.push(id);
                } else {
                    if script.is_none() {
                        linked.push(id);
                    }
                    engine.set_script(id, script, &mut observer)?;
                }
            }
            for id in linked {
                engine.refresh_link(id, &mut observer)?;
            }
        }
    }
    Ok(None)
}

/// Sets the given loop endpoint at the current media position, or cycles
/// through the endpoints without one. A stale source or a cleared loop ends
/// the action without a seek.
fn loop_at_current_position<D: PlaybackDispatch>(
    engine: &mut Engine,
    dispatch: &D,
    endpoint: Option<LoopEndpoint>,
    source_generation: Option<u64>,
) -> Result<Seek, PlaybackError<D::Error>> {
    let position = engine.media_position;
    if source_generation.is_some_and(|generation| !dispatch.source_is_current(generation)) {
        return Ok(None);
    }
    let endpoint = match endpoint {
        Some(endpoint) => endpoint,
        None if engine.media_loop.positions().is_some() => {
            engine.media_loop.clear();
            return Ok(None);
        }
        None if engine.media_loop.start().is_none() => LoopEndpoint::Start,
        None => LoopEndpoint::End,
    };
    Ok(if position.is_finite() {
        match endpoint {
            LoopEndpoint::Start => engine.set_media_loop_start(position)?,
            LoopEndpoint::End => engine.set_media_loop_end(position)?,
        }
    } else {
        None
    })
}

fn transition_axis<D: PlaybackDispatch>(
    engine: &mut Engine,
    dispatch: &D,
    axis: AxisId,
    target: f64,
    duration: f64,
    relative: bool,
    source_generation: Option<u64>,
) -> Result<Seek, PlaybackError<D::Error>> {
    if source_generation.is_none_or(|generation| dispatch.source_is_current(generation)) {
        if relative {
            engine.offset_axis_transition(axis, target, duration)?;
        } else {
            engine.set_axis_transition(axis, target, duration)?;
        }
    }
    Ok(None)
}

fn plugin_script_parameter<D: PlaybackDispatch>(
    engine: &mut Engine,
    dispatch: &D,
    events: &mut EventPublisher,
    axis: AxisId,
    control: AxisControl,
    assignment: Option<ScriptAssignmentToken>,
    source_generation: Option<u64>,
) -> Result<Seek, PlaybackError<D::Error>> {
    let current = match assignment {
        Some(token) => engine
            .axis(token.axis)
            .is_some_and(|axis| axis.script_revision() == token.revision),
        None => source_generation.is_none_or(|generation| dispatch.source_is_current(generation)),
    };
    if current {
        engine.control_axis(axis, control)?;
        events.clear();
    }
    Ok(None)
}

fn toggle_axis_script_lock<E>(engine: &mut Engine, axis: AxisId) -> Result<Seek, PlaybackError<E>> {
    let axis = engine
        .axis_mut(axis)
        .ok_or(EngineError::UnknownAxis(axis))?;
    axis.settings.lock_script = !axis.settings.lock_script;
    Ok(None)
}

fn reset_motion_curve<E>(
    engine: &mut Engine,
    providers: &mut ProviderBank,
    events: &mut EventPublisher,
    axis: AxisId,
    sync: bool,
) -> Result<Seek, PlaybackError<E>> {
    let selected = selected_provider(engine, axis)?;
    let provider = providers
        .axis_mut(axis)
        .ok_or(EngineError::UnknownAxis(axis))?;
    if sync {
        engine.reset_sync(true, Some(&[axis]))?;
    }
    provider.curve.reset();
    if selected == Some(ProviderKind::CustomCurve) {
        events.clear_axis_projection(engine, axis);
    }
    Ok(None)
}

fn change_scripts<E>(
    engine: &mut Engine,
    scripts: Vec<(AxisId, Option<Arc<Resource>>)>,
    mut observer: &mut impl FnMut(&mut Engine, ScriptChange) -> Result<(), E>,
) -> Result<Seek, PlaybackError<E>> {
    for (axis, script) in scripts {
        engine.set_script(axis, script, &mut observer)?;
    }
    Ok(None)
}

/// Live scripts keep the projected segments: an appended frame changes a
/// segment only once the axis reaches it. A script that replaces another one
/// clears them as [`change_scripts`] does.
fn extend_scripts<E>(
    engine: &mut Engine,
    events: &mut EventPublisher,
    scripts: Vec<(AxisId, Arc<Resource>)>,
    mut observer: &mut impl FnMut(&mut Engine, ScriptChange) -> Result<(), E>,
) -> Result<Seek, PlaybackError<E>> {
    for (axis, script) in scripts {
        let replaces = !engine
            .axis(axis)
            .and_then(|axis| axis.script.as_ref())
            .is_some_and(|current| current.origin == script.origin && !current.is_linked());
        if replaces {
            events.clear();
        }
        engine.extend_script(axis, script, &mut observer)?;
    }
    Ok(None)
}

fn configure_script_link<D: PlaybackDispatch>(
    engine: &mut Engine,
    dispatch: &D,
    events: &mut EventPublisher,
    axis: AxisId,
    change: ScriptLinkChange,
    preferred: Option<Arc<Resource>>,
    source_generation: Option<u64>,
) -> Result<Seek, PlaybackError<D::Error>> {
    let mut observer = |engine: &mut Engine, change| {
        dispatch.script_changed_for_source(engine, change, source_generation)
    };
    let preferred = preferred.filter(|_| {
        source_generation.is_none_or(|source| source == 0 || dispatch.source_is_current(source))
    });
    let revision = engine
        .axis(axis)
        .map(rfp_core::playback::Axis::script_revision);
    let result = engine.configure_script_link(axis, change, preferred, &mut observer);
    if engine
        .axis(axis)
        .map(rfp_core::playback::Axis::script_revision)
        != revision
    {
        events.clear();
    }
    result?;
    Ok(None)
}

fn resolve_playlist_end<E>(
    engine: &mut Engine,
    revision: u64,
    repeat: oneshot::Sender<Option<TimeSpan>>,
) -> Result<Seek, PlaybackError<E>> {
    let target = match engine.media_loop.positions() {
        Some((start, end))
            if engine.media_item_revision == Some(revision) && end <= engine.media_duration =>
        {
            engine.seek_media_to_time(start)?
        }
        _ => None,
    };
    let _ = repeat.send(target);
    Ok(None)
}

fn set_loop<E>(
    engine: &mut Engine,
    start: f64,
    end: f64,
    relative: bool,
) -> Result<Seek, PlaybackError<E>> {
    let position = engine.media_position;
    Ok(if relative {
        engine.set_media_loop(position - start, position + end)?
    } else {
        engine.set_media_loop(start, end)?
    })
}
