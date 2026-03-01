//! Strict TCode v0.4 command classifier, independent of the firmware parser.
//!
//! It follows the specification text, so it also reports input that the
//! Tempest parser silently accepts, truncates or ignores.

use std::collections::BTreeMap;

/// Command classes, in report order.
pub const KIND_NAMES: [&str; 13] = [
    "short",
    "interval",
    "speed",
    "ease_in",
    "ease_out",
    "ease_both",
    "gradient",
    "D0",
    "D1",
    "D2",
    "DSTOP",
    "save",
    "malformed",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Short,
    Interval,
    Speed,
    EaseIn,
    EaseOut,
    EaseBoth,
    Gradient,
    D0,
    D1,
    D2,
    DStop,
    Save,
    Malformed,
}

impl Kind {
    pub fn name(self) -> &'static str {
        KIND_NAMES[self as usize]
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Command {
    pub kind: Kind,
    /// Upper-case channel of axis and save commands.
    pub channel: Option<String>,
    /// Firmware divergences worth counting.
    pub notes: Vec<&'static str>,
}

const FIRMWARE_TOKEN_LIMIT: usize = 47; // TCode::_cmdBuffer keeps 47 characters
const INT32_LIMIT: u64 = i32::MAX as u64;

fn malformed(note: Option<&'static str>) -> Command {
    Command {
        kind: Kind::Malformed,
        channel: None,
        notes: note.into_iter().collect(),
    }
}

/// Read a decimal run at `at`; the value saturates just above `i32::MAX`.
fn read_digits(text: &[u8], at: &mut usize) -> (usize, u64) {
    let start = *at;
    let mut value: u64 = 0;
    while *at < text.len() && text[*at].is_ascii_digit() {
        if value <= INT32_LIMIT + 1 {
            value = value * 10 + u64::from(text[*at] - b'0');
        }
        *at += 1;
    }
    (*at - start, value)
}

fn axis_command(token: &[u8], registered: &[&str]) -> Command {
    if token.len() < 3 || !token[1].is_ascii_digit() {
        return malformed(None);
    }
    let channel = format!(
        "{}{}",
        char::from(token[0].to_ascii_uppercase()),
        char::from(token[1])
    );
    let mut notes = Vec::new();
    let mut at = 2;
    let (magnitude_digits, _) = read_digits(token, &mut at);
    if magnitude_digits == 0 {
        return malformed(None);
    }
    if magnitude_digits > 4 {
        notes.push("magnitude_truncated");
    }
    if !registered.contains(&channel.as_str()) {
        notes.push("unregistered_channel");
    }
    if at == token.len() {
        return Command {
            kind: Kind::Short,
            channel: Some(channel),
            notes,
        };
    }

    // Extended term: I (interval ms) or S (speed per 100 ms).
    let timing = token[at].to_ascii_uppercase();
    if timing != b'I' && timing != b'S' {
        let modifier = token[at..]
            .iter()
            .any(|c| matches!(c, b'<' | b'>' | b'g' | b'G'));
        return malformed(modifier.then_some("modifier_without_interval_or_speed"));
    }
    at += 1;
    let (digits, parameter) = read_digits(token, &mut at);
    if digits == 0 {
        return malformed(None);
    }
    if parameter > INT32_LIMIT {
        return malformed(Some("parameter_overflow"));
    }
    if parameter == 0 {
        notes.push("zero_parameter_treated_as_short");
    }

    // Optional ease modifier: exactly "<", ">" or "<>".
    let ease_in = token.get(at) == Some(&b'<');
    if ease_in {
        at += 1;
    }
    let ease_out = token.get(at) == Some(&b'>');
    if ease_out {
        at += 1;
    }

    // Optional gradient: G and a signed decimal arrival velocity.
    let mut gradient = false;
    if token.get(at).is_some_and(|c| c.eq_ignore_ascii_case(&b'G')) {
        at += 1;
        let negative = token.get(at) == Some(&b'-');
        if negative {
            at += 1;
        }
        let (digits, velocity) = read_digits(token, &mut at);
        if digits == 0 {
            return malformed(None);
        }
        if velocity > INT32_LIMIT + u64::from(negative) {
            return malformed(Some("parameter_overflow"));
        }
        gradient = true;
        if ease_in || ease_out {
            notes.push("ease_ignored_by_gradient");
        }
    }
    if at != token.len() {
        return malformed(None);
    }

    let kind = match (gradient, ease_in, ease_out) {
        (true, _, _) => Kind::Gradient,
        (false, true, true) => Kind::EaseBoth,
        (false, true, false) => Kind::EaseIn,
        (false, false, true) => Kind::EaseOut,
        (false, false, false) if timing == b'I' => Kind::Interval,
        (false, false, false) => Kind::Speed,
    };
    notes.push(if timing == b'I' {
        "timing_I"
    } else {
        "timing_S"
    });
    Command {
        kind,
        channel: Some(channel),
        notes,
    }
}

/// D0, D1, D2, DSTOP. The specification allows lower case; Tempest uses strcmp.
fn device_command(token: &[u8]) -> Command {
    let normal = token.to_ascii_uppercase();
    let kind = match normal.as_slice() {
        b"D0" => Kind::D0,
        b"D1" => Kind::D1,
        b"D2" => Kind::D2,
        b"DSTOP" => Kind::DStop,
        _ => return malformed(None),
    };
    let mut notes = Vec::new();
    if normal != token {
        notes.push("lowercase_device_command_ignored");
    }
    Command {
        kind,
        channel: None,
        notes,
    }
}

/// `$TX-YYYY-ZZZZ` with exactly four digits per bound.
fn save_command(token: &[u8], registered: &[&str]) -> Command {
    let letter = token.get(1).map(u8::to_ascii_uppercase);
    let shaped = token.len() == 13
        && letter.is_some_and(|letter| b"LRVA".contains(&letter))
        && token[2].is_ascii_digit()
        && token[3] == b'-'
        && token[8] == b'-'
        && [4, 5, 6, 7, 9, 10, 11, 12]
            .iter()
            .all(|&at| token[at].is_ascii_digit());
    let Some(letter) = letter.filter(|_| shaped) else {
        return malformed(None);
    };
    let channel = format!("{}{}", char::from(letter), char::from(token[2]));
    let mut notes = Vec::new();
    if token[4..8] > token[9..13] {
        notes.push("save_minimum_above_maximum");
    }
    if !registered.contains(&channel.as_str()) {
        notes.push("unregistered_channel");
    }
    Command {
        kind: Kind::Save,
        channel: Some(channel),
        notes,
    }
}

/// Classify one space-delimited token against the registered channels.
pub fn classify(token: &[u8], registered: &[&str]) -> Command {
    let mut command = match token.first().map(u8::to_ascii_uppercase) {
        Some(b'L' | b'R' | b'V' | b'A') => axis_command(token, registered),
        Some(b'D') => device_command(token),
        Some(b'$') => save_command(token, registered),
        _ => malformed(None),
    };
    if token.len() > FIRMWARE_TOKEN_LIMIT {
        command.notes.push("token_truncated_by_firmware");
    }
    command
}

/// Aggregated counts for the report.
#[derive(Debug, Default)]
pub struct Tally {
    pub kinds: BTreeMap<&'static str, u64>,
    pub notes: BTreeMap<&'static str, u64>,
    pub channels: BTreeMap<String, u64>,
    /// "I" or "S" for extended commands.
    pub timing: BTreeMap<&'static str, u64>,
    pub malformed_examples: Vec<String>,
    pub lines: u64,
    pub empty_lines: u64,
}

impl Tally {
    pub fn add_line(&mut self, line: &[u8], registered: &[&str]) {
        self.lines += 1;
        let mut any = false;
        for token in line
            .split(|&byte| byte == b' ')
            .filter(|token| !token.is_empty())
        {
            any = true;
            let command = classify(token, registered);
            *self.kinds.entry(command.kind.name()).or_default() += 1;
            if let Some(channel) = command.channel {
                *self.channels.entry(channel).or_default() += 1;
            }
            for note in command.notes {
                match note.strip_prefix("timing_") {
                    Some(timing) => *self.timing.entry(timing).or_default() += 1,
                    None => *self.notes.entry(note).or_default() += 1,
                }
            }
            if command.kind == Kind::Malformed && self.malformed_examples.len() < 20 {
                let example = String::from_utf8_lossy(token).into_owned();
                if !self.malformed_examples.contains(&example) {
                    self.malformed_examples.push(example);
                }
            }
        }
        if !any {
            self.empty_lines += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR6: [&str; 10] = ["L0", "L1", "L2", "R0", "R1", "R2", "V0", "V1", "A0", "A1"];

    fn kind(token: &str) -> (Kind, Vec<&'static str>) {
        let command = classify(token.as_bytes(), &SR6);
        let notes = command
            .notes
            .into_iter()
            .filter(|note| !note.starts_with("timing_"))
            .collect();
        (command.kind, notes)
    }

    #[test]
    fn classifies_by_the_specification() {
        assert_eq!(kind("L09999I500<>"), (Kind::EaseBoth, vec![]));
        assert_eq!(kind("l00i500<"), (Kind::EaseIn, vec![]));
        assert_eq!(kind("L05000I500>"), (Kind::EaseOut, vec![]));
        assert_eq!(kind("L09000I400G-500"), (Kind::Gradient, vec![]));
        assert_eq!(kind("L01000S1000"), (Kind::Speed, vec![]));
        assert_eq!(kind("R05"), (Kind::Short, vec![]));
        assert_eq!(kind("DSTOP"), (Kind::DStop, vec![]));
        assert_eq!(kind("$L0-1000-9000"), (Kind::Save, vec![]));
        assert_eq!(
            kind("L05000I0"),
            (Kind::Interval, vec!["zero_parameter_treated_as_short"])
        );
        assert_eq!(
            kind("L19999I500<G100"),
            (Kind::Gradient, vec!["ease_ignored_by_gradient"])
        );
        assert_eq!(
            kind("dstop"),
            (Kind::DStop, vec!["lowercase_device_command_ignored"])
        );
        assert_eq!(kind("L3500"), (Kind::Short, vec!["unregistered_channel"]));
        assert_eq!(kind("L0123456"), (Kind::Short, vec!["magnitude_truncated"]));
        assert_eq!(
            kind("$L0-9000-1000"),
            (Kind::Save, vec!["save_minimum_above_maximum"])
        );
        assert_eq!(kind("L09999I500><").0, Kind::Malformed);
        assert_eq!(
            kind("L29999I99999999999"),
            (Kind::Malformed, vec!["parameter_overflow"])
        );
        assert_eq!(kind("L09999I1G-2147483648").0, Kind::Gradient);
        assert_eq!(
            kind("L05000<"),
            (Kind::Malformed, vec!["modifier_without_interval_or_speed"])
        );
        assert_eq!(kind("D3").0, Kind::Malformed);
        assert_eq!(kind("$L0-100-9000").0, Kind::Malformed);
    }
}
