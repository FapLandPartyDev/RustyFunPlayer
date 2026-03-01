//! Port of Tempest `Axis.h`/`Axis.cpp` (TCode v0.4.3 axis, revision
//! `762a469ed0e5eed25d56c5ec5cb269c4ddeae8b1`, MIT licence in `firmware.rs`).
//!
//! One TCode axis: buffered commands, live-mode extrapolation and Q16.16
//! cubic Hermite motion. Times are ESP32 `unsigned long` milliseconds (`u32`)
//! and every method takes the current `millis()` value.

use super::arduino::map;

pub const DECEL_CYCLE_TIME: u32 = 1000;
pub const LIVE_TRIGGER: u32 = 50;
pub const SHORT_MOVE_INTERVAL: u32 = 100;
pub const MIN_SHORT_INTERVAL: u32 = 5;
pub const MEAN_INTERVAL_STEPS: u32 = 5;
pub const LIVE_CONVERGE_STEPS: u16 = 10;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InputType {
    /// No timing parameter: use the default interval or live mode.
    #[default]
    Short,
    /// Average speed in position units per 100 ms.
    Speed,
    /// Duration in milliseconds.
    Interval,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MoveStyle {
    /// Linear, constant velocity.
    #[default]
    Ramped,
    /// Quadratic start from rest.
    EaseIn,
    /// Quadratic soft landing.
    EaseOut,
    /// Cubic smoothstep, rest to rest.
    EaseBoth,
    /// Hermite cubic from the current velocity to the supplied arrival velocity.
    Gradient,
}

#[derive(Clone, Debug)]
pub struct Axis {
    name: &'static str,

    // Buffered parameters, loaded before being executed. Static storage
    // zero-initialises the ones the constructor leaves out.
    buffer_target_pos: u16,
    buffer_input_type: InputType,
    buffer_extended_param: i32,
    buffer_move_style: MoveStyle,
    buffer_gradient: i32,
    buffer_set: bool,

    // Current movement
    start_time: u32,
    duration: u32,
    start_pos: u16,
    end_pos: u16,
    grad_mode: bool,

    // Live motion
    last_short_time: u32,
    last_short_pos: u16,
    mean_live_interval: u32,
    live_coverge_steps: u16,
    live_mode: bool,

    // Q16.16 polynomial coefficients
    coeff_a: i64,
    coeff_b: i64,
    coeff_c: i64,
    coeff_d: i64,
}

impl Axis {
    /// `Axis(nameIn, startPosIn)`, constructed at `millis()` = `now`.
    pub fn new(name: &'static str, start_pos: u16, now: u32) -> Self {
        Self {
            name,
            buffer_target_pos: 0,
            buffer_input_type: InputType::Short,
            buffer_extended_param: 0,
            buffer_move_style: MoveStyle::Ramped,
            buffer_gradient: 0,
            buffer_set: false,
            start_time: now,
            duration: 0,
            start_pos,
            end_pos: start_pos,
            grad_mode: false,
            last_short_time: 0,
            last_short_pos: start_pos,
            mean_live_interval: SHORT_MOVE_INTERVAL,
            live_coverge_steps: 1,
            live_mode: false,
            coeff_a: 0,
            coeff_b: 0,
            coeff_c: 0,
            coeff_d: i64::from(start_pos) << 16,
        }
    }

    pub fn name(&self) -> &'static str {
        self.name
    }

    /// Current position; applies the timeout follow-up once a move has ended.
    pub fn get_position(&mut self, now: u32) -> u16 {
        if now.wrapping_sub(self.start_time) > self.duration && self.duration != 0 {
            self.set_timeout();
        }
        self.get_position_from_curve(now.wrapping_sub(self.start_time))
    }

    /// Current velocity in position units per `per_interval` ms (default 100).
    pub fn get_velocity(&mut self, now: u32, per_interval: i32) -> i32 {
        if now.wrapping_sub(self.start_time) > self.duration && self.duration != 0 {
            self.set_timeout();
        }
        self.get_velocity_from_curve(now.wrapping_sub(self.start_time), per_interval)
    }

    /// Time of the last received command (`startTime`).
    pub fn get_last(&self) -> u32 {
        self.start_time
    }

    pub fn prep_axis(
        &mut self,
        target_pos: u16,
        input_type: InputType,
        extended_param: u32,
        style: MoveStyle,
        gradient: i32,
    ) {
        self.buffer_target_pos = target_pos;
        self.buffer_input_type = input_type;
        // uint32_t parameter stored in the int32_t buffer field
        self.buffer_extended_param = extended_param as i32;
        self.buffer_move_style = style;
        self.buffer_gradient = gradient;
        self.buffer_set = true;
    }

    /// Load and execute the buffered command. Returns true if it was consumed
    /// or deliberately held; an ignored short command stays buffered.
    pub fn set_axis(&mut self, now: u32) -> bool {
        if !self.buffer_set {
            return false;
        }
        let start_pos_in = self.get_position(now);
        let mut duration_in: u32 = 0;
        match self.buffer_input_type {
            InputType::Short => {
                if !self.short_cmd(now, &mut duration_in) {
                    return true; // live mode does not execute some commands directly
                }
            }
            InputType::Speed => {
                self.live_mode = false;
                // int difference, then the "S" unit conversion in uint32_t
                duration_in = i32::from(start_pos_in).abs_diff(i32::from(self.buffer_target_pos));
                duration_in = duration_in.wrapping_mul(100);
                duration_in /= self.buffer_extended_param as u32;
            }
            InputType::Interval => {
                self.live_mode = false;
                duration_in = self.buffer_extended_param as u32;
            }
        }

        self.grad_mode = false;
        let target = self.buffer_target_pos;
        match self.buffer_move_style {
            MoveStyle::Ramped => self.set_motion(duration_in, start_pos_in, target, false, false),
            MoveStyle::EaseIn => self.set_motion(duration_in, start_pos_in, target, true, false),
            MoveStyle::EaseOut => self.set_motion(duration_in, start_pos_in, target, false, true),
            MoveStyle::EaseBoth => self.set_motion(duration_in, start_pos_in, target, true, true),
            MoveStyle::Gradient => {
                self.grad_mode = true;
                let velocity = self.get_velocity(now, 100);
                self.set_cubic(
                    duration_in,
                    start_pos_in,
                    target,
                    velocity,
                    self.buffer_gradient,
                );
            }
        }

        self.buffer_set = false;
        self.start_time = now;
        true
    }

    /// Jump to `pos` immediately.
    pub fn set_pos(&mut self, pos: u16) {
        self.set_motion(0, pos.min(10000), pos.min(10000), false, false);
    }

    /// Halt where the axis is now.
    pub fn stop(&mut self, now: u32) {
        let pos = self.get_position(now);
        self.set_motion(0, pos, pos, false, false);
    }

    /// Short command handler. Returns false when the command must not move the axis.
    fn short_cmd(&mut self, now: u32, duration_in: &mut u32) -> bool {
        let mut use_point = true;
        let last_interval = now.wrapping_sub(self.last_short_time);
        if last_interval < MIN_SHORT_INTERVAL {
            return false;
        } else if last_interval < LIVE_TRIGGER {
            self.live_mode = true;
            self.mean_live_interval = self
                .mean_live_interval
                .wrapping_mul(MEAN_INTERVAL_STEPS - 1)
                .wrapping_add(last_interval);
            self.mean_live_interval /= MEAN_INTERVAL_STEPS;
            self.buffer_move_style = MoveStyle::Ramped;
            *duration_in = self.mean_live_interval + self.mean_live_interval / 4;
            if self.live_coverge_steps > 1 {
                let steps = u32::from(self.live_coverge_steps);
                // Arguments convert to the 32-bit `long` parameters of map().
                let mut projected = map(
                    steps.wrapping_mul(*duration_in) as i32,
                    0,
                    *duration_in as i32,
                    i32::from(self.last_short_pos),
                    i32::from(self.buffer_target_pos),
                );
                projected = map(
                    *duration_in as i32,
                    0,
                    steps.wrapping_mul(*duration_in) as i32,
                    i32::from(self.last_short_pos),
                    projected,
                );
                self.buffer_target_pos = projected.clamp(0, 10000) as u16;
                self.live_coverge_steps -= 1;
            }
        } else if self.live_mode {
            self.live_coverge_steps = LIVE_CONVERGE_STEPS;
            use_point = false;
        } else {
            *duration_in = SHORT_MOVE_INTERVAL;
            self.buffer_move_style = MoveStyle::Ramped;
        }
        self.last_short_time = now;
        self.last_short_pos = self.buffer_target_pos;
        use_point
    }

    /// Cubic Hermite coefficients from positions and gradients (units per 100 ms).
    fn set_cubic(
        &mut self,
        duration_in: u32,
        start_pos_in: u16,
        end_pos_in: u16,
        start_gradient: i32,
        end_gradient: i32,
    ) {
        self.duration = duration_in;
        self.start_pos = start_pos_in;
        self.end_pos = end_pos_in;
        self.grad_mode = true;

        if self.duration == 0 {
            self.end_pos = self.start_pos;
            self.coeff_a = 0;
            self.coeff_b = 0;
            self.coeff_c = 0;
            self.coeff_d = i64::from(self.start_pos) << 16;
            return;
        }

        let p0 = i64::from(self.start_pos) << 16;
        let p1 = i64::from(self.end_pos) << 16;
        let duration = i64::from(self.duration);
        let m0 = i64::from(start_gradient)
            .wrapping_mul(duration)
            .wrapping_mul(65536)
            / 100;
        let m1 = i64::from(end_gradient)
            .wrapping_mul(duration)
            .wrapping_mul(65536)
            / 100;

        self.coeff_a = (2 * p0 - 2 * p1).wrapping_add(m0).wrapping_add(m1);
        self.coeff_b = (-3 * p0 + 3 * p1)
            .wrapping_sub(m0.wrapping_mul(2))
            .wrapping_sub(m1);
        self.coeff_c = m0;
        self.coeff_d = p0;
    }

    /// Linear or eased motion, expressed through `set_cubic`.
    fn set_motion(
        &mut self,
        duration_in: u32,
        start_pos_in: u16,
        end_pos_in: u16,
        ease_in: bool,
        ease_out: bool,
    ) {
        self.duration = duration_in;
        self.start_pos = start_pos_in;
        self.end_pos = end_pos_in;

        // The zero-duration return skips the gradMode reset at the end.
        if self.duration == 0 {
            self.end_pos = self.start_pos;
            self.coeff_a = 0;
            self.coeff_b = 0;
            self.coeff_c = 0;
            self.coeff_d = i64::from(self.start_pos) << 16;
            return;
        }

        let p0 = i64::from(self.start_pos) << 16;
        let p1 = i64::from(self.end_pos) << 16;

        if !ease_in && !ease_out {
            self.coeff_a = 0;
            self.coeff_b = 0;
            self.coeff_c = p1 - p0;
            self.coeff_d = p0;
        } else {
            let mut start_grad: i32 = 0;
            let mut end_grad: i32 = 0;
            let delta_pos = i64::from(self.end_pos) - i64::from(self.start_pos);
            // (deltaPos * 200LL) / (int32_t)duration, stored in an int32_t
            let doubled_mean = || (delta_pos * 200 / i64::from(self.duration as i32)) as i32;
            if ease_in && !ease_out {
                end_grad = doubled_mean();
            } else if !ease_in && ease_out {
                start_grad = doubled_mean();
            }
            self.set_cubic(duration_in, start_pos_in, end_pos_in, start_grad, end_grad);
        }

        self.grad_mode = false;
    }

    /// Cubic settle-to-rest that rebounds to `current_pos`, shortened so its
    /// peak just reaches the limit in the direction of travel.
    fn set_decel_stop(&mut self, current_pos: u16, current_vel: i32, max_duration: u32) {
        if max_duration == 0 || current_vel == 0 || current_pos >= 10000 || current_pos == 0 {
            self.set_motion(0, current_pos, current_pos, false, false);
            return;
        }
        let limit: i64 = if current_vel > 0 { 10000 } else { 0 };
        let p0 = i64::from(current_pos) << 16;
        let delta = (limit << 16) - p0;
        let m0_needed = delta * 27 / 4;
        let abs_vel = i64::from(current_vel); // not made absolute upstream
        let duration_needed = (m0_needed * 100) / (abs_vel * 65536);
        let actual_duration = if duration_needed > 0 && duration_needed < i64::from(max_duration) {
            duration_needed as u32
        } else {
            max_duration
        };
        self.set_cubic(actual_duration, current_pos, current_pos, current_vel, 0);
    }

    /// Follow-up once a move times out: decelerate gradient and live moves, stop others.
    fn set_timeout(&mut self) {
        self.start_time = self.start_time.wrapping_add(self.duration);
        if self.grad_mode || self.live_mode {
            let velocity = self.get_velocity_from_curve(self.duration, 100);
            self.set_decel_stop(self.end_pos, velocity, DECEL_CYCLE_TIME);
        } else {
            self.live_mode = false;
            self.set_motion(0, self.end_pos, self.end_pos, false, false);
        }
    }

    fn get_position_from_curve(&self, elapsed: u32) -> u16 {
        if elapsed >= self.duration {
            return self.end_pos;
        }
        if elapsed == 0 {
            return self.start_pos;
        }
        let tau = (u64::from(elapsed) << 16) / u64::from(self.duration);
        let tau2 = (tau * tau) >> 16;
        let tau3 = (tau2 * tau) >> 16;
        let pos_fp = (self.coeff_a.wrapping_mul(tau3 as i64) >> 16)
            .wrapping_add(self.coeff_b.wrapping_mul(tau2 as i64) >> 16)
            .wrapping_add(self.coeff_c.wrapping_mul(tau as i64) >> 16)
            .wrapping_add(self.coeff_d);
        let pos = (pos_fp.wrapping_add(1 << 15) >> 16) as i32;
        pos.clamp(0, 10000) as u16
    }

    fn get_velocity_from_curve(&self, elapsed: u32, per_interval: i32) -> i32 {
        let elapsed = elapsed.min(self.duration);
        if self.duration == 0 {
            return 0;
        }
        let per_interval = per_interval.clamp(1, 100_000);
        let tau = (u64::from(elapsed) << 16) / u64::from(self.duration);
        let tau2 = (tau * tau) >> 16;
        let dpdtau_fp = (3i64.wrapping_mul(self.coeff_a).wrapping_mul(tau2 as i64) >> 16)
            .wrapping_add(2i64.wrapping_mul(self.coeff_b).wrapping_mul(tau as i64) >> 16)
            .wrapping_add(self.coeff_c);
        let numerator = dpdtau_fp.wrapping_mul(i64::from(per_interval));
        let denominator = i64::from(self.duration) << 16;
        (numerator / denominator) as i32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ease_both_is_rest_to_rest() {
        let mut axis = Axis::new("Stroke", 5000, 0);
        axis.prep_axis(9999, InputType::Interval, 500, MoveStyle::EaseBoth, 0);
        assert!(axis.set_axis(1000));
        assert_eq!(axis.get_velocity(1000, 100), 0);
        assert_eq!(axis.get_position(1500), 9999);
        let peak = (1000..1500).map(|t| axis.get_velocity(t, 100)).max();
        assert!(peak.is_some_and(|peak| (1470..=1530).contains(&peak)));
    }

    #[test]
    fn gradient_arrives_at_the_requested_velocity_then_rebounds() {
        let mut axis = Axis::new("Stroke", 5000, 0);
        axis.prep_axis(9000, InputType::Interval, 400, MoveStyle::Gradient, -500);
        axis.set_axis(1000);
        assert_eq!(axis.get_velocity(1400, 100), -500);
        let dip = (1401..2400).map(|t| axis.get_position(t)).min();
        assert!(dip.is_some_and(|dip| (8200..=8320).contains(&dip)));
        assert_eq!(axis.get_position(2401), 9000);
    }
}
