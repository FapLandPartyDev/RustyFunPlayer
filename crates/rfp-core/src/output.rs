//! Deterministic output mapping and TCode frame state, independent of transport I/O.

use std::fmt;

use crate::{
    axis::AxisId, math, number::culture::NumberSymbols, playback::PolledMove, tcode::TCode,
};

pub mod stats;

const UNDEFINED: f64 = f64::from_bits(0xfff8_0000_0000_0000);

#[derive(Clone, Copy, Debug)]
pub struct AxisOutputSettings {
    pub minimum: f64,
    pub maximum: f64,
    pub enabled: bool,
}

impl Default for AxisOutputSettings {
    fn default() -> Self {
        Self {
            minimum: 0.0,
            maximum: 1.0,
            enabled: true,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct FixedOutputSettings {
    pub offload_elapsed_time: bool,
    pub send_dirty_values_only: bool,
    pub additional_elapsed_ms: f64,
}

impl Default for FixedOutputSettings {
    fn default() -> Self {
        Self {
            offload_elapsed_time: false,
            send_dirty_values_only: true,
            additional_elapsed_ms: 0.0,
        }
    }
}

#[derive(Debug)]
struct OutputAxis {
    id: AxisId,
    default: f64,
    settings: AxisOutputSettings,
    current: f64,
    last_sent: f64,
}

#[derive(Debug, thiserror::Error)]
#[error("duplicate output axis: {0}")]
pub struct DuplicateOutputAxis(pub AxisId);

#[derive(Debug, thiserror::Error)]
pub enum OutputError<E> {
    #[error("cannot read output axis {axis}: {source}")]
    Value { axis: AxisId, source: E },
    #[error("TCode formatting failed: {0}")]
    Format(fmt::Error),
    #[error("the previous fixed frame has not been acknowledged")]
    UnacknowledgedFrame,
    #[error("unknown output axis: {0}")]
    UnknownAxis(AxisId),
}

#[derive(Debug)]
pub struct TCodeOutput {
    axes: Vec<OutputAxis>,
    encoder: TCode,
    buffer: String,
    pending: Option<FixedOutputSettings>,
}

#[derive(Debug)]
pub struct PolledFrame<'a> {
    pub data: &'a str,
    pub origin: PolledOrigin,
    pub target: [f64; 2],
    pub duration_ms: u32,
    pub gradient: Option<i32>,
}

#[derive(Clone, Copy, Debug)]
pub struct PolledOrigin {
    /// Lower and upper bounds on the device's current position and velocity.
    pub position: [f64; 2],
    pub velocity: [f64; 2],
    pub previous_target: [f64; 2],
}

/// How a polled move is shaped on the wire.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum PolledMotion {
    /// TCode v0.3 linear interval moves.
    #[default]
    Linear,
    /// TCode v0.4 `G` arrival gradients. The device starts each move at its
    /// current velocity, so this needs a bounded commanded origin.
    Gradient,
    /// TCode v0.4 `<` and `>` ease modifiers. The device starts or ends at
    /// zero speed between its current position and the target, so a move is
    /// safe from an unknown origin.
    Eased,
}

impl PolledMotion {
    /// The peer reported TCode v0.4 and reads digits as a decimal fraction.
    pub fn is_v04(self) -> bool {
        self != Self::Linear
    }
}

#[derive(Clone, Copy, Debug)]
pub struct PolledEncoding<'a> {
    pub additional_ms: f64,
    pub motion: PolledMotion,
    pub symbols: &'a NumberSymbols,
}

impl TCodeOutput {
    pub fn new(
        definitions: impl IntoIterator<Item = (AxisId, f64)>,
        encoder: TCode,
    ) -> Result<Self, DuplicateOutputAxis> {
        let mut axes: Vec<OutputAxis> = Vec::new();
        for (id, default) in definitions {
            if axes.iter().any(|axis| axis.id == id) {
                return Err(DuplicateOutputAxis(id));
            }
            axes.push(OutputAxis {
                id,
                default,
                settings: AxisOutputSettings::default(),
                current: UNDEFINED,
                last_sent: UNDEFINED,
            });
        }
        // Covers the longest finite .NET custom-number text plus axis/interval.
        let buffer = String::with_capacity(axes.len() * 384);
        Ok(Self {
            axes,
            encoder,
            buffer,
            pending: None,
        })
    }

    pub fn settings_mut(&mut self, id: AxisId) -> Option<&mut AxisOutputSettings> {
        self.axes
            .iter_mut()
            .find(|axis| axis.id == id)
            .map(|axis| &mut axis.settings)
    }

    /// Mapped current value and the original last-sent cache, in that order.
    pub fn cached_values(&self, id: AxisId) -> Option<(f64, f64)> {
        self.axes
            .iter()
            .find(|axis| axis.id == id)
            .map(|axis| (axis.current, axis.last_sent))
    }

    /// Sample first, then process inbound gestures, then prepare the frame.
    /// Gestures may change enabled/range settings after these values were mapped.
    pub fn sample_values<E>(
        &mut self,
        value: impl FnMut(AxisId) -> Result<f64, E>,
    ) -> Result<(), OutputError<E>> {
        self.sample_using(value, |axis| (axis.settings.minimum, axis.settings.maximum))
    }

    /// Native targets keep their range properties live while an I/O worker is
    /// running. Read each range after that axis's provider/default lookup;
    /// taking a settings snapshot for the whole frame changes this ordering.
    pub fn sample_values_with_ranges<E>(
        &mut self,
        value: impl FnMut(AxisId) -> Result<f64, E>,
        mut range: impl FnMut(AxisId) -> (f64, f64),
    ) -> Result<(), OutputError<E>> {
        self.sample_using(value, |axis| range(axis.id))
    }

    fn sample_using<E>(
        &mut self,
        mut value: impl FnMut(AxisId) -> Result<f64, E>,
        mut range: impl FnMut(&OutputAxis) -> (f64, f64),
    ) -> Result<(), OutputError<E>> {
        if self.pending.is_some() {
            return Err(OutputError::UnacknowledgedFrame);
        }
        // GetValues reads and maps every configured axis before filtering, even
        // disabled ones. A failing provider leaves earlier cached updates intact.
        for axis in &mut self.axes {
            let value = value(axis.id).map_err(|source| OutputError::Value {
                axis: axis.id,
                source,
            })?;
            let value = if value.is_finite() {
                value
            } else {
                axis.default
            };
            let (minimum, maximum) = range(axis);
            axis.current = math::lerp(minimum, maximum, value);
        }
        Ok(())
    }

    pub fn prepare_fixed(
        &mut self,
        elapsed: f64,
        settings: FixedOutputSettings,
    ) -> Result<&str, OutputError<std::convert::Infallible>> {
        self.prepare_using(elapsed, settings, None, |axis| axis.settings.enabled)
    }

    /// Enabled properties are enumerated during formatting and again after
    /// successful native I/O, rather than captured with the mapped samples.
    pub fn prepare_fixed_with_enabled(
        &mut self,
        elapsed: f64,
        settings: FixedOutputSettings,
        mut enabled: impl FnMut(AxisId) -> bool,
    ) -> Result<&str, OutputError<std::convert::Infallible>> {
        self.prepare_using(elapsed, settings, None, |axis| enabled(axis.id))
    }

    /// Original serial output uses ambient numeric symbols followed by ASCII
    /// replacement. Other transports must select their own actual encoding.
    pub fn prepare_fixed_ascii_with_enabled(
        &mut self,
        elapsed: f64,
        settings: FixedOutputSettings,
        symbols: &NumberSymbols,
        mut enabled: impl FnMut(AxisId) -> bool,
    ) -> Result<&str, OutputError<std::convert::Infallible>> {
        self.prepare_using(elapsed, settings, Some(symbols), |axis| enabled(axis.id))
    }

    fn prepare_using(
        &mut self,
        elapsed: f64,
        settings: FixedOutputSettings,
        symbols: Option<&NumberSymbols>,
        mut enabled: impl FnMut(&OutputAxis) -> bool,
    ) -> Result<&str, OutputError<std::convert::Infallible>> {
        if self.pending.is_some() {
            return Err(OutputError::UnacknowledgedFrame);
        }
        self.buffer.clear();
        let interval = (!settings.offload_elapsed_time).then(|| {
            let measured_ms = elapsed * 1000.0;
            if settings.additional_elapsed_ms == 0.0 {
                measured_ms
            } else {
                measured_ms + settings.additional_elapsed_ms
            }
        });
        let values = self
            .axes
            .iter()
            .filter(|axis| {
                (!settings.send_dirty_values_only
                    || self.encoder.is_value_dirty(axis.current, axis.last_sent))
                    && enabled(axis)
            })
            .map(|axis| (axis.id, axis.current));
        match symbols {
            Some(symbols) => {
                self.encoder
                    .write_ascii_frame(&mut self.buffer, values, interval, symbols)
            }
            None => self.encoder.write_frame(&mut self.buffer, values, interval),
        }
        .map_err(OutputError::Format)?;
        if !self.buffer.is_empty() {
            self.pending = Some(settings);
        }
        Ok(&self.buffer)
    }

    /// Call only after the complete prepared frame was successfully written.
    /// Failed or cancelled writes require dropping the transport and this state.
    pub fn acknowledge_fixed(&mut self) {
        self.acknowledge_using(|axis| axis.settings.enabled);
    }

    pub fn acknowledge_fixed_with_enabled(&mut self, mut enabled: impl FnMut(AxisId) -> bool) {
        self.acknowledge_using(|axis| enabled(axis.id));
    }

    /// The device no longer holds the sent values, as after `DSTOP`: every
    /// axis stays dirty until a frame carrying it is acknowledged.
    pub fn forget_sent(&mut self) {
        for axis in &mut self.axes {
            axis.last_sent = UNDEFINED;
        }
    }

    /// A datagram rejected before transmission leaves the sent cache intact.
    /// Sample a fresh position on the next tick instead of retrying this frame.
    pub fn discard_fixed(&mut self) {
        self.pending = None;
    }

    fn acknowledge_using(&mut self, mut enabled: impl FnMut(&OutputAxis) -> bool) {
        let Some(settings) = self.pending.take() else {
            return;
        };
        // The original lazy filter is enumerated again after writing. Respect
        // enabled-state changes applied while the transport operation completed,
        // even when that newly enabled axis was absent from the encoded frame.
        for axis in &mut self.axes {
            if (!settings.send_dirty_values_only
                || self.encoder.is_value_dirty(axis.current, axis.last_sent))
                && enabled(axis)
            {
                axis.last_sent = axis.current;
            }
        }
    }

    pub fn prepare_polled(
        &mut self,
        id: AxisId,
        target: f64,
        duration: f64,
    ) -> Result<&str, OutputError<std::convert::Infallible>> {
        if self.pending.is_some() {
            return Err(OutputError::UnacknowledgedFrame);
        }
        self.buffer.clear();
        let axis = self
            .axes
            .iter()
            .find(|axis| axis.id == id)
            .ok_or(OutputError::UnknownAxis(id))?;
        if axis.settings.enabled && target.is_finite() {
            let value = math::lerp(axis.settings.minimum, axis.settings.maximum, target);
            self.encoder
                .write_frame(&mut self.buffer, [(id, value)], Some(duration * 1000.0))
                .map_err(OutputError::Format)?;
        }
        Ok(&self.buffer)
    }

    /// Apply limits in the same units and duration that the transport sends.
    /// A connection supplies its current commanded position during a ramp.
    pub fn prepare_polled_ascii(
        &mut self,
        id: AxisId,
        movement: PolledMove,
        commanded: Option<PolledOrigin>,
        encoding: PolledEncoding<'_>,
    ) -> Result<Option<PolledFrame<'_>>, OutputError<std::convert::Infallible>> {
        if self.pending.is_some() {
            return Err(OutputError::UnacknowledgedFrame);
        }
        let axis = self
            .axes
            .iter()
            .find(|axis| axis.id == id)
            .ok_or(OutputError::UnknownAxis(id))?;
        if !axis.settings.enabled || !movement.target.is_finite() {
            return Ok(None);
        }
        let AxisOutputSettings {
            minimum, maximum, ..
        } = axis.settings;
        if !(0.0..=1.0).contains(&minimum)
            || !(minimum..=1.0).contains(&maximum)
            || !movement.duration.is_finite()
            || !encoding.additional_ms.is_finite()
            || !(0.0..=1.0).contains(&movement.speed_scale)
        {
            return Ok(None);
        }
        let span = maximum - minimum;
        let mut duration_ms =
            TCode::interval_code((movement.duration * 1000.0 + encoding.additional_ms).max(1.0))
                as u32;
        let from = commanded.map_or_else(
            || math::lerp(minimum, maximum, movement.source_position),
            |origin| origin.position[0].midpoint(origin.position[1]),
        );
        let holding = movement.speed_scale == 0.0;
        if !from.is_finite()
            || (holding
                && commanded.is_none_or(|origin| {
                    origin.position[0] != origin.position[1]
                        && (origin.position != origin.previous_target
                            || origin.velocity != [0.0; 2])
                }))
        {
            return Ok(None);
        }
        let desired = math::lerp(minimum, maximum, movement.target);
        let desired = math::lerp(from, desired, movement.speed_scale).clamp(minimum, maximum);
        // An eased end holds zero speed, which suits script reversals and
        // homing. A partial ease reaches twice the average speed at its other
        // end, and a rest-to-rest move 1.5 times at its midpoint.
        let ease = if encoding.motion == PolledMotion::Eased && !holding && desired != from {
            movement.rest
        } else {
            [false; 2]
        };
        let peak_speed = match ease {
            [false, false] => 1.0,
            [true, true] => 1.5,
            _ => 2.0,
        };
        // Legacy writers normalize against all nines. A compatible firmware
        // can instead interpret the same digits as a decimal fraction.
        let encoder = self.encoder.tempest_compatible();
        let encoding_scale = encoder.position_scale();
        let maximum_scale = encoding_scale + 1.0;
        let minimum_scale = if encoding.motion.is_v04() {
            maximum_scale
        } else {
            encoding_scale
        };
        let mut lower = (minimum * maximum_scale).ceil();
        let mut upper = (maximum * minimum_scale).floor().min(encoding_scale);
        if lower > upper {
            return Ok(None);
        }
        let preferred = if holding {
            // A settled ramp already uses the receiver's coordinate scale.
            // Encoding it as a fresh script target can move it by one code.
            (commanded.map_or(from, |origin| origin.position[0]) * maximum_scale).round()
        } else {
            encoder
                .position_code(desired)
                .map_err(OutputError::Format)?
        };
        let speed_limit = match movement.speed_limit {
            Some(speed) if speed.is_nan() || speed < 0.0 => return Ok(None),
            Some(speed) if speed.is_finite() => speed * span,
            _ => f64::INFINITY,
        };
        if speed_limit.is_finite() && !holding {
            if let Some(origin) = commanded {
                let step = speed_limit * f64::from(duration_ms) / 1000.0 / peak_speed;
                let nearest = origin.position[0].min(origin.previous_target[0]);
                let furthest = origin.position[1].max(origin.previous_target[1]);
                lower = lower.max(((furthest - step) * maximum_scale).ceil());
                upper = upper.min(((nearest + step) * minimum_scale).floor());
                // Rounding outward could cross a limit. Let the previous ramp
                // continue if no wire position is safe for every possible origin.
                if lower > upper {
                    return Ok(None);
                }
            } else {
                // D1 identifies the protocol. It provides no position or velocity.
                // A first linear move must be safe from either physical endpoint.
                let code = preferred.clamp(lower, upper);
                let distance = (code / minimum_scale).max(1.0 - code / maximum_scale);
                let required_ms = (distance / speed_limit * peak_speed * 1000.0).ceil();
                if required_ms > f64::from(i32::MAX) {
                    return Ok(None);
                }
                duration_ms = duration_ms.max(required_ms as u32);
            }
        }
        if holding && !(lower..=upper).contains(&preferred) {
            return Ok(None);
        }
        let code = preferred.clamp(lower, upper);
        let target = [code / maximum_scale, code / minimum_scale];
        let write_value = code / encoding_scale;
        let duration = f64::from(duration_ms) / 1000.0;
        let gradient = movement
            .arrival_velocity
            .filter(|_| encoding.motion == PolledMotion::Gradient && !holding)
            .zip(commanded)
            .and_then(|(velocity, origin)| {
                let code = (velocity * span * movement.duration / duration * 1000.0).round() as i32;
                [code, 0].into_iter().find(|code| {
                    let end_velocity = f64::from(*code) / 1000.0;
                    origin.position.into_iter().all(|from| {
                        origin.velocity.into_iter().all(|start_velocity| {
                            cubic_within_limits(
                                from,
                                target[0],
                                start_velocity,
                                end_velocity,
                                duration,
                                minimum..=maximum,
                                speed_limit,
                            )
                        })
                    })
                })
            });
        self.buffer.clear();
        match (gradient, ease) {
            (Some(gradient), _) => encoder.write_ascii_gradient(
                &mut self.buffer,
                id,
                write_value,
                duration_ms,
                gradient,
                encoding.symbols,
            ),
            (None, [false, false]) => encoder.write_ascii_frame(
                &mut self.buffer,
                [(id, write_value)],
                Some(f64::from(duration_ms)),
                encoding.symbols,
            ),
            (None, ease) => encoder.write_ascii_eased(
                &mut self.buffer,
                id,
                write_value,
                duration_ms,
                ease,
                encoding.symbols,
            ),
        }
        .map_err(OutputError::Format)?;
        Ok(Some(PolledFrame {
            data: &self.buffer,
            origin: commanded.unwrap_or(PolledOrigin {
                position: [0.0, 1.0],
                velocity: [0.0; 2], // The first move is linear and discards incoming velocity.
                previous_target: target,
            }),
            target,
            duration_ms,
            gradient,
        }))
    }
}

fn cubic_within_limits(
    from: f64,
    target: f64,
    start_velocity: f64,
    end_velocity: f64,
    duration: f64,
    range: std::ops::RangeInclusive<f64>,
    speed_limit: f64,
) -> bool {
    // The Bézier hull bounds every point of the Hermite segment and its slope.
    // The equal-endpoint timeout curve can travel 4/27 of its initial tangent.
    let slope = 3.0 * (target - from) / duration;
    [
        from,
        from + start_velocity * duration / 3.0,
        target - end_velocity * duration / 3.0,
        target,
        target + end_velocity * 2.0 * (4.0 / 27.0),
    ]
    .iter()
    .all(|position| range.contains(position))
        && [
            start_velocity,
            slope - start_velocity - end_velocity,
            end_velocity,
        ]
        .into_iter()
        .all(|velocity| velocity.abs() <= speed_limit)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gradient_requires_capability_and_leaves_room_for_packet_loss()
    -> Result<(), Box<dyn std::error::Error>> {
        let axis = AxisId::SR6[0];
        let mut output = TCodeOutput::new([(axis, 0.5)], TCode::new(4)?)?;
        let settings = output
            .settings_mut(axis)
            .ok_or(OutputError::<std::convert::Infallible>::UnknownAxis(axis))?;
        settings.minimum = 0.2;
        settings.maximum = 0.8;
        let symbols = NumberSymbols::default();
        let encoding = PolledEncoding {
            additional_ms: 0.0,
            motion: PolledMotion::Gradient,
            symbols: &symbols,
        };
        let mut movement = PolledMove {
            target: 0.75,
            duration: 1.0,
            source_position: 0.5,
            speed_limit: None,
            speed_scale: 1.0,
            arrival_velocity: Some(0.125),
            rest: [false; 2],
            homing: false,
        };
        let frame = output
            .prepare_polled_ascii(axis, movement, None, encoding)?
            .ok_or("missing first linear frame")?;
        assert_eq!(frame.data, "L06499I1000\n");
        let settled = Some(PolledOrigin {
            position: [0.5; 2],
            velocity: [0.0; 2],
            previous_target: [0.5; 2],
        });
        let frame = output
            .prepare_polled_ascii(axis, movement, settled, encoding)?
            .ok_or("missing cubic frame")?;
        assert_eq!(frame.data, "L06499I1000G75\n");
        movement.target = 1.0;
        let frame = output
            .prepare_polled_ascii(axis, movement, settled, encoding)?
            .ok_or("missing held endpoint")?;
        assert_eq!(frame.data, "L07999I1000G0\n");
        let frame = output
            .prepare_polled_ascii(
                axis,
                movement,
                None,
                PolledEncoding {
                    motion: PolledMotion::Linear,
                    ..encoding
                },
            )?
            .ok_or("missing non-cubic frame")?;
        assert_eq!(frame.data, "L07999I1000\n");
        Ok(())
    }

    #[test]
    fn polled_wire_limits_the_ramp_from_both_current_and_previous_target()
    -> Result<(), Box<dyn std::error::Error>> {
        let axis = AxisId::SR6[0];
        let mut output = TCodeOutput::new([(axis, 0.5)], TCode::new(4)?)?;
        let settings = output
            .settings_mut(axis)
            .ok_or(OutputError::<std::convert::Infallible>::UnknownAxis(axis))?;
        settings.minimum = 0.3;
        settings.maximum = 0.7;
        let movement = PolledMove {
            target: 0.0,
            duration: 1.0,
            source_position: 0.0,
            speed_limit: Some(0.05),
            speed_scale: 1.0,
            arrival_velocity: None,
            rest: [false; 2],
            homing: false,
        };
        let frame = output
            .prepare_polled_ascii(
                axis,
                movement,
                Some(PolledOrigin {
                    position: [0.49; 2],
                    previous_target: [0.4919; 2],
                    velocity: [0.0; 2],
                }),
                PolledEncoding {
                    additional_ms: 0.0,
                    motion: PolledMotion::Linear,
                    symbols: &NumberSymbols::default(),
                },
            )?
            .ok_or("missing bounded frame")?;
        assert_eq!(frame.data, "L04719I1000\n");
        assert!(frame.target[0] >= 0.4919 - 0.02);
        assert!(frame.target[0] >= 0.49 - 0.02);
        Ok(())
    }

    #[test]
    fn startup_uses_worst_case_position_and_never_inherits_velocity()
    -> Result<(), Box<dyn std::error::Error>> {
        let axis = AxisId::SR6[0];
        let mut output = TCodeOutput::new([(axis, 0.5)], TCode::new(4)?)?;
        let settings = output.settings_mut(axis).ok_or("missing axis")?;
        settings.minimum = 0.3;
        settings.maximum = 0.7;
        let symbols = NumberSymbols::default();
        let encoding = PolledEncoding {
            additional_ms: 0.0,
            motion: PolledMotion::Gradient,
            symbols: &symbols,
        };
        let mut movement = PolledMove {
            target: 0.9,
            duration: 2.0,
            source_position: 0.9,
            speed_limit: Some(0.1),
            speed_scale: 1.0,
            arrival_velocity: Some(0.0),
            rest: [false; 2],
            homing: false,
        };
        let frame = output
            .prepare_polled_ascii(axis, movement, None, encoding)?
            .ok_or("missing startup frame")?;
        assert_eq!(frame.data, "L06599I16498\n");
        assert_eq!(frame.origin.position, [0.0, 1.0]);
        let still_moving = Some(PolledOrigin {
            position: [0.15, 0.9],
            velocity: [-0.04, 0.04],
            previous_target: frame.target,
        });
        assert!(
            output
                .prepare_polled_ascii(axis, movement, still_moving, encoding)?
                .is_none(),
            "no target is reachable from both possible positions"
        );
        movement.speed_limit = Some(0.0);
        assert!(
            output
                .prepare_polled_ascii(axis, movement, None, encoding)?
                .is_none()
        );
        Ok(())
    }

    #[test]
    fn zero_smart_limit_keeps_the_exact_firmware_position() -> Result<(), Box<dyn std::error::Error>>
    {
        let axis = AxisId::SR6[0];
        let mut output = TCodeOutput::new([(axis, 0.5)], TCode::new(4)?)?;
        let symbols = NumberSymbols::default();
        let encoding = PolledEncoding {
            additional_ms: 0.0,
            motion: PolledMotion::Gradient,
            symbols: &symbols,
        };
        let movement = PolledMove {
            target: 0.4,
            duration: 0.25,
            source_position: 0.5,
            speed_limit: None,
            speed_scale: 0.0,
            arrival_velocity: Some(-0.2),
            rest: [false; 2],
            homing: false,
        };
        let origin = Some(PolledOrigin {
            position: [0.5023; 2],
            velocity: [0.0; 2],
            previous_target: [0.5023; 2],
        });
        let frame = output
            .prepare_polled_ascii(axis, movement, origin, encoding)?
            .ok_or("missing hold frame")?;
        assert_eq!(frame.data, "L05023I250\n");
        output.settings_mut(axis).ok_or("missing axis")?.maximum = 0.5;
        assert!(
            output
                .prepare_polled_ascii(axis, movement, origin, encoding)?
                .is_none()
        );
        // `DSTOP` froze the axis somewhere in a span, as `TimedRamp::freeze`
        // reports it: a hold would jump to a guess, so the axis is left alone.
        output.settings_mut(axis).ok_or("missing axis")?.maximum = 1.0;
        let frozen = Some(PolledOrigin {
            position: [0.45, 0.55],
            velocity: [0.0; 2],
            previous_target: [0.45; 2],
        });
        assert!(
            output
                .prepare_polled_ascii(axis, movement, frozen, encoding)?
                .is_none()
        );
        Ok(())
    }

    #[test]
    fn unnegotiated_intervals_respect_both_decimal_scales() -> Result<(), Box<dyn std::error::Error>>
    {
        let axis = AxisId::STROKE;
        let mut output = TCodeOutput::new([(axis, 0.5)], TCode::new(6)?)?;
        let encoding = PolledEncoding {
            additional_ms: 0.0,
            motion: PolledMotion::Linear,
            symbols: &NumberSymbols::default(),
        };
        let mut movement = PolledMove {
            target: 0.0,
            duration: 2.0,
            source_position: 0.5,
            speed_limit: None,
            speed_scale: 1.0,
            arrival_velocity: None,
            rest: [false; 2],
            homing: false,
        };
        output.settings_mut(axis).ok_or("missing axis")?.minimum = 0.55555;
        let frame = output
            .prepare_polled_ascii(axis, movement, None, encoding)?
            .ok_or("missing minimum target")?;
        assert_eq!(frame.data, "L05556I2000\n");
        assert_eq!(frame.target, [0.5556, 5556.0 / 9999.0]);

        let settings = output.settings_mut(axis).ok_or("missing axis")?;
        settings.minimum = 0.2;
        settings.maximum = 0.8;
        movement.target = 0.2;
        movement.speed_limit = Some(0.016 / (settings.maximum - settings.minimum));
        let frame = output
            .prepare_polled_ascii(axis, movement, None, encoding)?
            .ok_or("missing startup target")?;
        assert_eq!(frame.data, "L03200I42500\n");
        let stationary = PolledOrigin {
            position: frame.target,
            previous_target: frame.target,
            velocity: [0.0; 2],
        };

        movement.speed_scale = 0.0;
        let frame = output
            .prepare_polled_ascii(axis, movement, Some(stationary), encoding)?
            .ok_or("missing stationary target")?;
        assert_eq!(frame.data, "L03200I2000\n");
        Ok(())
    }

    #[test]
    fn eased_moves_rest_at_reversals_and_slow_for_their_peak_speed()
    -> Result<(), Box<dyn std::error::Error>> {
        let axis = AxisId::STROKE;
        let mut output = TCodeOutput::new([(axis, 0.5)], TCode::new(4)?)?;
        let settings = output.settings_mut(axis).ok_or("missing axis")?;
        settings.minimum = 0.2;
        settings.maximum = 0.8;
        let symbols = NumberSymbols::default();
        let encoding = PolledEncoding {
            additional_ms: 0.0,
            motion: PolledMotion::Eased,
            symbols: &symbols,
        };
        let mut movement = PolledMove {
            target: 1.0,
            duration: 1.0,
            source_position: 0.5,
            speed_limit: None,
            speed_scale: 1.0,
            arrival_velocity: Some(0.0),
            rest: [true; 2],
            homing: false,
        };
        for (rest, wire) in [
            ([true, true], "L07999I1000<>\n"),
            ([true, false], "L07999I1000<\n"),
            ([false, true], "L07999I1000>\n"),
            ([false, false], "L07999I1000\n"),
        ] {
            movement.rest = rest;
            let frame = output
                .prepare_polled_ascii(axis, movement, None, encoding)?
                .ok_or("missing eased frame")?;
            assert_eq!(frame.data, wire);
        }
        // A move from either physical endpoint stays under the limit at its peak.
        movement.speed_limit = Some(0.5);
        for (rest, wire) in [
            ([false, false], "L07999I2667\n"),
            ([true, true], "L07999I4000<>\n"),
            ([false, true], "L07999I5333>\n"),
        ] {
            movement.rest = rest;
            let frame = output
                .prepare_polled_ascii(axis, movement, None, encoding)?
                .ok_or("missing limited frame")?;
            assert_eq!(frame.data, wire);
        }
        // Older firmware and gradient output keep their own shapes.
        movement.speed_limit = None;
        let frame = output
            .prepare_polled_ascii(
                axis,
                movement,
                None,
                PolledEncoding {
                    motion: PolledMotion::Linear,
                    ..encoding
                },
            )?
            .ok_or("missing linear frame")?;
        assert_eq!(frame.data, "L07999I1000\n");
        Ok(())
    }
}
