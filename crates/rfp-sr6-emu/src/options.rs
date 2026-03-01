//! Command-line options.

use std::path::PathBuf;

pub const AXES: [&str; 6] = ["L0", "L1", "L2", "R0", "R1", "R2"];

pub const USAGE: &str = "Usage: rfp-sr6-emu [transports] [instrumentation] [options]

Transports (any combination):
  --pty LINK            pseudo-terminal, symlinked at LINK
  --tcp HOST:PORT       TCP listener (the app connects as client)
  --udp HOST:PORT       UDP socket; replies go to the sending address
  --ws HOST:PORT        WebSocket listener (RFC 6455, text replies)
  --unix PATH           Unix stream socket (the app's Pipe output)

Instrumentation:
  --wire FILE.jsonl     every received line with ms timestamp and transport
  --samples FILE.csv    per-ms positions, velocities and servo pulses
  --report FILE.json    summary, written on SIGINT/SIGTERM or after --duration
  --duration SECONDS    stop after this long

Funlink (announce on the local network, see docs/FUNLINK.md):
  --funlink NAME        announce the TCP, UDP and WebSocket transports as a
                        TCode device named NAME, through the beacon and DNS-SD;
                        bind them to 0.0.0.0 so other machines reach them
  --funlink-id ID       the announced ID (default rfp-sr6-emu)
  --funlink-port PORT   beacon port (default $FUNLINK_LAN_PORT, else 37420)
  --funlink-mdns-port PORT
                        DNS-SD port, for tests (default 5353)

Options:
  --initial P,P,P,P,P,P start positions for L0,L1,L2,R0,R1,R2 (0-10000)
  --minimum [AXIS=]V    lower position limit (repeatable; no AXIS = all six)
  --maximum [AXIS=]V    upper position limit (repeatable; no AXIS = all six)
  --max-velocity V      |getVelocity()| limit, position units per 100 ms
  --prefs FILE          persist ESP32 Preferences ($ saves) in FILE
  --baud N              pace PTY input like an N-baud 8N1 UART (default off)
  --flush-boot-line     end the sketch's unterminated boot \"R2750\" (NOT firmware behavior)
  --loop-period-us N    longest wait between loop() calls (default 250)
  --verbose             log received lines and replies on stderr
";

#[derive(Clone, Debug)]
pub struct Options {
    pub pty: Option<PathBuf>,
    pub tcp: Option<String>,
    pub udp: Option<String>,
    pub ws: Option<String>,
    pub unix: Option<PathBuf>,
    pub wire: Option<PathBuf>,
    pub samples: Option<PathBuf>,
    pub report: Option<PathBuf>,
    pub preferences: Option<PathBuf>,
    pub duration: Option<f64>,
    pub initial: Option<[u16; 6]>,
    pub minimum: [i32; 6],
    pub maximum: [i32; 6],
    pub max_velocity: Option<i64>,
    pub baud: u32,
    pub flush_boot_line: bool,
    pub loop_period_us: i64,
    pub verbose: bool,
    /// The name to announce through Funlink on the local network.
    pub funlink: Option<String>,
    pub funlink_id: Option<String>,
    pub funlink_port: Option<u16>,
    pub funlink_mdns_port: Option<u16>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            pty: None,
            tcp: None,
            udp: None,
            ws: None,
            unix: None,
            wire: None,
            samples: None,
            report: None,
            preferences: None,
            duration: None,
            initial: None,
            minimum: [0; 6],
            maximum: [10000; 6],
            max_velocity: None,
            baud: 0,
            flush_boot_line: false,
            loop_period_us: 250,
            verbose: false,
            funlink: None,
            funlink_id: None,
            funlink_port: None,
            funlink_mdns_port: None,
        }
    }
}

/// What the command line asks for.
#[derive(Debug)]
pub enum Parsed {
    Run(Box<Options>),
    Help,
}

fn axis_index(axis: &str) -> Result<usize, String> {
    AXES.iter()
        .position(|candidate| *candidate == axis)
        .ok_or_else(|| format!("unknown axis {axis}"))
}

fn parse_number<T: std::str::FromStr>(flag: &str, text: &str) -> Result<T, String> {
    text.parse()
        .map_err(|_| format!("{flag}: invalid number {text:?}"))
}

fn parse_limit(flag: &str, text: &str, limits: &mut [i32; 6]) -> Result<(), String> {
    let (axis, value) = match text.split_once('=') {
        Some((axis, value)) => (Some(axis), value),
        None => (None, text),
    };
    let value: i32 = parse_number(flag, value)?;
    if !(0..=10000).contains(&value) {
        return Err(format!("limit out of range: {text}"));
    }
    match axis {
        Some(axis) => limits[axis_index(axis)?] = value,
        None => *limits = [value; 6],
    }
    Ok(())
}

pub fn parse(arguments: impl IntoIterator<Item = String>) -> Result<Parsed, String> {
    let mut options = Options::default();
    let mut arguments = arguments.into_iter();
    while let Some(flag) = arguments.next() {
        let mut value = || {
            arguments
                .next()
                .ok_or_else(|| format!("{flag} needs a value"))
        };
        match flag.as_str() {
            "--help" | "-h" => return Ok(Parsed::Help),
            "--pty" => options.pty = Some(value()?.into()),
            "--tcp" => options.tcp = Some(value()?),
            "--udp" => options.udp = Some(value()?),
            "--ws" => options.ws = Some(value()?),
            "--unix" => options.unix = Some(value()?.into()),
            "--wire" => options.wire = Some(value()?.into()),
            "--samples" => options.samples = Some(value()?.into()),
            "--report" => options.report = Some(value()?.into()),
            "--prefs" => options.preferences = Some(value()?.into()),
            "--duration" => options.duration = Some(parse_number(&flag, &value()?)?),
            "--minimum" => parse_limit(&flag, &value()?, &mut options.minimum)?,
            "--maximum" => parse_limit(&flag, &value()?, &mut options.maximum)?,
            "--max-velocity" => options.max_velocity = Some(parse_number(&flag, &value()?)?),
            "--baud" => options.baud = parse_number(&flag, &value()?)?,
            "--loop-period-us" => options.loop_period_us = parse_number(&flag, &value()?)?,
            "--flush-boot-line" => options.flush_boot_line = true,
            "--verbose" => options.verbose = true,
            "--funlink" => options.funlink = Some(value()?),
            "--funlink-id" => options.funlink_id = Some(value()?),
            "--funlink-port" => options.funlink_port = Some(parse_number(&flag, &value()?)?),
            "--funlink-mdns-port" => {
                options.funlink_mdns_port = Some(parse_number(&flag, &value()?)?);
            }
            "--initial" => {
                let text = value()?;
                let positions: Vec<u16> = text
                    .split(',')
                    .map(|item| parse_number(&flag, item))
                    .collect::<Result<_, _>>()?;
                let positions: [u16; 6] = positions
                    .try_into()
                    .map_err(|_| "--initial needs six comma-separated positions".to_owned())?;
                if positions.iter().any(|&position| position > 10000) {
                    return Err("--initial positions must be 0-10000".to_owned());
                }
                options.initial = Some(positions);
            }
            _ => return Err(format!("unknown option {flag}")),
        }
    }
    if options.pty.is_none()
        && options.tcp.is_none()
        && options.udp.is_none()
        && options.ws.is_none()
        && options.unix.is_none()
    {
        return Err("choose at least one transport".to_owned());
    }
    if let Some(id) = &options.funlink_id
        && (!(1..=64).contains(&id.len())
            || !id
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-')))
    {
        return Err("--funlink-id must be 1 to 64 characters from A-Z a-z 0-9 . _ -".to_owned());
    }
    if options
        .funlink
        .as_ref()
        .is_some_and(|name| name.trim().is_empty() || name.chars().count() > 64)
    {
        return Err("--funlink needs a name of 1 to 64 characters".to_owned());
    }
    if !(10..=1000).contains(&options.loop_period_us) {
        return Err("--loop-period-us must be 10-1000".to_owned());
    }
    Ok(Parsed::Run(Box::new(options)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(arguments: &[&str]) -> Result<Options, String> {
        match parse(arguments.iter().map(|argument| (*argument).to_owned()))? {
            Parsed::Run(options) => Ok(*options),
            Parsed::Help => Err("help".to_owned()),
        }
    }

    #[test]
    fn parses_limits_and_initial_positions() -> Result<(), String> {
        let options = run(&[
            "--tcp",
            "127.0.0.1:0",
            "--maximum",
            "L0=9500",
            "--minimum",
            "100",
            "--initial",
            "1,2,3,4,5,6",
            "--max-velocity",
            "3000",
        ])?;
        assert_eq!(options.maximum, [9500, 10000, 10000, 10000, 10000, 10000]);
        assert_eq!(options.minimum, [100; 6]);
        assert_eq!(options.initial, Some([1, 2, 3, 4, 5, 6]));
        assert_eq!(options.max_velocity, Some(3000));
        assert!(run(&[]).is_err());
        assert!(run(&["--tcp", "x", "--initial", "1,2"]).is_err());
        Ok(())
    }
}
