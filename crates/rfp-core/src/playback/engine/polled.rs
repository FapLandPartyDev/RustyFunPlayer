//! Resolve a keyframe or home event against the current motion settings.

use super::{Axis, AxisEvent, Engine, EventKind, LimitPoint, SmartLimitMode, script_target};
use crate::{keyframes::Keyframe, math};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PolledMove {
    /// Normalized target before the connection's output range is applied.
    pub target: f64,
    pub duration: f64,
    pub source_position: f64,
    pub speed_limit: Option<f64>,
    pub speed_scale: f64,
    pub arrival_velocity: Option<f64>,
    /// Whether a cubic or homing move starts and ends at rest. Only TCode
    /// v0.4 ease modifiers use it; other encodings keep their own shape.
    pub rest: [bool; 2],
    /// An automatic homing move rather than a script segment.
    pub homing: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PolledSegment {
    index: usize,
    start: Keyframe,
    end: Keyframe,
}

impl Engine {
    pub fn polled_segment(&self, axis: &Axis, source_position: f64) -> Option<PolledSegment> {
        let position = self.polled_script_position(axis, source_position);
        if !position.is_finite() || axis.settings.bypass_script {
            return None;
        }
        let frames = axis.keyframes()?;
        let index =
            usize::try_from(frames.advance_index(frames.index_before(position), position)).ok()?;
        Some(PolledSegment {
            index,
            start: *frames.get(index)?,
            end: *frames.get(index + 1)?,
        })
    }

    pub fn polled_segment_contains(
        &self,
        axis: &Axis,
        segment: PolledSegment,
        position: f64,
    ) -> bool {
        (segment.start.position..segment.end.position)
            .contains(&self.polled_script_position(axis, position))
    }

    fn polled_script_position(&self, axis: &Axis, position: f64) -> f64 {
        position - self.global_offset - axis.settings.offset
    }

    pub fn polled_segment_move(
        &self,
        axis: &Axis,
        segment: PolledSegment,
        observed_position: f64,
    ) -> Option<PolledMove> {
        // A segment joined part way, as after a seek or a resume, has only
        // its remaining time to reach the point.
        let full = segment.end.position - segment.start.position;
        let remaining = segment.end.position - self.polled_script_position(axis, observed_position);
        self.project_polled_move(
            axis,
            AxisEvent {
                kind: EventKind::Script,
                target: segment.end.value,
                duration: remaining.clamp(0.0, full),
                speed_limit: None,
                from: Some(segment.start),
                to: Some(segment.end),
            },
            Some(segment.index),
            Some(observed_position),
        )
    }

    pub fn polled_move(&self, axis: &Axis, event: AxisEvent) -> Option<PolledMove> {
        self.project_polled_move(axis, event, usize::try_from(axis.state.index).ok(), None)
    }

    fn project_polled_move(
        &self,
        axis: &Axis,
        event: AxisEvent,
        index: Option<usize>,
        observed_position: Option<f64>,
    ) -> Option<PolledMove> {
        let settings = &axis.settings;
        let (target, duration) = match event.kind {
            EventKind::AutoHome => (event.target, event.duration),
            EventKind::Script | EventKind::SpeedLimitedScript => {
                if settings.bypass_script
                    || !self.playback_speed.is_finite()
                    || self.playback_speed <= 0.0
                {
                    return None;
                }
                (
                    script_target(axis.default, settings, event.to?.value),
                    event.duration / self.playback_speed,
                )
            }
        };
        if !target.is_finite()
            || !duration.is_finite()
            || duration < 0.0
            || (duration == 0.0 && event.kind != EventKind::AutoHome)
        {
            return None;
        }
        let duration = duration.max(0.001);

        let source_position = if axis.state.value.is_finite() {
            axis.state.value.clamp(0.0, 1.0)
        } else {
            axis.default
        };
        let mut target = target.clamp(0.0, 1.0);
        let mut speed_scale = 1.0;
        let mut arrival_velocity = None;
        let mut rest = [event.kind == EventKind::AutoHome; 2];
        if event.kind != EventKind::AutoHome
            && let Some(index) = index
            && let Some(slope) = axis
                .keyframes()
                .and_then(|frames| frames.cubic_arrival_slope(index, settings.interpolation))
        {
            let direction = if settings.invert_script { -1.0 } else { 1.0 };
            arrival_velocity = Some(
                if self.playing && (0.0..1.0).contains(&target) && target != 0.0 {
                    slope * settings.script_scale * self.playback_speed * direction
                } else {
                    0.0
                },
            );
            rest = axis
                .keyframes()
                .and_then(|frames| frames.segment_rest(index))
                .unwrap_or_default();
            rest[1] |= arrival_velocity == Some(0.0);
        }
        if let Some(input) = settings.smart_limit_input_axis.and_then(|id| self.axis(id))
            && let Some(limit) = [
                Some(input.state.value).filter(|value| value.is_finite()),
                observed_position.and_then(|position| self.observed_limiter_value(input, position)),
            ]
            .into_iter()
            .flatten()
            .filter_map(|value| {
                LimitPoint::sample_curve(&settings.smart_limit_points, value * 100.0)
            })
            .reduce(f64::min)
        {
            let factor = limit / 100.0;
            if factor < 1.0 {
                arrival_velocity = None;
                rest = [false; 2];
            }
            match settings.smart_limit_mode {
                SmartLimitMode::Value => {
                    target = math::lerp(settings.smart_limit_target, target, factor)
                }
                SmartLimitMode::Speed => speed_scale = factor.powf(4.0),
            }
        }
        target.is_finite().then_some(PolledMove {
            target: target.clamp(0.0, 1.0),
            duration,
            source_position,
            speed_limit: settings
                .speed_limit_enabled
                .then_some(settings.speed_limit_units_per_second),
            speed_scale,
            arrival_velocity: arrival_velocity.filter(|velocity| velocity.is_finite()),
            rest,
            homing: event.kind == EventKind::AutoHome,
        })
    }

    fn observed_limiter_value(&self, input: &Axis, position: f64) -> Option<f64> {
        let settings = &input.settings;
        if input.state.is_auto_homing && (!self.playing || settings.auto_home_inside_script) {
            return None;
        }
        let segment = self.polled_segment(input, position)?;
        let frames = input.keyframes()?;
        let provider_fills_gap = settings.motion_provider_fill_gaps
            && frames
                .gap_duration(segment.index)
                .is_some_and(|duration| duration >= settings.motion_provider_minimum_gap_duration);
        if input.state.motion_provider_value.is_finite()
            && (settings.motion_provider_blend > 0.0 || provider_fills_gap)
        {
            return None;
        }
        // A stalled source can leave the interpolated input in a later
        // segment. Both the current live limit and the observed script's
        // limit apply until those clocks agree.
        let value = frames.interpolate(
            segment.index,
            self.polled_script_position(input, position),
            settings.interpolation,
        )?;
        Some(script_target(input.default, settings, value))
    }
}

#[cfg(test)]
mod tests {
    use super::{super::AxisState, *};
    use crate::{axis::AxisId, keyframes::Keyframes, playback::EngineError, script::Resource};
    use std::{convert::Infallible, sync::Arc};

    fn segment() -> AxisEvent {
        AxisEvent {
            kind: EventKind::SpeedLimitedScript,
            target: 0.75,
            duration: 2.0,
            speed_limit: Some(0.125),
            from: Some(Keyframe::new(0.0, 0.5)),
            to: Some(Keyframe::new(2.0, 1.0)),
        }
    }

    #[test]
    fn projects_playback_rate_and_limits_after_scale_and_inversion() -> Result<(), EngineError> {
        let [axis, input, ..] = AxisId::SR6;
        let mut engine = Engine::new([(axis, 0.5), (input, 0.5)])?;
        engine.playback_speed = 2.0;
        engine.initialize_axis_state(
            axis,
            AxisState {
                value: 0.75,
                ..AxisState::default()
            },
        )?;
        engine.initialize_axis_state(
            input,
            AxisState {
                value: 0.5,
                ..AxisState::default()
            },
        )?;

        let settings = &mut engine
            .axis_mut(axis)
            .ok_or(EngineError::UnknownAxis(axis))?
            .settings;
        settings.script_scale = 0.5;
        settings.invert_script = true;
        settings.smart_limit_input_axis = Some(input);
        settings.smart_limit_target = 0.75;
        settings.smart_limit_points = vec![
            LimitPoint {
                input: 0.0,
                output: 0.0,
            },
            LimitPoint {
                input: 100.0,
                output: 100.0,
            },
        ];
        let value = |engine: &Engine| -> Result<_, EngineError> {
            Ok(engine.polled_move(
                engine.axis(axis).ok_or(EngineError::UnknownAxis(axis))?,
                segment(),
            ))
        };
        let projected = value(&engine)?.ok_or(EngineError::UnknownAxis(axis))?;
        assert_eq!(projected.target, 0.5);
        assert_eq!(projected.duration, 1.0);
        assert_eq!(projected.source_position, 0.75);
        let settings = &mut engine
            .axis_mut(axis)
            .ok_or(EngineError::UnknownAxis(axis))?
            .settings;
        settings.speed_limit_enabled = true;
        settings.speed_limit_units_per_second = 0.125;
        assert_eq!(
            value(&engine)?.and_then(|movement| movement.speed_limit),
            Some(0.125)
        );
        let settings = &mut engine
            .axis_mut(axis)
            .ok_or(EngineError::UnknownAxis(axis))?
            .settings;
        settings.smart_limit_mode = SmartLimitMode::Speed;
        let projected = value(&engine)?.ok_or(EngineError::UnknownAxis(axis))?;
        assert_eq!(projected.target, 0.25);
        assert_eq!(projected.speed_scale, 0.0625);
        Ok(())
    }

    #[test]
    fn ignores_invalid_script_clocks_and_keeps_home_independent() -> Result<(), EngineError> {
        let axis = AxisId::SR6[0];
        let mut engine = Engine::new([(axis, 0.5)])?;
        engine.playback_speed = 0.0;
        let axis = engine.axis(axis).ok_or(EngineError::UnknownAxis(axis))?;
        assert_eq!(engine.polled_move(axis, segment()), None);
        let home = AxisEvent {
            kind: EventKind::AutoHome,
            target: 0.25,
            duration: 0.0,
            speed_limit: None,
            from: None,
            to: None,
        };
        assert_eq!(
            engine.polled_move(axis, home),
            Some(PolledMove {
                target: 0.25,
                duration: 0.001,
                source_position: 0.5,
                speed_limit: None,
                speed_scale: 1.0,
                arrival_velocity: None,
                rest: [true; 2],
                homing: true,
            })
        );
        Ok(())
    }

    #[test]
    fn a_segment_joined_part_way_moves_in_its_remaining_time()
    -> Result<(), Box<dyn std::error::Error>> {
        let axis = AxisId::SR6[0];
        let mut engine = Engine::new([(axis, 0.5)])?;
        engine.playing = true;
        engine.set_script(
            axis,
            Some(Arc::new(Resource {
                keyframes: Some(Arc::new(Keyframes::from_frames([
                    Keyframe::new(0.0, 0.0),
                    Keyframe::new(8.0, 1.0),
                ]))),
                ..Resource::default()
            })),
            &mut |_, _| Ok::<_, Infallible>(()),
        )?;
        let output = engine.axis(axis).ok_or("missing axis")?;
        // Resumed six seconds into an eight-second segment.
        let segment = engine
            .polled_segment(output, 6.0)
            .ok_or("missing segment")?;
        let movement = engine
            .polled_segment_move(output, segment, 6.0)
            .ok_or("missing move")?;
        assert_eq!(movement.duration, 2.0);
        Ok(())
    }

    #[test]
    fn a_source_stall_cannot_bypass_the_observed_smart_limit()
    -> Result<(), Box<dyn std::error::Error>> {
        let [axis, input, ..] = AxisId::SR6;
        let mut engine = Engine::new([(axis, 0.5), (input, 0.5)])?;
        engine.playing = true;
        engine.set_script(
            input,
            Some(Arc::new(Resource {
                keyframes: Some(Arc::new(Keyframes::from_frames([
                    Keyframe::new(0.0, 1.0),
                    Keyframe::new(0.25, 0.0),
                    Keyframe::new(0.5, 1.0),
                    Keyframe::new(1.0, 1.0),
                ]))),
                ..Resource::default()
            })),
            &mut |_, _| Ok::<_, Infallible>(()),
        )?;
        engine.initialize_axis_state(
            input,
            AxisState {
                value: 1.0,
                motion_provider_value: 1.0,
                ..AxisState::default()
            },
        )?;
        engine
            .axis_mut(input)
            .ok_or("missing input")?
            .settings
            .interpolation = math::Interpolation::Step;

        let settings = &mut engine.axis_mut(axis).ok_or("missing output")?.settings;
        settings.smart_limit_input_axis = Some(input);
        settings.smart_limit_mode = SmartLimitMode::Speed;
        settings.smart_limit_target = 0.25;
        settings.smart_limit_points = vec![
            LimitPoint {
                input: 0.0,
                output: 0.0,
            },
            LimitPoint {
                input: 100.0,
                output: 100.0,
            },
        ];
        let project = |engine: &Engine| {
            engine.project_polled_move(engine.axis(axis)?, segment(), None, Some(0.26))
        };
        assert_eq!(
            project(&engine).ok_or("missing observed move")?.speed_scale,
            0.0
        );
        engine
            .axis_mut(axis)
            .ok_or("missing output")?
            .settings
            .smart_limit_mode = SmartLimitMode::Value;
        assert_eq!(project(&engine).ok_or("missing limited move")?.target, 0.25);
        engine
            .axis_mut(input)
            .ok_or("missing input")?
            .settings
            .motion_provider_blend = 1.0;
        assert_eq!(
            project(&engine)
                .ok_or("missing provider-driven move")?
                .target,
            1.0
        );
        Ok(())
    }
}
