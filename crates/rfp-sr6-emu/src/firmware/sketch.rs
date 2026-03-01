//! Port of the SR6 path of Tempest `examples/SR6_ESP32/SR6_ESP32.ino`
//! ("OSR_ESP32 - Beta1", revision `762a469ed0e5eed25d56c5ec5cb269c4ddeae8b1`,
//! MIT licence in `firmware.rs`) with `OSR2_MODE`, `BLUETOOTH` and `LUBE_V1`
//! false and 180-degree servos.
//!
//! Float and double arithmetic follows the C++ expression types, so the
//! kinematics round exactly like the original, NaN cases included.

use super::{
    arduino::{Ledc, Preferences, Serial, constrain, map},
    axis::Axis,
    tcode::TCode,
};

// The sketch's inverted OSR2_MODE test names an SR6 "OSR2 ESP32 Beta1".
pub const DEVICE_NAME: &str = "OSR2 ESP32 Beta1";

// Pin assignments
pub const LOWER_LEFT_SERVO_PIN: u8 = 15;
pub const UPPER_LEFT_SERVO_PIN: u8 = 2;
pub const LOWER_RIGHT_SERVO_PIN: u8 = 13;
pub const UPPER_RIGHT_SERVO_PIN: u8 = 12;
pub const LEFT_PITCH_SERVO_PIN: u8 = 4;
pub const RIGHT_PITCH_SERVO_PIN: u8 = 14;
pub const TWIST_SERVO_PIN: u8 = 27;
pub const VALVE_SERVO_PIN: u8 = 25;
pub const VIBE0_PIN: u8 = 18;
pub const VIBE1_PIN: u8 = 19;

// Arm servo zeros
const LOWER_LEFT_SERVO_ZERO: i32 = 1500;
const UPPER_LEFT_SERVO_ZERO: i32 = 1500;
const LOWER_RIGHT_SERVO_ZERO: i32 = 1500;
const UPPER_RIGHT_SERVO_ZERO: i32 = 1500;
const LEFT_PITCH_SERVO_ZERO: i32 = 1500;
const RIGHT_PITCH_SERVO_ZERO: i32 = 1500;
const TWIST_SERVO_ZERO: i32 = 1500;
const VALVE_SERVO_ZERO: i32 = 1500;

// Servo frequencies and pulse intervals (integer division, as in the macros)
const PITCH_SERVO_FREQ: u32 = 330;
const MAIN_SERVO_FREQ: u32 = 330;
const TWIST_SERVO_FREQ: u32 = 50;
const VALVE_SERVO_FREQ: u32 = 50;
const VIBE_PWM_FREQ: u32 = 8000;
const MAIN_SERVO_INT: i32 = 1_000_000 / MAIN_SERVO_FREQ as i32;
const PITCH_SERVO_INT: i32 = 1_000_000 / PITCH_SERVO_FREQ as i32;
const TWIST_SERVO_INT: i32 = 1_000_000 / TWIST_SERVO_FREQ as i32;
const VALVE_SERVO_INT: i32 = 1_000_000 / VALVE_SERVO_FREQ as i32;

// `ms_per_rad*(...)` expands to `114592/180*(...)`: integer 636 first.
const MS_PER_RAD: f64 = (114_592 / 180) as f64;

/// The sketch subtracts this five-digit literal, not π.
#[allow(
    clippy::approx_constant,
    reason = "the firmware uses this exact literal"
)]
const SKETCH_PI: f64 = 3.14159;

const VALVE_DEFAULT: u16 = 5000;
const VIBE_MIN: i32 = 63;
const VIBE_TIMEOUT: u32 = 2000;
const VIBE_PULSE: i32 = 5000;
const VIBE_P_TIME: u32 = 500;

/// The local `valveCmd` in loop() shadows the global and is read before it
/// is written. The emulator models that indeterminate value as 0.
const UNINITIALIZED_VALVE_CMD: i32 = 0;

/// Inverse-kinematics arccosine arguments outside [-1, 1].
#[derive(Clone, Debug, Default)]
pub struct AcosObservation {
    pub main_domain_this_loop: bool,
    pub pitch_domain_this_loop: bool,
    pub main_domain_calls: u64,
    pub pitch_domain_calls: u64,
    pub non_finite_results: u64,
}

impl AcosObservation {
    fn acos(&mut self, argument: f32, pitch: bool) -> f32 {
        if !(-1.0..=1.0).contains(&argument) {
            if pitch {
                self.pitch_domain_calls += 1;
                self.pitch_domain_this_loop = true;
            } else {
                self.main_domain_calls += 1;
                self.main_domain_this_loop = true;
            }
        }
        let result = argument.acos();
        if !result.is_finite() {
            self.non_finite_results += 1;
        }
        result
    }
}

/// C++ double-to-int conversion as the x86-64 host build performs it
/// (`cvttsd2si`): NaN and out-of-range values become `INT_MIN`.
fn to_int(value: f64) -> i32 {
    let truncated = value.trunc();
    if (-2_147_483_648.0..=2_147_483_647.0).contains(&truncated) {
        truncated as i32
    } else {
        i32::MIN
    }
}

/// The sketch: the interpreter, the UART, the LEDC outputs and the globals.
#[derive(Debug)]
pub struct Sr6 {
    pub tcode: TCode,
    pub serial: Serial,
    pub ledc: Ledc,
    pub acos: AcosObservation,
    x_lin: i32,
    y_lin: i32,
    z_lin: i32,
    x_rot: i32,
    y_rot: i32,
    z_rot: i32,
    vibe0: i32,
    vibe0_last: i32,
    vibe1: i32,
    vibe1_last: i32,
    vibe0_start: u32,
    vibe1_start: u32,
    valve_cmd: i32,
    suck_cmd: i32,
}

impl Sr6 {
    /// Static initialisation: the global objects exist before `setup()`.
    pub fn new(prefs: Preferences) -> Self {
        Self {
            tcode: TCode::new(DEVICE_NAME, prefs),
            serial: Serial::default(),
            ledc: Ledc::default(),
            acos: AcosObservation::default(),
            x_lin: 0,
            y_lin: 0,
            z_lin: 0,
            x_rot: 0,
            y_rot: 0,
            z_rot: 0,
            vibe0: 0,
            vibe0_last: 0,
            vibe1: 0,
            vibe1_last: 0,
            vibe0_start: 0,
            vibe1_start: 0,
            valve_cmd: 0,
            suck_cmd: 0,
        }
    }

    /// `setup()` at `millis()` = `now`.
    pub fn setup(&mut self, now: u32) {
        self.tcode.millis = now;
        self.tcode.string_input("D0\n");
        self.drain_tcode();
        self.tcode.string_input("D1\n");
        self.drain_tcode();

        // Unterminated, and sent before any axis is registered: the first
        // byte that ends a command later parses it together with that input.
        self.tcode.string_input("R2750");

        // The global Axis objects were constructed during static
        // initialisation, at millis() = 0.
        let axes = [
            ("L0", "Stroke", 5000),
            ("L1", "Surge", 5000),
            ("L2", "Sway", 5000),
            ("R0", "Twist", 5000),
            ("R1", "Roll", 5000),
            ("R2", "Pitch", 5000),
            ("V0", "Vibe 1", 0),
            ("V1", "Vibe 2", 0),
            ("A0", "Valve", 5000),
            ("A1", "Suck", VALVE_DEFAULT),
        ];
        for (channel, name, start) in axes {
            self.tcode.add_axis(channel, Axis::new(name, start, 0));
        }

        for pin in [
            LOWER_LEFT_SERVO_PIN,
            UPPER_LEFT_SERVO_PIN,
            LOWER_RIGHT_SERVO_PIN,
            UPPER_RIGHT_SERVO_PIN,
        ] {
            self.ledc.attach(pin, MAIN_SERVO_FREQ, 16);
        }
        self.ledc.attach(LEFT_PITCH_SERVO_PIN, PITCH_SERVO_FREQ, 16);
        self.ledc
            .attach(RIGHT_PITCH_SERVO_PIN, PITCH_SERVO_FREQ, 16);
        self.ledc.attach(TWIST_SERVO_PIN, TWIST_SERVO_FREQ, 16);
        self.ledc.attach(VALVE_SERVO_PIN, VALVE_SERVO_FREQ, 16);
        self.ledc.attach(VIBE0_PIN, VIBE_PWM_FREQ, 8);
        self.ledc.attach(VIBE1_PIN, VIBE_PWM_FREQ, 8);

        self.serial.println("Ready!");
    }

    fn drain_tcode(&mut self) {
        while self.tcode.available() > 0 {
            let byte = self.tcode.read() as u8;
            self.serial.write(byte);
        }
    }

    /// One `loop()` at `millis()` = `now`.
    pub fn run_loop(&mut self, now: u32) {
        self.tcode.millis = now;
        self.acos.main_domain_this_loop = false;
        self.acos.pitch_domain_this_loop = false;

        while self.serial.available() > 0 {
            let byte = self.serial.read() as u8;
            self.tcode.byte_input(byte);
        }
        self.drain_tcode();

        let tcode = &mut self.tcode;
        self.x_lin = i32::from(tcode.get_position("L0"));
        self.y_lin = i32::from(tcode.get_position("L1"));
        self.z_lin = i32::from(tcode.get_position("L2"));
        self.x_rot = i32::from(tcode.get_position("R0"));
        self.y_rot = i32::from(tcode.get_position("R1"));
        self.z_rot = i32::from(tcode.get_position("R2"));
        self.vibe0 = i32::from(tcode.get_position("V0"));
        self.vibe1 = i32::from(tcode.get_position("V1"));
        self.valve_cmd = i32::from(tcode.get_position("A0"));
        self.suck_cmd = i32::from(tcode.get_position("A1"));

        // The valve follows A1 when it was commanded more recently than A0.
        // This global is shadowed below and never reaches the servo.
        if tcode.get_last("A1") >= tcode.get_last("A0") {
            self.valve_cmd = if tcode.get_velocity("L0") < -5 {
                0
            } else {
                self.suck_cmd
            };
        }

        // SR6 kinematics
        let roll_cmd = map(self.y_rot, 0, 9999, -3000, 3000);
        let pitch_cmd = map(self.z_rot, 0, 9999, -2500, 2500);
        let fwd_cmd = map(self.y_lin, 0, 9999, -3000, 3000);
        let thrust_cmd = map(self.x_lin, 0, 9999, -6000, 6000);
        let side_cmd = map(self.z_lin, 0, 9999, -3000, 3000);
        let x = (16248 - fwd_cmd) as f32;
        let out1 = self.set_main_servo(x, (1500 + thrust_cmd + roll_cmd) as f32);
        let out2 = self.set_main_servo(x, (1500 - thrust_cmd - roll_cmd) as f32);
        let out5 = self.set_main_servo(x, (1500 - thrust_cmd + roll_cmd) as f32);
        let out6 = self.set_main_servo(x, (1500 + thrust_cmd - roll_cmd) as f32);
        let y = (4500 - thrust_cmd) as f32;
        let roll = 1.5 * f64::from(roll_cmd);
        let out3 = self.set_pitch_servo(
            x,
            y,
            (f64::from(side_cmd) - roll) as f32,
            (-pitch_cmd) as f32,
        );
        let out4 = self.set_pitch_servo(
            x,
            y,
            (f64::from(-side_cmd) + roll) as f32,
            (-pitch_cmd) as f32,
        );

        let main = |pulse: i32| map(pulse, 0, MAIN_SERVO_INT, 0, 65535);
        let pitch = |pulse: i32| map(pulse, 0, PITCH_SERVO_INT, 0, 65535);
        self.ledc.write(
            LOWER_LEFT_SERVO_PIN,
            main(LOWER_LEFT_SERVO_ZERO.wrapping_sub(out1)),
        );
        self.ledc.write(
            UPPER_LEFT_SERVO_PIN,
            main(UPPER_LEFT_SERVO_ZERO.wrapping_add(out2)),
        );
        // A NaN pitcher angle turns into INT_MIN. The compiled firmware folds
        // `constrain(ZERO - out, low, high)` into comparisons on `out`, so the
        // sum behaves as if it did not overflow: evaluate it in 64 bits.
        let pitch_limit = |pulse: i64, low: i32, high: i32| {
            constrain(pulse, i64::from(low), i64::from(high)) as i32
        };
        self.ledc.write(
            LEFT_PITCH_SERVO_PIN,
            pitch(pitch_limit(
                i64::from(LEFT_PITCH_SERVO_ZERO) - i64::from(out3),
                LEFT_PITCH_SERVO_ZERO - 600,
                LEFT_PITCH_SERVO_ZERO + 1000,
            )),
        );
        self.ledc.write(
            RIGHT_PITCH_SERVO_PIN,
            pitch(pitch_limit(
                i64::from(RIGHT_PITCH_SERVO_ZERO) + i64::from(out4),
                RIGHT_PITCH_SERVO_ZERO - 1000,
                RIGHT_PITCH_SERVO_ZERO + 600,
            )),
        );
        self.ledc.write(
            UPPER_RIGHT_SERVO_PIN,
            main(UPPER_RIGHT_SERVO_ZERO.wrapping_sub(out5)),
        );
        self.ledc.write(
            LOWER_RIGHT_SERVO_PIN,
            main(LOWER_RIGHT_SERVO_ZERO.wrapping_add(out6)),
        );

        // Twist and valve (REVERSE_TWIST_SERVO false, REVERSE_VALVE_SERVO true)
        let twist_cmd = map(self.x_rot, 0, 9999, 1000, -1000);
        let mut valve_cmd = map(UNINITIALIZED_VALVE_CMD, 0, 9999, -500, 500);
        valve_cmd = constrain(valve_cmd, -500, 500);
        valve_cmd = -valve_cmd;
        self.ledc.write(
            TWIST_SERVO_PIN,
            map(TWIST_SERVO_ZERO + twist_cmd, 0, TWIST_SERVO_INT, 0, 65535),
        );
        self.ledc.write(
            VALVE_SERVO_PIN,
            map(VALVE_SERVO_ZERO + valve_cmd, 0, VALVE_SERVO_INT, 0, 65535),
        );

        set_vibe(
            &mut self.ledc,
            VIBE0_PIN,
            self.vibe0,
            &mut self.vibe0_last,
            &mut self.vibe0_start,
            now,
        );
        set_vibe(
            &mut self.ledc,
            VIBE1_PIN,
            self.vibe1,
            &mut self.vibe1_last,
            &mut self.vibe1_start,
            now,
        );

        // Vibration timeouts feed the same parser as the serial input.
        if now.wrapping_sub(self.tcode.get_last("V0")) > VIBE_TIMEOUT {
            self.tcode.string_input("V00I500\n");
        }
        if now.wrapping_sub(self.tcode.get_last("V1")) > VIBE_TIMEOUT {
            self.tcode.string_input("V10I500\n");
        }
    }

    /// Main arm servo angle; inputs are receiver pivot coordinates in 1/100 mm.
    fn set_main_servo(&mut self, x: f32, y: f32) -> i32 {
        let x = x / 100.0;
        let y = y / 100.0;
        let gamma = x.atan2(y);
        let csq = x * x + y * y;
        let c = csq.sqrt();
        let beta = self.acos.acos((csq - 28125.0) / (100.0 * c), false);
        to_int(MS_PER_RAD * (f64::from(gamma + beta) - SKETCH_PI))
    }

    /// Pitcher servo angle; coordinates in 1/100 mm, pitch in 1/100 degree.
    fn set_pitch_servo(&mut self, x: f32, y: f32, z: f32, pitch: f32) -> i32 {
        let pitch = (f64::from(pitch) * 0.0001745) as f32;
        let x = (f64::from(x) + 5500.0 * (0.2618 + f64::from(pitch)).sin()) as f32;
        let y = (f64::from(y) - 5500.0 * (0.2618 + f64::from(pitch)).cos()) as f32;
        let x = x / 100.0;
        let y = y / 100.0;
        let z = z / 100.0;
        let bsq = 36250.0 - (75.0 + z) * (75.0 + z);
        let gamma = x.atan2(y);
        let csq = x * x + y * y;
        let c = csq.sqrt();
        let beta = self.acos.acos((csq + 5625.0 - bsq) / (150.0 * c), true);
        to_int(MS_PER_RAD * (f64::from(gamma + beta) - SKETCH_PI))
    }
}

/// Vibration output with a start pulse that avoids stalled motors.
fn set_vibe(ledc: &mut Ledc, pin: u8, mut level: i32, last: &mut i32, start: &mut u32, now: u32) {
    if level != 0 {
        if *last == 0 {
            *start = now;
        }
        if now.wrapping_sub(*start) < VIBE_P_TIME && level < VIBE_PULSE {
            level = VIBE_PULSE;
        }
    }
    *last = level;
    if level > 0 && level <= 9999 {
        ledc.write(pin, map(level, 1, 9999, VIBE_MIN, 255));
    } else {
        ledc.write(pin, 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drain(sketch: &mut Sr6) -> String {
        String::from_utf8_lossy(&std::mem::take(&mut sketch.serial.tx)).into_owned()
    }

    #[test]
    fn boot_banner_and_the_swallowed_first_line() {
        let mut sketch = Sr6::new(Preferences::default());
        sketch.setup(0);
        assert_eq!(
            drain(&mut sketch),
            "OSR2 ESP32 Beta1\r\nTCode v0.4\r\nReady!\r\n"
        );
        sketch.serial.rx.extend(b"D1\n");
        sketch.run_loop(1000);
        assert_eq!(drain(&mut sketch), "");
        sketch.run_loop(1100);
        assert_eq!(sketch.tcode.get_position("R2"), 7500);
        sketch.serial.rx.extend(b"D1\n");
        sketch.run_loop(1101);
        assert_eq!(drain(&mut sketch), "TCode v0.4\r\n");
    }

    #[test]
    fn neutral_pose_servo_pulses() {
        let mut sketch = Sr6::new(Preferences::default());
        sketch.setup(0);
        sketch.run_loop(1);
        let pulse =
            |pin: u8| (sketch.ledc.channels[usize::from(pin)].pulse_us() * 100.0).round() / 100.0;
        assert_eq!(pulse(LOWER_LEFT_SERVO_PIN), 1500.12);
        assert_eq!(pulse(LEFT_PITCH_SERVO_PIN), 1623.12);
        assert_eq!(pulse(RIGHT_PITCH_SERVO_PIN), 1377.08);
        assert_eq!(pulse(VALVE_SERVO_PIN), 1999.82);
    }
}
