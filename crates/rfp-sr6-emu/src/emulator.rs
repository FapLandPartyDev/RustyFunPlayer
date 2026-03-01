//! The live loop: transports in, firmware `loop()`, replies out, samples and report.
//!
//! The host calls the sketch's `setup()` once, then `loop()` at least every
//! `--loop-period-us` microseconds and whenever input arrives. `millis()`
//! follows a monotonic clock and is latched once per loop. If the host was not
//! scheduled for a while, it replays one `loop()` per missed millisecond, so
//! all six motion axes get a sample every millisecond.

use std::{
    collections::{BTreeMap, HashMap, VecDeque},
    fs::{self, File},
    io::{self, BufWriter, Write},
    time::Instant,
};

use rustix::event::Timespec;

use crate::{
    firmware::{
        TEMPEST_REVISION,
        arduino::Preferences,
        sketch::{self, Sr6},
    },
    grammar::{KIND_NAMES, Tally},
    options::{AXES, Options},
    report::{json_bytes, json_counts, json_optional, json_string},
    transport::{Hub, Source},
};

/// Every channel the SR6 sketch registers (OSR2_MODE and LUBE_V1 false).
pub const REGISTERED: [&str; 10] = ["L0", "L1", "L2", "R0", "R1", "R2", "V0", "V1", "A0", "A1"];

/// Sketch servo pins, in report and CSV order.
pub const SERVOS: [(u8, &str); 8] = [
    (sketch::LOWER_LEFT_SERVO_PIN, "lower_left"),
    (sketch::UPPER_LEFT_SERVO_PIN, "upper_left"),
    (sketch::LOWER_RIGHT_SERVO_PIN, "lower_right"),
    (sketch::UPPER_RIGHT_SERVO_PIN, "upper_right"),
    (sketch::LEFT_PITCH_SERVO_PIN, "left_pitch"),
    (sketch::RIGHT_PITCH_SERVO_PIN, "right_pitch"),
    (sketch::TWIST_SERVO_PIN, "twist"),
    (sketch::VALVE_SERVO_PIN, "valve"),
];

/// 180-degree servos: the sketch's 636 µs/rad gives ±1000 µs around 1500 µs.
const PULSE_MIN_US: f64 = 500.0;
const PULSE_MAX_US: f64 = 2500.0;
/// Longest logged line. The firmware parser caps its own buffer, so this only
/// bounds the log of a peer that never sends a line end.
const LOGGED_LINE_LIMIT: usize = 4096;

/// One received byte waiting to reach the firmware's Serial buffer.
#[derive(Clone, Copy, Debug)]
struct PendingByte {
    byte: u8,
    source: u64,
    release_us: i64,
}

#[derive(Clone, Copy, Debug)]
struct AxisStats {
    minimum: i32,
    maximum: i32,
    max_abs_velocity: i64,
    below_minimum: u64,
    above_maximum: u64,
    over_velocity: u64,
}

impl Default for AxisStats {
    fn default() -> Self {
        Self {
            minimum: i32::MAX,
            maximum: i32::MIN,
            max_abs_velocity: 0,
            below_minimum: 0,
            above_maximum: 0,
            over_velocity: 0,
        }
    }
}

#[derive(Debug)]
pub struct Emulator {
    options: Options,
    hub: Hub,
    sketch: Sr6,
    boot: Instant,
    boot_output: Vec<u8>,

    pending: VecDeque<PendingByte>,
    uart_free_us: i64,
    last_source: u64,
    partial_lines: HashMap<u64, Vec<u8>>,
    last_terminator: HashMap<u64, u8>,
    tx_line: Vec<u8>,

    wire: Option<BufWriter<File>>,
    samples: Option<BufWriter<File>>,

    tally: Tally,
    first_command_ms: Option<u64>,
    last_command_ms: Option<u64>,
    loops: u64,
    sample_count: u64,
    catch_up_ms: u64,
    last_loop_us: Option<i64>,
    max_loop_gap_us: i64,
    last_sample_ms: Option<u32>,
    axes: [AxisStats; 6],
    last_velocity: [i32; 6],
    dstop_replies: u64,
    dstop_freezes: u64,
    main_domain_loops: u64,
    pitch_domain_loops: u64,
    servo_out_of_range: [u64; 8],
    first_kinematic_violation_ms: Option<u64>,
    first_limit_violation_ms: Option<u64>,
    vibe_timeout_splices: u64,
    unrouted_reply_bytes: u64,
    replies: BTreeMap<String, u64>,
}

impl Emulator {
    /// Boot the firmware and open outputs and transports.
    pub fn start(options: Options) -> io::Result<Self> {
        let boot = Instant::now();
        let preferences = match &options.preferences {
            Some(file) => Preferences::with_file(file.clone())?,
            None => Preferences::default(),
        };
        let mut sketch = Sr6::new(preferences);
        sketch.setup(elapsed_ms(boot));
        let boot_output = std::mem::take(&mut sketch.serial.tx);
        if options.flush_boot_line {
            sketch.serial.rx.push_back(b'\n');
        }
        if let Some(initial) = options.initial {
            for (axis, position) in AXES.iter().zip(initial) {
                if let Some(axis) = sketch.tcode.get_axis(axis) {
                    axis.set_pos(position);
                }
            }
        }

        let mut emulator = Self {
            hub: Hub::new(),
            sketch,
            boot,
            boot_output,
            pending: VecDeque::new(),
            uart_free_us: 0,
            last_source: 0,
            partial_lines: HashMap::new(),
            last_terminator: HashMap::new(),
            tx_line: Vec::new(),
            wire: None,
            samples: None,
            tally: Tally::default(),
            first_command_ms: None,
            last_command_ms: None,
            loops: 0,
            sample_count: 0,
            catch_up_ms: 0,
            last_loop_us: None,
            max_loop_gap_us: 0,
            last_sample_ms: None,
            axes: [AxisStats::default(); 6],
            last_velocity: [0; 6],
            dstop_replies: 0,
            dstop_freezes: 0,
            main_domain_loops: 0,
            pitch_domain_loops: 0,
            servo_out_of_range: [0; 8],
            first_kinematic_violation_ms: None,
            first_limit_violation_ms: None,
            vibe_timeout_splices: 0,
            unrouted_reply_bytes: 0,
            replies: BTreeMap::new(),
            options,
        };
        emulator.open_outputs()?;
        let options = &emulator.options;
        if let Some(link) = &options.pty {
            emulator.hub.open_pty(link)?;
        }
        if let Some(endpoint) = &options.tcp {
            emulator.hub.listen_tcp(endpoint)?;
        }
        if let Some(endpoint) = &options.udp {
            emulator.hub.listen_udp(endpoint)?;
        }
        if let Some(endpoint) = &options.ws {
            emulator.hub.listen_ws(endpoint)?;
        }
        if let Some(path) = &options.unix {
            emulator.hub.listen_unix(path)?;
        }
        Ok(emulator)
    }

    /// The JSON line announcing the boot banner and bound endpoints.
    pub fn ready_line(&self) -> String {
        format!(
            "{{\"event\":\"ready\",\"pid\":{},\"boot\":{},{}}}",
            std::process::id(),
            json_bytes(&self.boot_output),
            self.hub.describe()
        )
    }

    /// The kind and bound port of each network transport.
    pub fn ports(&self) -> Vec<(crate::transport::Kind, u16)> {
        self.hub.ports()
    }

    /// Run until `stop` returns true or the duration ends, then write the report.
    pub fn run(&mut self, stop: &mut dyn FnMut() -> bool) -> io::Result<()> {
        while !stop() {
            let now_us = self.elapsed_us();
            if self
                .options
                .duration
                .is_some_and(|duration| now_us as f64 >= duration * 1e6)
            {
                break;
            }
            // Wake for the next millisecond boundary or the loop period, whichever is first.
            let until_tick = 1000 - now_us % 1000;
            let wait_us = until_tick.min(self.options.loop_period_us);
            let timeout = Timespec {
                tv_sec: 0,
                tv_nsec: wait_us * 1000,
            };
            let mut received = Vec::new();
            self.hub.poll(&timeout, &mut |source, bytes| {
                received.push((source.clone(), bytes.to_vec()));
            });
            for (source, bytes) in received {
                self.on_receive(&source, &bytes);
            }
            self.iterate();
        }
        self.finish()
    }

    fn elapsed_us(&self) -> i64 {
        self.boot.elapsed().as_micros() as i64
    }

    fn open_outputs(&mut self) -> io::Result<()> {
        if let Some(path) = &self.options.wire {
            self.wire = Some(BufWriter::new(File::create(path)?));
        }
        if let Some(path) = &self.options.samples {
            let mut samples = BufWriter::with_capacity(1 << 20, File::create(path)?);
            write!(samples, "ms")?;
            for axis in AXES {
                write!(samples, ",{axis},{axis}_vel")?;
            }
            for (_, name) in SERVOS {
                write!(samples, ",{name}_us")?;
            }
            writeln!(samples)?;
            self.samples = Some(samples);
        }
        Ok(())
    }

    /// Bytes from a transport: queue them for the firmware and log complete lines.
    fn on_receive(&mut self, source: &Source, bytes: &[u8]) {
        let now_us = self.elapsed_us();
        let paced = self.options.baud > 0 && source.kind == crate::transport::Kind::Pty;
        for &byte in bytes {
            let mut release_us = now_us;
            if paced {
                // 8N1: ten bit times per byte.
                self.uart_free_us =
                    self.uart_free_us.max(now_us) + 10_000_000 / i64::from(self.options.baud);
                release_us = self.uart_free_us;
            }
            self.pending.push_back(PendingByte {
                byte,
                source: source.id,
                release_us,
            });
        }

        let mut partial = self.partial_lines.remove(&source.id).unwrap_or_default();
        for &byte in bytes {
            if byte != b'\n' && byte != b'\r' {
                if partial.len() < LOGGED_LINE_LIMIT {
                    partial.push(byte);
                }
                continue;
            }
            let previous = self.last_terminator.insert(source.id, byte);
            // "\r\n" ends one line, not two.
            if partial.is_empty() && byte == b'\n' && previous == Some(b'\r') {
                continue;
            }
            self.on_line(source, &partial);
            partial.clear();
        }
        if bytes
            .last()
            .is_some_and(|&byte| byte != b'\n' && byte != b'\r')
        {
            self.last_terminator.insert(source.id, 0);
        }
        self.partial_lines.insert(source.id, partial);
    }

    fn on_line(&mut self, source: &Source, line: &[u8]) {
        let now_us = self.elapsed_us();
        let ms = (now_us / 1000) as u64;
        self.tally.add_line(line, &REGISTERED);
        if line.iter().any(|&byte| byte != b' ') {
            self.first_command_ms.get_or_insert(ms);
            self.last_command_ms = Some(ms);
        }
        if let Some(wire) = &mut self.wire {
            let mut data = line.to_vec();
            data.push(b'\n');
            let _ = writeln!(
                wire,
                "{{\"time\":{:.6},\"ms\":{ms},\"transport\":{},\"peer\":{},\"data\":{}}}",
                now_us as f64 / 1e6,
                json_string(source.kind.name()),
                json_string(&source.peer),
                json_bytes(&data)
            );
            let _ = wire.flush();
        }
        if self.options.verbose {
            eprintln!(
                "{ms} rx {} {}",
                source.kind.name(),
                String::from_utf8_lossy(line)
            );
        }
    }

    /// Run the firmware up to the current millisecond, replaying missed ones first.
    fn iterate(&mut self) {
        let now_us = self.elapsed_us();
        let now_ms = (now_us / 1000) as u32;
        if let Some(last) = self.last_sample_ms
            && now_ms > last + 1
        {
            for ms in last + 1..now_ms {
                self.run_loop(ms, now_us.min(i64::from(ms + 1) * 1000 - 1));
                self.catch_up_ms += 1;
            }
        }
        self.run_loop(now_ms, now_us);
        if let Some(last) = self.last_loop_us {
            self.max_loop_gap_us = self.max_loop_gap_us.max(now_us - last);
        }
        self.last_loop_us = Some(now_us);
    }

    /// One firmware `loop()` at `ms`, fed with input released by `release_us`,
    /// plus reply routing, kinematics checks and the millisecond's sample.
    fn run_loop(&mut self, ms: u32, release_us: i64) {
        while let Some(pending) = self.pending.front().copied() {
            if pending.release_us > release_us {
                break;
            }
            self.sketch.serial.rx.push_back(pending.byte);
            self.last_source = pending.source;
            self.pending.pop_front();
        }

        // Predict the sketch's vibration timeout, which feeds "V00I500\n" into
        // the same parser buffer as serial input. getPosition applies the same
        // setTimeout the sketch's own call does at this latched time.
        let tcode = &mut self.sketch.tcode;
        tcode.millis = ms;
        tcode.get_position("V0");
        tcode.get_position("V1");
        let vibe_timeout = ms.wrapping_sub(tcode.get_last("V0")) > 2000
            || ms.wrapping_sub(tcode.get_last("V1")) > 2000;

        self.sketch.run_loop(ms);
        self.loops += 1;
        if vibe_timeout && self.sketch.serial.pending_line > 0 {
            self.vibe_timeout_splices += 1;
        }

        self.route_replies(ms);
        self.check_kinematics(ms);
        if self.last_sample_ms != Some(ms) {
            self.sample(ms);
            self.last_sample_ms = Some(ms);
        }
    }

    fn route_replies(&mut self, ms: u32) {
        let bytes = std::mem::take(&mut self.sketch.serial.tx);
        if bytes.is_empty() {
            return;
        }
        for &byte in &bytes {
            if byte == b'\n' {
                if self.tx_line.last() == Some(&b'\r') {
                    self.tx_line.pop();
                }
                let line = std::mem::take(&mut self.tx_line);
                self.on_reply(&line);
            } else {
                self.tx_line.push(byte);
            }
        }
        if self.last_source == 0 || !self.hub.send(self.last_source, &bytes) {
            self.unrouted_reply_bytes += bytes.len() as u64;
        }
        if self.options.verbose {
            eprintln!("{ms} tx {}", json_bytes(&bytes));
        }
    }

    fn on_reply(&mut self, line: &[u8]) {
        let first = line.split(|&byte| byte == b' ').next().unwrap_or_default();
        *self
            .replies
            .entry(String::from_utf8_lossy(first).into_owned())
            .or_default() += 1;
        if line != b"STOP" {
            return;
        }
        self.dstop_replies += 1;
        if self.last_velocity.iter().any(|&velocity| velocity != 0) {
            self.dstop_freezes += 1;
        }
    }

    fn check_kinematics(&mut self, ms: u32) {
        let mut violation = false;
        if self.sketch.acos.main_domain_this_loop {
            self.main_domain_loops += 1;
            violation = true;
        }
        if self.sketch.acos.pitch_domain_this_loop {
            self.pitch_domain_loops += 1;
            violation = true;
        }
        for (count, (pin, _)) in self.servo_out_of_range.iter_mut().zip(SERVOS) {
            let channel = &self.sketch.ledc.channels[usize::from(pin)];
            if !channel.written {
                continue;
            }
            let pulse = channel.pulse_us();
            if channel.duty_overflow() || !(PULSE_MIN_US..=PULSE_MAX_US).contains(&pulse) {
                *count += 1;
                violation = true;
            }
        }
        if violation {
            self.first_kinematic_violation_ms
                .get_or_insert(u64::from(ms));
        }
    }

    fn sample(&mut self, ms: u32) {
        self.sample_count += 1;
        let mut row = ms.to_string();
        for (index, axis) in AXES.iter().enumerate() {
            let position = i32::from(self.sketch.tcode.get_position(axis));
            let velocity = self.sketch.tcode.get_velocity(axis);
            self.last_velocity[index] = velocity;
            let stats = &mut self.axes[index];
            stats.minimum = stats.minimum.min(position);
            stats.maximum = stats.maximum.max(position);
            stats.max_abs_velocity = stats.max_abs_velocity.max(i64::from(velocity).abs());
            let mut violation = false;
            if position < self.options.minimum[index] {
                stats.below_minimum += 1;
                violation = true;
            }
            if position > self.options.maximum[index] {
                stats.above_maximum += 1;
                violation = true;
            }
            if self
                .options
                .max_velocity
                .is_some_and(|limit| i64::from(velocity).abs() > limit)
            {
                stats.over_velocity += 1;
                violation = true;
            }
            if violation {
                self.first_limit_violation_ms.get_or_insert(u64::from(ms));
            }
            row += &format!(",{position},{velocity}");
        }
        if let Some(samples) = &mut self.samples {
            for (pin, _) in SERVOS {
                row += &format!(
                    ",{:.2}",
                    self.sketch.ledc.channels[usize::from(pin)].pulse_us()
                );
            }
            row.push('\n');
            let _ = samples.write_all(row.as_bytes());
        }
    }

    fn finish(&mut self) -> io::Result<()> {
        if let Some(mut samples) = self.samples.take() {
            samples.flush()?;
        }
        if let Some(mut wire) = self.wire.take() {
            wire.flush()?;
        }
        if let Some(path) = self.options.report.clone() {
            let temporary = path.with_extension("json.tmp");
            fs::write(&temporary, self.report())?;
            fs::rename(&temporary, &path)?;
        }
        self.hub.close();
        Ok(())
    }

    /// The report JSON, in the same layout as the original C++ emulator.
    pub fn report(&self) -> String {
        let ms = (self.elapsed_us() / 1000) as u64;
        let mut out = String::from("{\n");
        out += &format!(
            "  \"firmware\": {{\"revision\": {}, \"sketch\": \"examples/SR6_ESP32/SR6_ESP32.ino\", \"boot_output\": {}, \"flush_boot_line\": {}}},\n",
            json_string(TEMPEST_REVISION),
            json_bytes(&self.boot_output),
            self.options.flush_boot_line
        );
        out += &format!("  \"runtime_ms\": {ms},\n");
        out += &format!(
            "  \"loop\": {{\"iterations\": {}, \"mean_hz\": {}, \"max_gap_us\": {}, \"samples\": {}, \"catch_up_ms\": {}}},\n",
            self.loops,
            (self.loops * 1000).checked_div(ms).unwrap_or(0),
            self.max_loop_gap_us,
            self.sample_count,
            self.catch_up_ms
        );

        let mut kinds: BTreeMap<&str, u64> = KIND_NAMES.iter().map(|name| (*name, 0)).collect();
        kinds.extend(self.tally.kinds.iter().map(|(name, count)| (*name, *count)));
        out += &format!("  \"lines\": {},\n", self.tally.lines);
        out += &format!("  \"empty_lines\": {},\n", self.tally.empty_lines);
        out += &format!("  \"commands\": {},\n", json_counts(&kinds));
        out += &format!("  \"timing\": {},\n", json_counts(&self.tally.timing));
        out += &format!("  \"channels\": {},\n", json_counts(&self.tally.channels));
        out += &format!("  \"warnings\": {},\n", json_counts(&self.tally.notes));
        let examples: Vec<String> = self
            .tally
            .malformed_examples
            .iter()
            .map(|example| json_string(example))
            .collect();
        out += &format!("  \"malformed_examples\": [{}],\n", examples.join(", "));
        out += &format!(
            "  \"first_command_ms\": {},\n",
            json_optional(self.first_command_ms)
        );
        out += &format!(
            "  \"last_command_ms\": {},\n",
            json_optional(self.last_command_ms)
        );
        out += &format!("  \"replies\": {},\n", json_counts(&self.replies));
        out += &format!(
            "  \"unrouted_reply_bytes\": {},\n",
            self.unrouted_reply_bytes
        );
        out += &format!(
            "  \"dstop\": {{\"replies\": {}, \"freezes\": {}}},\n",
            self.dstop_replies, self.dstop_freezes
        );
        out += &format!(
            "  \"vibe_timeout_splices\": {},\n",
            self.vibe_timeout_splices
        );

        let sampled = self.sample_count > 0;
        let axes: Vec<String> = AXES
            .iter()
            .zip(&self.axes)
            .map(|(axis, stats)| {
                format!(
                    "\n    {}: {{\"min\": {}, \"max\": {}, \"max_abs_velocity\": {}}}",
                    json_string(axis),
                    if sampled { stats.minimum } else { 0 },
                    if sampled { stats.maximum } else { 0 },
                    stats.max_abs_velocity
                )
            })
            .collect();
        out += &format!("  \"axes\": {{{}\n  }},\n", axes.join(","));

        let acos = &self.sketch.acos;
        let servos: Vec<String> = SERVOS
            .iter()
            .zip(self.servo_out_of_range)
            .map(|((_, name), count)| format!("{}: {count}", json_string(name)))
            .collect();
        out += &format!(
            "  \"kinematics\": {{\"main_acos_domain_loops\": {}, \"pitch_acos_domain_loops\": {}, \"main_acos_domain_calls\": {}, \"pitch_acos_domain_calls\": {}, \"non_finite_acos\": {}, \"servo_out_of_range_loops\": {{{}}}, \"pulse_range_us\": [{PULSE_MIN_US}, {PULSE_MAX_US}], \"first_violation_ms\": {}}},\n",
            self.main_domain_loops,
            self.pitch_domain_loops,
            acos.main_domain_calls,
            acos.pitch_domain_calls,
            acos.non_finite_results,
            servos.join(", "),
            json_optional(self.first_kinematic_violation_ms)
        );

        let mut total = 0;
        let limits: Vec<String> = AXES
            .iter()
            .zip(&self.axes)
            .enumerate()
            .map(|(index, (axis, stats))| {
                total += stats.below_minimum + stats.above_maximum + stats.over_velocity;
                format!(
                    "\n    {}: {{\"minimum\": {}, \"maximum\": {}, \"below_minimum\": {}, \"above_maximum\": {}, \"over_velocity\": {}}}",
                    json_string(axis),
                    self.options.minimum[index],
                    self.options.maximum[index],
                    stats.below_minimum,
                    stats.above_maximum,
                    stats.over_velocity
                )
            })
            .collect();
        out += &format!(
            "  \"limits\": {{\"max_velocity\": {}, \"first_violation_ms\": {}, \"axes\": {{{}\n  }}, \"violation_samples\": {total}}},\n",
            self.options
                .max_velocity
                .map_or_else(|| "null".to_owned(), |limit| limit.to_string()),
            json_optional(self.first_limit_violation_ms),
            limits.join(",")
        );

        let transports: Vec<String> = self
            .hub
            .counters()
            .iter()
            .map(|(kind, counters)| {
                format!(
                    "{}: {{\"connections\": {}, \"rx_bytes\": {}, \"tx_bytes\": {}, \"dropped_tx_bytes\": {}}}",
                    json_string(kind.name()),
                    counters.connections,
                    counters.rx_bytes,
                    counters.tx_bytes,
                    counters.dropped_tx_bytes
                )
            })
            .collect();
        out += &format!("  \"transports\": {{{}}}\n}}\n", transports.join(", "));
        out
    }
}

fn elapsed_ms(boot: Instant) -> u32 {
    boot.elapsed().as_millis() as u32
}
