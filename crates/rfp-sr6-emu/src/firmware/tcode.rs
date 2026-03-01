//! Port of Tempest `TCode.h`/`TCode.cpp` (TCode v0.4.3 interpreter, revision
//! `762a469ed0e5eed25d56c5ec5cb269c4ddeae8b1`, MIT licence in `firmware.rs`),
//! built as on the ESP32 (`ARDUINO_ARCH_ESP32`: `$` saves use Preferences).
//!
//! The interpreter owns the registered axes instead of pointing at the
//! sketch's globals. `millis` is the time the host latched for this loop.

use super::{
    arduino::{Preferences, constrain, strtol},
    axis::{Axis, InputType, MoveStyle},
};

pub const TCODE_VERSION_INFO: &str = "TCode v0.4";

const COMMAND_CAPACITY: usize = 48; // char _cmdBuffer[48], 47 characters kept
const OUTPUT_CAPACITY: usize = 64; // char _outputBuffer[64], 63 bytes used

#[derive(Debug)]
pub struct TCode {
    name: &'static str,
    pub millis: u32,
    prefs: Preferences,

    axes: Vec<Axis>,
    // Indices into `axes` for L, R, V and A channels 0-9.
    banks: [[Option<usize>; 10]; 4],
    count: u8,

    cmd_buffer: [u8; COMMAND_CAPACITY],
    cmd_len: u8,

    output_buffer: [u8; OUTPUT_CAPACITY],
    output_len: u8,
    output_pos: u8,
    d2_dump_slot: i8,
}

fn bank(letter: u8) -> Option<usize> {
    match letter {
        b'L' => Some(0),
        b'R' => Some(1),
        b'V' => Some(2),
        b'A' => Some(3),
        _ => None,
    }
}

/// C string view: the bytes before the first NUL.
fn c_str(bytes: &[u8]) -> &[u8] {
    bytes
        .iter()
        .position(|&byte| byte == 0)
        .map_or(bytes, |end| &bytes[..end])
}

impl TCode {
    pub fn new(name: &'static str, prefs: Preferences) -> Self {
        Self {
            name,
            millis: 0,
            prefs,
            axes: Vec::new(),
            banks: [[None; 10]; 4],
            count: 0,
            cmd_buffer: [0; COMMAND_CAPACITY],
            cmd_len: 0,
            output_buffer: [0; OUTPUT_CAPACITY],
            output_len: 0,
            output_pos: 0,
            d2_dump_slot: -1,
        }
    }

    /// Register an axis on a channel such as "L0". False if invalid or taken.
    pub fn add_axis(&mut self, channel: &str, axis: Axis) -> bool {
        let Some((letter, index)) = parse_channel(channel.as_bytes()) else {
            return false;
        };
        let Some(bank) = bank(letter) else {
            return false;
        };
        if self.banks[bank][usize::from(index)].is_some() {
            return false;
        }
        self.axes.push(axis);
        self.banks[bank][usize::from(index)] = Some(self.axes.len() - 1);
        self.count = self.count.wrapping_add(1);
        true
    }

    pub fn registered_count(&self) -> u8 {
        self.count
    }

    fn slot(&self, letter: u8, index: u8) -> Option<usize> {
        let bank = bank(letter.to_ascii_uppercase())?;
        self.banks[bank].get(usize::from(index)).copied().flatten()
    }

    /// General lookup by channel name.
    pub fn get_axis(&mut self, channel: &str) -> Option<&mut Axis> {
        let (letter, index) = parse_channel(channel.as_bytes())?;
        let slot = self.slot(letter, index)?;
        Some(&mut self.axes[slot])
    }

    /// Position of a channel; 5000 for an unregistered one.
    pub fn get_position(&mut self, channel: &str) -> u16 {
        let now = self.millis;
        self.get_axis(channel)
            .map_or(5000, |axis| axis.get_position(now))
    }

    /// Velocity of a channel in units per 100 ms; 0 for an unregistered one.
    pub fn get_velocity(&mut self, channel: &str) -> i32 {
        let now = self.millis;
        self.get_axis(channel)
            .map_or(0, |axis| axis.get_velocity(now, 100))
    }

    /// Time of a channel's last command; 0 for an unregistered one.
    pub fn get_last(&mut self, channel: &str) -> u32 {
        self.get_axis(channel).map_or(0, |axis| axis.get_last())
    }

    /// Feed one input byte. Space, newline and return end a command; newline
    /// and return also execute every buffered axis command.
    pub fn byte_input(&mut self, byte: u8) {
        if byte == b' ' || byte == b'\n' || byte == b'\r' {
            if self.cmd_len > 0 {
                let len = usize::from(self.cmd_len);
                self.cmd_buffer[len] = 0;
                let command = self.cmd_buffer;
                self.process_command(c_str(&command[..len]));
                self.cmd_len = 0;
            }
            if byte == b'\n' || byte == b'\r' {
                self.execute_all();
            }
        } else if self.cmd_len < 47 {
            self.cmd_buffer[usize::from(self.cmd_len)] = byte;
            self.cmd_len += 1;
        }
    }

    /// Feed a C string.
    pub fn string_input(&mut self, text: &str) {
        for &byte in c_str(text.as_bytes()) {
            self.byte_input(byte);
        }
    }

    /// Bytes waiting in the output buffer. An empty buffer pulls the next D2 line.
    pub fn available(&mut self) -> usize {
        let mut count = usize::from(self.output_len - self.output_pos);
        if count == 0 && self.d2_dump_slot >= 0 {
            self.queue_next_d2_dump_line();
            count = usize::from(self.output_len - self.output_pos);
        }
        count
    }

    pub fn read(&mut self) -> i32 {
        if self.output_pos >= self.output_len {
            return -1;
        }
        let byte = self.output_buffer[usize::from(self.output_pos)];
        self.output_pos += 1;
        i32::from(byte)
    }

    /// DSTOP: freeze L, R and A channels; vibration channels go to zero.
    pub fn stop_all(&mut self) {
        let now = self.millis;
        for index in 0..10 {
            for (bank, zero) in [(0, false), (1, false), (2, true), (3, false)] {
                if let Some(slot) = self.banks[bank][index] {
                    let axis = &mut self.axes[slot];
                    if zero {
                        axis.set_pos(0);
                    } else {
                        axis.stop(now);
                    }
                }
            }
        }
    }

    fn process_command(&mut self, cmd: &[u8]) {
        let Some(&first) = cmd.first() else { return };
        match first.to_ascii_uppercase() {
            b'L' | b'R' | b'V' | b'A' => self.process_axis_command(cmd),
            b'D' => self.process_device_command(cmd),
            b'$' => self.process_save_command(cmd),
            _ => {} // anything else is silently ignored
        }
    }

    fn process_axis_command(&mut self, cmd: &[u8]) {
        let Some((letter, index)) = parse_channel(cmd) else {
            return;
        };
        let Some(slot) = self.slot(letter, index) else {
            return;
        };

        // Up to four position digits after the channel, padded to four.
        let len = cmd.len();
        if len < 3 || !cmd[2].is_ascii_digit() {
            return;
        }
        let mut target_pos: u16 = 0;
        let mut i = 2;
        while i < len && cmd[i].is_ascii_digit() && i < 6 {
            target_pos = target_pos
                .wrapping_mul(10)
                .wrapping_add(u16::from(cmd[i] - b'0'));
            i += 1;
        }
        let mut j = i;
        while j < 6 {
            target_pos = target_pos.wrapping_mul(10);
            j += 1;
        }

        let mut input_type = InputType::Short;
        let mut extended_param: u32 = 0;
        let mut style = MoveStyle::Ramped;
        let mut gradient: i32 = 0;
        let mut has_ease_in = false;
        let mut has_ease_out = false;
        let mut has_gradient = false;

        // Speed or interval parameter
        if i < len {
            let c = cmd[i].to_ascii_uppercase();
            if c == b'S' || c == b'I' {
                let (value, end) = strtol(cmd, i + 1);
                if end > i + 1 && value > 0 {
                    extended_param = value as u32;
                    input_type = if c == b'S' {
                        InputType::Speed
                    } else {
                        InputType::Interval
                    };
                    i = end;
                }
            }
        }

        // Easing parameters
        while i < len {
            match cmd[i].to_ascii_uppercase() {
                b'<' => has_ease_in = true,
                b'>' => has_ease_out = true,
                b'G' => break,
                _ => {}
            }
            i += 1;
        }

        // Gradient parameter
        if i < len && cmd[i].eq_ignore_ascii_case(&b'G') {
            let (value, end) = strtol(cmd, i + 1);
            if end > i + 1 {
                gradient = value;
                has_gradient = true;
            }
        }

        if input_type == InputType::Short {
            style = MoveStyle::Ramped;
            gradient = 0;
        } else if has_gradient {
            style = MoveStyle::Gradient;
        } else if has_ease_in && has_ease_out {
            style = MoveStyle::EaseBoth;
        } else if has_ease_in {
            style = MoveStyle::EaseIn;
        } else if has_ease_out {
            style = MoveStyle::EaseOut;
        }

        self.axes[slot].prep_axis(target_pos, input_type, extended_param, style, gradient);
    }

    /// Exact, case-sensitive matches like the original `strcmp`.
    fn process_device_command(&mut self, cmd: &[u8]) {
        match cmd {
            b"D0" => self.queue_response(self.name.as_bytes()),
            b"D1" => self.queue_response(TCODE_VERSION_INFO.as_bytes()),
            b"D2" => {
                self.d2_dump_slot = 0;
                self.queue_next_d2_dump_line();
            }
            b"DSTOP" => {
                self.stop_all();
                self.queue_response(b"STOP");
            }
            _ => {}
        }
    }

    /// `$TX-YYYY-ZZZZ`: store the user range in Preferences and report it.
    fn process_save_command(&mut self, cmd: &[u8]) {
        if cmd.first() != Some(&b'$') || cmd.len() < 8 {
            return;
        }
        let Some((letter, index)) = parse_channel(&cmd[1..]) else {
            return;
        };
        if cmd[3] != b'-' {
            return;
        }
        let (ymin, end_min) = strtol(cmd, 4);
        if end_min == 4 || cmd.get(end_min) != Some(&b'-') || !(0..=9999).contains(&ymin) {
            return;
        }
        let (ymax, end_max) = strtol(cmd, end_min + 1);
        if end_max == end_min + 1 || !(0..=9999).contains(&ymax) {
            return;
        }
        if end_max != cmd.len() {
            return; // leftover junk after the maximum
        }
        if self.slot(letter, index).is_none() {
            return;
        }

        self.prefs.begin("tcode", false);
        let ymin = constrain(ymin, 0, 9999);
        let ymax = constrain(ymax, 0, 9999);
        let mut key = [letter.to_ascii_lowercase(), b'0' + index, b'l'];
        self.prefs.put_int(&key_text(&key), ymin);
        key[2] = b'u';
        self.prefs.put_int(&key_text(&key), ymax);
        self.prefs.end();

        self.queue_d2_axis_report(letter, index);
    }

    fn execute_all(&mut self) {
        let now = self.millis;
        for index in 0..10 {
            for bank in 0..4 {
                if let Some(slot) = self.banks[bank][index] {
                    self.axes[slot].set_axis(now);
                }
            }
        }
    }

    /// Replace the output buffer with `text` plus "\r\n", within 63 bytes.
    fn queue_response(&mut self, text: &[u8]) {
        self.output_len = 0;
        self.output_pos = 0;
        for &byte in c_str(text) {
            if self.output_len >= 63 {
                break;
            }
            self.output_buffer[usize::from(self.output_len)] = byte;
            self.output_len += 1;
        }
        for byte in *b"\r\n" {
            if self.output_len < 63 {
                self.output_buffer[usize::from(self.output_len)] = byte;
                self.output_len += 1;
            }
        }
    }

    /// "<L><index> <min> <max> <name>" for one registered axis.
    fn queue_d2_axis_report(&mut self, letter: u8, index: u8) {
        let Some(slot) = self.slot(letter, index) else {
            return;
        };

        self.prefs.begin("tcode", true);
        let mut key = [letter.to_ascii_lowercase(), b'0' + index, b'u'];
        let ymax = self.prefs.get_int(&key_text(&key), 9999);
        key[2] = b'l';
        let ymin = self.prefs.get_int(&key_text(&key), 0);
        self.prefs.end();
        let ymin = constrain(ymin, 0, 9999);
        let ymax = constrain(ymax, 0, 9999);

        let name = self.axes[slot].name();
        let mut line = format!(
            "{}{} {} {} {}",
            char::from(letter.to_ascii_uppercase()),
            index,
            ymin,
            ymax,
            name
        )
        .into_bytes();
        line.truncate(63); // snprintf into char line[64]
        self.queue_response(&line);
    }

    /// Queue the next registered axis of a D2 dump, or finish the dump.
    fn queue_next_d2_dump_line(&mut self) {
        while (0..40).contains(&self.d2_dump_slot) {
            let slot = self.d2_dump_slot as u8;
            let letter = b"LRVA"[usize::from(slot / 10)];
            let index = slot % 10;
            self.d2_dump_slot += 1;
            if self.slot(letter, index).is_none() {
                continue;
            }
            self.queue_d2_axis_report(letter, index);
            return; // one line only
        }
        self.d2_dump_slot = -1;
    }
}

fn key_text(key: &[u8; 3]) -> String {
    String::from_utf8_lossy(key).into_owned()
}

/// "L3" style prefix: upper-cased letter and digit index, letter in L/R/V/A.
fn parse_channel(cmd: &[u8]) -> Option<(u8, u8)> {
    if cmd.len() < 2 {
        return None;
    }
    let letter = cmd[0].to_ascii_uppercase();
    if !cmd[1].is_ascii_digit() {
        return None;
    }
    bank(letter).map(|_| (letter, cmd[1] - b'0'))
}
