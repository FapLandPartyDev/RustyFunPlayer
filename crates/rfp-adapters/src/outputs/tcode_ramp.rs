//! Track the bounded device state between timed TCode commands.

use std::time::{Duration, Instant};

use rfp_core::output::{PolledFrame, PolledOrigin};

#[derive(Debug)]
pub(crate) struct TimedRamp {
    origin: PolledOrigin,
    to: [f64; 2],
    started: Instant,
    duration: Duration,
    gradient: Option<i32>,
    wire_delay: f64,
    frozen: Option<PolledOrigin>,
}

impl TimedRamp {
    pub(crate) fn new(frame: &PolledFrame<'_>, started: Instant, delay: f64) -> Self {
        Self {
            origin: frame.origin,
            to: frame.target,
            started,
            duration: Duration::from_millis(frame.duration_ms.into()),
            gradient: frame.gradient,
            wire_delay: delay + started.elapsed().as_secs_f64(),
            frozen: None,
        }
    }

    /// `DSTOP` holds the axis wherever it was when the line arrived, within
    /// `delay` seconds from `now`.
    pub(crate) fn freeze(&mut self, now: Instant, delay: f64) {
        let origin = self.position(now, delay);
        self.frozen = Some(PolledOrigin {
            velocity: [0.0; 2],
            // A target inside the frozen span keeps the speed limits' envelope.
            // It differs from a span, so a zero-speed hold leaves the stopped
            // axis alone unless its position is known exactly.
            previous_target: [origin.position[0]; 2],
            ..origin
        });
    }

    pub(crate) fn position(&self, now: Instant, next_wire_delay: f64) -> PolledOrigin {
        if let Some(frozen) = self.frozen {
            return frozen;
        }
        let elapsed = now.duration_since(self.started).as_secs_f64();
        let duration = self.duration.as_secs_f64();
        // Firmware applies the frame on receipt of its newline and reports
        // position on integer millisecond ticks. Include both possible phases.
        let earliest = (elapsed - self.wire_delay).max(0.0);
        let latest = elapsed + next_wire_delay;
        let mut bounds = RampBounds::empty();
        if earliest <= duration {
            let times = [earliest, latest.min(duration)];
            if let Some(gradient) = self.gradient {
                let arrival = f64::from(gradient) / 1000.0;
                for from in self.origin.position {
                    for start in self.origin.velocity {
                        bounds.cubic(times, duration, [from, self.to[0]], [start, arrival]);
                    }
                }
            } else {
                for from in self.origin.position {
                    for target in self.to {
                        let rate = (target - from) / duration;
                        for elapsed in times {
                            bounds
                                .add(rfp_core::math::lerp(from, target, elapsed / duration), rate);
                        }
                    }
                }
            }
        }
        let settling = self.gradient.filter(|&gradient| gradient != 0);
        if latest > duration {
            if let Some(gradient) = settling {
                // Tempest begins a one-second timeout ramp at the last target.
                bounds.cubic(
                    [
                        (earliest - duration).clamp(0.0, 1.0),
                        (latest - duration).min(1.0),
                    ],
                    1.0,
                    [self.to[0]; 2],
                    [f64::from(gradient) / 1000.0, 0.0],
                );
            } else {
                for target in self.to {
                    bounds.add(target, 0.0);
                }
            }
        }
        // Tempest rounds its sampled position and truncates velocity to wire
        // units before using them as the next ramp's origin.
        let moving = earliest <= duration || settling.is_some() && earliest < duration + 1.0;
        let position_padding = if moving { 0.0001 } else { 0.0 };
        let velocity_padding = if moving { 0.001 } else { 0.0 };
        PolledOrigin {
            position: [
                (bounds.position[0] - position_padding).max(0.0),
                (bounds.position[1] + position_padding).min(1.0),
            ],
            velocity: [
                bounds.velocity[0] - velocity_padding,
                bounds.velocity[1] + velocity_padding,
            ],
            previous_target: self.to,
        }
    }
}

struct RampBounds {
    position: [f64; 2],
    velocity: [f64; 2],
}

impl RampBounds {
    fn empty() -> Self {
        Self {
            position: [f64::INFINITY, f64::NEG_INFINITY],
            velocity: [f64::INFINITY, f64::NEG_INFINITY],
        }
    }

    fn add(&mut self, position: f64, velocity: f64) {
        include(&mut self.position, position);
        include(&mut self.velocity, velocity);
    }

    fn cubic(&mut self, times: [f64; 2], duration: f64, position: [f64; 2], velocity: [f64; 2]) {
        let [(from, v0), (to, v1)] = times.map(|elapsed| {
            cubic_sample(
                position[0],
                position[1],
                velocity[0],
                velocity[1],
                elapsed / duration,
                duration,
            )
        });
        self.add(from, v0);
        self.add(to, v1);
        // Bézier bounds on this subinterval include turning points between
        // its endpoints. Evaluate this for each corner of the incoming state.
        let span = times[1] - times[0];
        if span > f64::EPSILON {
            include(&mut self.position, from + v0 * span / 3.0);
            include(&mut self.position, to - v1 * span / 3.0);
            include(&mut self.velocity, 3.0 * (to - from) / span - v0 - v1);
        }
    }
}

fn include(bounds: &mut [f64; 2], value: f64) {
    *bounds = [bounds[0].min(value), bounds[1].max(value)];
}

fn cubic_sample(from: f64, to: f64, v0: f64, v1: f64, progress: f64, seconds: f64) -> (f64, f64) {
    let delta = to - from;
    let incoming = v0 * seconds;
    let outgoing = v1 * seconds;
    let a = -2.0 * delta + incoming + outgoing;
    let b = 3.0 * delta - 2.0 * incoming - outgoing;
    let position = ((a * progress + b) * progress + incoming) * progress + from;
    let velocity = ((3.0 * a * progress + 2.0 * b) * progress + incoming) / seconds;
    (position, velocity)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interval_boundary_includes_active_velocity_and_hold() {
        let start = Instant::now();
        let mut ramp = TimedRamp {
            origin: PolledOrigin {
                position: [0.5; 2],
                velocity: [0.0; 2],
                previous_target: [0.5; 2],
            },
            to: [0.7; 2],
            started: start,
            duration: Duration::from_millis(25),
            gradient: None,
            wire_delay: 0.003,
            frozen: None,
        };
        let boundary = ramp.position(start + Duration::from_millis(26), 0.003);
        assert!(boundary.velocity[0] <= 0.0 && boundary.velocity[1] >= 8.0);
        assert!(boundary.position[0] <= 0.684 && boundary.position[1] >= 0.7);
        let settled = ramp.position(start + Duration::from_millis(40), 0.003);
        assert_eq!(settled.position, [0.7; 2]);
        assert_eq!(settled.velocity, [0.0; 2]);

        // DSTOP mid-move holds the axis anywhere it could be when the line
        // arrives, at zero speed, for every later move.
        ramp.freeze(start + Duration::from_millis(10), 0.005);
        let frozen = ramp.position(start + Duration::from_secs(5), 0.003);
        assert_eq!(frozen.velocity, [0.0; 2]);
        assert_eq!(frozen.previous_target, [frozen.position[0]; 2]);
        assert!(frozen.position[0] <= 0.5 + 0.2 * 7.0 / 25.0);
        assert!(frozen.position[1] >= 0.5 + 0.2 * 15.0 / 25.0);
        assert!(frozen.position[1] < 0.7);
    }
}
