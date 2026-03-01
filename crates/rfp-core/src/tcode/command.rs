//! Incoming TCode commands from a host, read the way Tempest firmware reads
//! them: space, return and newline end a command, return and newline also
//! execute the buffered moves, and anything malformed is ignored.

use crate::axis::AxisId;

/// The firmware keeps 47 characters of a command and drops the rest.
const COMMAND_CAPACITY: usize = 47;
/// Positions are four decimal places of a fraction of the axis range.
const POSITION_SCALE: f64 = 9999.0;

/// How a move reaches its target.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pace {
    /// At once.
    Immediate,
    /// Over this many seconds.
    Interval(f64),
    /// At this average speed, in axis ranges per second.
    Speed(f64),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Move {
    pub axis: AxisId,
    /// From 0 to 1.
    pub target: f64,
    pub pace: Pace,
}

/// A device request a host expects an answer to.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Query {
    /// `D0`: the device's name.
    Name,
    /// `D1`: the TCode version.
    Version,
    /// `D2`: the axes and their saved ranges.
    Axes,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    /// The moves of one line, which start together. A later move of an
    /// axis replaces its earlier one.
    Moves(Vec<Move>),
    Query(Query),
    /// `DSTOP`: hold the position axes and silence vibration.
    Stop,
}

#[derive(Debug, Default)]
pub struct CommandReader {
    command: Vec<u8>,
    moves: Vec<Move>,
}

impl CommandReader {
    /// Reads `bytes`, which may end inside a command, and publishes every
    /// complete command in order.
    pub fn read(&mut self, bytes: &[u8], mut publish: impl FnMut(Command)) {
        for &byte in bytes {
            if matches!(byte, b' ' | b'\n' | b'\r') {
                if !self.command.is_empty() {
                    self.process(&mut publish);
                    self.command.clear();
                }
                if byte != b' ' && !self.moves.is_empty() {
                    publish(Command::Moves(std::mem::take(&mut self.moves)));
                }
            } else if self.command.len() < COMMAND_CAPACITY {
                self.command.push(byte);
            }
        }
    }

    fn process(&mut self, publish: &mut impl FnMut(Command)) {
        match self.command.as_slice() {
            b"D0" => publish(Command::Query(Query::Name)),
            b"D1" => publish(Command::Query(Query::Version)),
            b"D2" => publish(Command::Query(Query::Axes)),
            b"DSTOP" => publish(Command::Stop),
            command => {
                let Some(command) = parse_move(command) else {
                    return;
                };
                match self
                    .moves
                    .iter_mut()
                    .find(|known| known.axis == command.axis)
                {
                    Some(known) => *known = command,
                    None => self.moves.push(command),
                }
            }
        }
    }
}

/// One `L0500I250` style command.
fn parse_move(command: &[u8]) -> Option<Move> {
    let [letter, channel, rest @ ..] = command else {
        return None;
    };
    let letter = letter.to_ascii_uppercase();
    if !b"LRVA".contains(&letter) || !channel.is_ascii_digit() {
        return None;
    }
    let axis = std::str::from_utf8(&[letter, *channel])
        .ok()?
        .parse()
        .ok()?;
    // Up to four digits, read as the leading digits of a four-digit value.
    let digits = rest
        .iter()
        .take(4)
        .take_while(|byte| byte.is_ascii_digit())
        .count();
    if digits == 0 {
        return None;
    }
    let position = rest[..digits]
        .iter()
        .chain(std::iter::repeat_n(&b'0', 4 - digits))
        .fold(0_u32, |value, digit| value * 10 + u32::from(digit - b'0'));
    let pace = match rest[digits..] {
        [kind, ref parameter @ ..] if matches!(kind.to_ascii_uppercase(), b'I' | b'S') => {
            match leading_number(parameter) {
                Some(value) if value > 0 && kind.eq_ignore_ascii_case(&b'I') => {
                    Pace::Interval(f64::from(value) / 1000.0)
                }
                // Position units per 100 ms.
                Some(value) if value > 0 => Pace::Speed(f64::from(value) * 10.0 / POSITION_SCALE),
                _ => Pace::Immediate,
            }
        }
        _ => Pace::Immediate,
    };
    Some(Move {
        axis,
        target: f64::from(position) / POSITION_SCALE,
        pace,
    })
}

/// The digits at the start of `bytes`, saturating as `strtol` does.
fn leading_number(bytes: &[u8]) -> Option<u32> {
    let digits = bytes
        .iter()
        .take_while(|byte| byte.is_ascii_digit())
        .count();
    (digits > 0).then(|| {
        bytes[..digits].iter().fold(0_u32, |value, digit| {
            value
                .saturating_mul(10)
                .saturating_add(u32::from(digit - b'0'))
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(input: &[u8]) -> Vec<Command> {
        let mut commands = Vec::new();
        CommandReader::default().read(input, |command| commands.push(command));
        commands
    }

    fn moves(input: &[u8]) -> Vec<Move> {
        read(input)
            .into_iter()
            .flat_map(|command| match command {
                Command::Moves(moves) => moves,
                _ => Vec::new(),
            })
            .collect()
    }

    fn axis(name: &str) -> AxisId {
        name.parse().unwrap_or(AxisId::STROKE)
    }

    #[test]
    fn positions_are_fractions_padded_to_four_digits() {
        let targets: Vec<f64> = moves(b"L05\nL0999\nL09999\nL00000\nL099999\n")
            .iter()
            .map(|command| command.target * POSITION_SCALE)
            .collect();
        assert_eq!(targets, [5000.0, 9990.0, 9999.0, 0.0, 9999.0]);
    }

    #[test]
    fn intervals_and_speeds_follow_the_firmware() {
        let paces: Vec<Pace> = moves(b"L0500I250 R1500S50 V0500I0 A2500I L1500C9 L2500i1500\n")
            .iter()
            .map(|command| command.pace)
            .collect();
        assert_eq!(
            paces,
            [
                Pace::Interval(0.25),
                Pace::Speed(500.0 / POSITION_SCALE),
                Pace::Immediate,
                Pace::Immediate,
                Pace::Immediate,
                Pace::Interval(1.5),
            ]
        );
    }

    #[test]
    fn moves_of_a_line_start_together_and_the_last_of_a_channel_wins() {
        let commands = read(b"L01000 R02000 L03000\r");
        let [Command::Moves(line)] = commands.as_slice() else {
            panic!("{commands:?}");
        };
        let line: Vec<(AxisId, f64)> = line
            .iter()
            .map(|command| (command.axis, command.target * POSITION_SCALE))
            .collect();
        assert_eq!(line, [(axis("L0"), 3000.0), (axis("R0"), 2000.0)]);
    }

    #[test]
    fn commands_split_across_reads_and_malformed_ones_are_ignored() {
        let mut reader = CommandReader::default();
        let mut commands = Vec::new();
        for part in [
            &b"D"[..],
            b"1 L0",
            b"5",
            b"00I1",
            b"00 X1 L 9 Lx5 D3\n",
            b"DSTOP\n",
        ] {
            reader.read(part, |command| commands.push(command));
        }
        let line = vec![Move {
            axis: AxisId::STROKE,
            target: 5000.0 / POSITION_SCALE,
            pace: Pace::Interval(0.1),
        }];
        assert_eq!(
            commands,
            [
                Command::Query(Query::Version),
                Command::Moves(line),
                Command::Stop
            ]
        );
    }

    #[test]
    fn an_overlong_command_is_cut_and_lines_without_moves_publish_nothing() {
        let mut input = b"L0".to_vec();
        input.extend(std::iter::repeat_n(b'x', 60));
        input.extend(b" L05\n\n\r\n");
        assert_eq!(moves(&input).len(), 1);
        assert!(read(b"\n \r\n").is_empty());
    }
}
