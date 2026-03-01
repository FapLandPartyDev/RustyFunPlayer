//! The ESP32 Arduino core calls the firmware uses, with ESP32 integer widths.

use std::{collections::BTreeMap, collections::VecDeque, fs, io, path::PathBuf};

/// `long map(long, long, long, long, long)` from esp32-hal-misc.c. `long` is
/// 32 bits on the ESP32; the arithmetic wraps like the Xtensa target.
pub fn map(value: i32, from_min: i32, from_max: i32, to_min: i32, to_max: i32) -> i32 {
    let run = from_max.wrapping_sub(from_min);
    if run == 0 {
        return -1; // the core logs "Invalid input range" and returns -1
    }
    let rise = to_max.wrapping_sub(to_min);
    let delta = value.wrapping_sub(from_min);
    delta
        .wrapping_mul(rise)
        .wrapping_div(run)
        .wrapping_add(to_min)
}

/// Arduino `constrain` macro.
pub fn constrain<T: PartialOrd>(value: T, low: T, high: T) -> T {
    if value < low {
        low
    } else if value > high {
        high
    } else {
        value
    }
}

/// newlib `strtol(text + start, &end, 10)` with the ESP32's 32-bit `long`.
/// `text` is a C string without its terminator. Returns the value and the end
/// index; the end is `start` when no digits were read. Out-of-range values
/// saturate to `LONG_MIN`/`LONG_MAX`.
pub fn strtol(text: &[u8], start: usize) -> (i32, usize) {
    let mut at = start;
    while at < text.len() && matches!(text[at], b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r') {
        at += 1;
    }
    let mut negative = false;
    if at < text.len() && (text[at] == b'+' || text[at] == b'-') {
        negative = text[at] == b'-';
        at += 1;
    }
    let digits = at;
    let mut magnitude: i64 = 0;
    while at < text.len() && text[at].is_ascii_digit() {
        magnitude = (magnitude * 10 + i64::from(text[at] - b'0')).min(i64::from(i32::MAX) + 1);
        at += 1;
    }
    if at == digits {
        return (0, start);
    }
    let value = if negative { -magnitude } else { magnitude };
    let value = value.clamp(i64::from(i32::MIN), i64::from(i32::MAX));
    (value as i32, at)
}

/// The UART the sketch reads and writes. The host fills `rx` and drains `tx`.
#[derive(Debug, Default)]
pub struct Serial {
    pub rx: VecDeque<u8>,
    pub tx: Vec<u8>,
    /// Bytes the firmware read since its last line terminator.
    pub pending_line: usize,
}

impl Serial {
    pub fn available(&self) -> i32 {
        self.rx.len() as i32
    }

    pub fn read(&mut self) -> i32 {
        let Some(byte) = self.rx.pop_front() else {
            return -1;
        };
        if byte == b'\n' || byte == b'\r' {
            self.pending_line = 0;
        } else {
            self.pending_line += 1;
        }
        i32::from(byte)
    }

    pub fn write(&mut self, byte: u8) {
        self.tx.push(byte);
    }

    pub fn println(&mut self, text: &str) {
        self.tx.extend_from_slice(text.as_bytes());
        self.tx.extend_from_slice(b"\r\n");
    }
}

/// One LEDC PWM channel as the sketch configured and last wrote it.
#[derive(Clone, Copy, Debug, Default)]
pub struct PwmChannel {
    pub attached: bool,
    pub frequency: u32,
    pub resolution: u8,
    pub duty: u32,
    pub written: bool,
}

impl PwmChannel {
    /// Pulse width in microseconds for the last duty written.
    pub fn pulse_us(&self) -> f64 {
        if !self.attached || self.frequency == 0 || self.resolution == 0 {
            return 0.0;
        }
        f64::from(self.duty) * 1e6 / f64::from(self.frequency) / (1u64 << self.resolution) as f64
    }

    /// A duty beyond the channel resolution, which a negative `map()` wraps into.
    pub fn duty_overflow(&self) -> bool {
        self.attached
            && self.resolution < 32
            && u64::from(self.duty) > (1u64 << self.resolution) - 1
    }
}

/// The ESP32's LEDC peripheral, indexed by GPIO pin.
#[derive(Debug)]
pub struct Ledc {
    pub channels: [PwmChannel; 40],
}

impl Default for Ledc {
    fn default() -> Self {
        Self {
            channels: [PwmChannel::default(); 40],
        }
    }
}

impl Ledc {
    pub fn attach(&mut self, pin: u8, frequency: u32, resolution: u8) -> bool {
        let Some(channel) = self.channels.get_mut(usize::from(pin)) else {
            return false;
        };
        if frequency == 0 || resolution == 0 || resolution > 20 {
            return false;
        }
        channel.attached = true;
        channel.frequency = frequency;
        channel.resolution = resolution;
        true
    }

    /// `ledcWrite(pin, duty)`: the sketch passes a 32-bit `long`, which the
    /// `uint32_t` parameter reinterprets.
    pub fn write(&mut self, pin: u8, duty: i32) -> bool {
        match self.channels.get_mut(usize::from(pin)) {
            Some(channel) if channel.attached => {
                channel.duty = duty as u32;
                channel.written = true;
                true
            }
            _ => false,
        }
    }
}

/// ESP32 NVS `Preferences`: namespaced integer keys, persisted to `file` when set.
#[derive(Debug, Default)]
pub struct Preferences {
    values: BTreeMap<String, BTreeMap<String, i32>>,
    file: Option<PathBuf>,
    space: Option<String>,
    read_only: bool,
}

impl Preferences {
    /// Load persisted values from `file`, which later writes update.
    pub fn with_file(file: PathBuf) -> io::Result<Self> {
        let mut preferences = Self::default();
        match fs::read_to_string(&file) {
            Ok(text) => {
                for line in text.lines() {
                    let mut fields = line.split_whitespace();
                    if let (Some(space), Some(key), Some(Ok(value))) =
                        (fields.next(), fields.next(), fields.next().map(str::parse))
                    {
                        preferences
                            .values
                            .entry(space.to_owned())
                            .or_default()
                            .insert(key.to_owned(), value);
                    }
                }
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        preferences.file = Some(file);
        Ok(preferences)
    }

    pub fn begin(&mut self, name: &str, read_only: bool) -> bool {
        self.space = (!name.is_empty()).then(|| name.to_owned());
        self.read_only = read_only;
        self.space.is_some()
    }

    pub fn end(&mut self) {
        if self.space.is_some() && !self.read_only {
            self.save();
        }
        self.space = None;
    }

    pub fn put_int(&mut self, key: &str, value: i32) -> usize {
        match &self.space {
            Some(space) if !self.read_only => {
                self.values
                    .entry(space.clone())
                    .or_default()
                    .insert(key.to_owned(), value);
                4
            }
            _ => 0,
        }
    }

    pub fn get_int(&self, key: &str, default: i32) -> i32 {
        self.space
            .as_ref()
            .and_then(|space| self.values.get(space))
            .and_then(|values| values.get(key))
            .copied()
            .unwrap_or(default)
    }

    fn save(&self) {
        let Some(file) = &self.file else { return };
        let mut text = String::new();
        for (space, values) in &self.values {
            for (key, value) in values {
                text += &format!("{space} {key} {value}\n");
            }
        }
        // NVS write failures are invisible to the firmware as well.
        let _ = fs::write(file, text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn map_matches_the_esp32_core() {
        assert_eq!(map(5000, 0, 9999, -3000, 3000), 0);
        assert_eq!(map(9999, 0, 9999, -6000, 6000), 6000);
        assert_eq!(map(0, 0, 9999, 1000, -1000), 1000);
        assert_eq!(map(1, 1, 1, 0, 5), -1);
        // 32-bit wrap of delta * rise.
        assert_eq!(map(i32::MIN + 1500, 0, 3030, 0, 65535), {
            let product = (i32::MIN + 1500).wrapping_mul(65535);
            product / 3030
        });
    }

    #[test]
    fn strtol_follows_newlib() {
        assert_eq!(strtol(b"I500<>", 1), (500, 4));
        assert_eq!(strtol(b"G-500", 1), (-500, 5));
        assert_eq!(strtol(b"I+5", 1), (5, 3));
        assert_eq!(strtol(b"I\t7", 1), (7, 3));
        assert_eq!(strtol(b"I-", 1), (0, 1));
        assert_eq!(strtol(b"Ix", 1), (0, 1));
        assert_eq!(strtol(b"I99999999999", 1), (i32::MAX, 12));
        assert_eq!(strtol(b"G-99999999999", 1), (i32::MIN, 13));
    }
}
