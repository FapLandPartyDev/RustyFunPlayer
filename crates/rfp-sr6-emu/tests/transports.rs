//! Drive the emulator binary over each transport with the same scenario of
//! device, save and motion commands, then check the replies, the per-ms
//! sample CSV, the wire log and the JSON report.

#![cfg(target_os = "linux")]

use std::{
    collections::{BTreeMap, HashMap},
    error::Error,
    fs::File,
    io::{BufRead, BufReader, Read, Write},
    net::{TcpStream, UdpSocket},
    os::unix::net::UnixStream,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::mpsc::{Receiver, Sender, channel},
    thread,
    time::{Duration, Instant},
};

use base64::Engine;
use nix::{
    sys::signal::{Signal, kill},
    unistd::Pid,
};
use serde_json::Value;

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

/// A WebSocket control frame: opcode and payload.
type Control = (u8, Vec<u8>);

macro_rules! check {
    ($condition:expr, $($message:tt)+) => {
        if !$condition {
            return Err(format!($($message)+).into());
        }
    };
}

const BOOT: &str = "OSR2 ESP32 Beta1\r\nTCode v0.4\r\nReady!\r\n";
const D2_DEFAULT: [&str; 10] = [
    "L0 0 9999 Stroke",
    "L1 0 9999 Surge",
    "L2 0 9999 Sway",
    "R0 0 9999 Twist",
    "R1 0 9999 Roll",
    "R2 0 9999 Pitch",
    "V0 0 9999 Vibe 1",
    "V1 0 9999 Vibe 2",
    "A0 0 9999 Valve",
    "A1 0 9999 Suck",
];

// ---------------------------------------------------------------- peers

enum Writer {
    Stream(Box<dyn Write + Send>),
    Udp(UdpSocket),
    WebSocket(TcpStream),
}

/// One client of the emulator. Reader threads collect reply lines and
/// WebSocket control frames.
struct Peer {
    writer: Writer,
    lines: Receiver<String>,
    control: Receiver<Control>,
}

/// Split a byte stream into lines without their "\r\n".
fn read_lines(mut reader: impl Read + Send + 'static, lines: Sender<String>) {
    thread::spawn(move || {
        let mut pending = Vec::new();
        let mut buffer = [0; 4096];
        while let Ok(count @ 1..) = reader.read(&mut buffer) {
            pending.extend_from_slice(&buffer[..count]);
            while let Some(end) = pending.iter().position(|&byte| byte == b'\n') {
                let line: Vec<u8> = pending.drain(..=end).collect();
                let text = String::from_utf8_lossy(&line);
                let text = text
                    .trim_end_matches('\n')
                    .trim_end_matches('\r')
                    .to_owned();
                if lines.send(text).is_err() {
                    return;
                }
            }
        }
    });
}

fn masked_frame(opcode: u8, payload: &[u8], fin: bool) -> Vec<u8> {
    let mask = [0x37, 0xfa, 0x21, 0x3d];
    let mut frame = vec![if fin { 0x80 | opcode } else { opcode }];
    match payload.len() {
        length @ 0..126 => frame.push(0x80 | length as u8),
        length => {
            frame.push(0x80 | 126);
            frame.extend_from_slice(&(length as u16).to_be_bytes());
        }
    }
    frame.extend_from_slice(&mask);
    frame.extend(
        payload
            .iter()
            .enumerate()
            .map(|(index, byte)| byte ^ mask[index % 4]),
    );
    frame
}

impl Peer {
    fn new(writer: Writer) -> (Self, Sender<String>, Sender<Control>) {
        let (line_sender, lines) = channel();
        let (control_sender, control) = channel();
        (
            Self {
                writer,
                lines,
                control,
            },
            line_sender,
            control_sender,
        )
    }

    fn stream(reader: impl Read + Send + 'static, writer: impl Write + Send + 'static) -> Self {
        let (peer, lines, _) = Self::new(Writer::Stream(Box::new(writer)));
        read_lines(reader, lines);
        peer
    }

    fn pty(link: &Path) -> TestResult<Self> {
        use rustix::fs::{Mode, OFlags};
        let fd = rustix::fs::open(
            link,
            OFlags::RDWR | OFlags::NOCTTY | OFlags::CLOEXEC,
            Mode::empty(),
        )?;
        let mut mode = rustix::termios::tcgetattr(&fd)?;
        mode.make_raw();
        rustix::termios::tcsetattr(&fd, rustix::termios::OptionalActions::Now, &mode)?;
        let file = File::from(fd);
        Ok(Self::stream(file.try_clone()?, file))
    }

    fn udp(address: &str) -> TestResult<Self> {
        let socket = UdpSocket::bind("127.0.0.1:0")?;
        socket.connect(address)?;
        let reader = socket.try_clone()?;
        let (peer, lines, _) = Self::new(Writer::Udp(socket));
        thread::spawn(move || {
            let mut buffer = [0; 65536];
            while let Ok(count) = reader.recv(&mut buffer) {
                let datagram = &buffer[..count];
                // Exactly one reply line per datagram.
                let line = if datagram.ends_with(b"\n")
                    && datagram.iter().filter(|&&b| b == b'\n').count() == 1
                {
                    String::from_utf8_lossy(datagram)
                        .trim_end_matches('\n')
                        .trim_end_matches('\r')
                        .to_owned()
                } else {
                    format!("<bad datagram {datagram:?}>")
                };
                if lines.send(line).is_err() {
                    return;
                }
            }
        });
        Ok(peer)
    }

    fn websocket(address: &str) -> TestResult<Self> {
        let mut stream = TcpStream::connect(address)?;
        let key = "dGhlIHNhbXBsZSBub25jZQ==";
        write!(
            stream,
            "GET /tcode HTTP/1.1\r\nHost: {address}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
             Sec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n\r\n"
        )?;
        let mut response = Vec::new();
        let mut byte = [0; 1];
        while !response.ends_with(b"\r\n\r\n") {
            stream.read_exact(&mut byte)?;
            response.push(byte[0]);
        }
        let response = String::from_utf8_lossy(&response);
        let accept = base64::engine::general_purpose::STANDARD.encode(
            sha1_smol::Sha1::from(format!("{key}258EAFA5-E914-47DA-95CA-C5AB0DC85B11"))
                .digest()
                .bytes(),
        );
        check!(
            response.starts_with("HTTP/1.1 101"),
            "handshake: {response}"
        );
        check!(
            response.contains(&format!("Sec-WebSocket-Accept: {accept}")),
            "accept key: {response}"
        );

        let mut reader = stream.try_clone()?;
        let (peer, lines, control) = Self::new(Writer::WebSocket(stream));
        thread::spawn(move || {
            let mut header = [0; 2];
            while reader.read_exact(&mut header).is_ok() {
                let mut length = u64::from(header[1] & 0x7F);
                let mut extended = [0; 8];
                if length == 126 && reader.read_exact(&mut extended[..2]).is_ok() {
                    length = u64::from(u16::from_be_bytes([extended[0], extended[1]]));
                } else if length == 127 && reader.read_exact(&mut extended).is_ok() {
                    length = u64::from_be_bytes(extended);
                }
                let mut payload = vec![0; length as usize];
                if reader.read_exact(&mut payload).is_err() {
                    return;
                }
                let opcode = header[0] & 0x0F;
                let sent = if opcode == 0x1 {
                    // Unmasked, final, one line per text frame.
                    let valid = header[0] & 0x80 != 0
                        && header[1] & 0x80 == 0
                        && payload.ends_with(b"\n")
                        && payload.iter().filter(|&&b| b == b'\n').count() == 1;
                    let line = if valid {
                        String::from_utf8_lossy(&payload)
                            .trim_end_matches('\n')
                            .trim_end_matches('\r')
                            .to_owned()
                    } else {
                        format!("<bad frame {payload:?}>")
                    };
                    lines.send(line).is_ok()
                } else {
                    control.send((opcode, payload)).is_ok()
                };
                if !sent {
                    return;
                }
            }
        });
        Ok(peer)
    }

    fn send(&mut self, bytes: &[u8]) -> TestResult {
        match &mut self.writer {
            Writer::Stream(writer) => writer.write_all(bytes)?,
            Writer::Udp(socket) => {
                socket.send(bytes)?;
            }
            Writer::WebSocket(stream) => stream.write_all(&masked_frame(0x1, bytes, true))?,
        }
        Ok(())
    }

    fn send_line(&mut self, line: &str) -> TestResult {
        self.send(format!("{line}\n").as_bytes())
    }

    fn ws_frame(&mut self, opcode: u8, payload: &[u8], fin: bool) -> TestResult {
        match &mut self.writer {
            Writer::WebSocket(stream) => Ok(stream.write_all(&masked_frame(opcode, payload, fin))?),
            _ => Err("not a WebSocket peer".into()),
        }
    }

    /// `count` lines within `timeout`, then any extra line in a short grace period.
    fn replies(&self, count: usize, timeout: Duration) -> Vec<String> {
        let deadline = Instant::now() + timeout;
        let mut lines = Vec::new();
        while lines.len() < count {
            let remaining = deadline.saturating_duration_since(Instant::now());
            match self.lines.recv_timeout(remaining) {
                Ok(line) => lines.push(line),
                Err(_) => break,
            }
        }
        if let Ok(line) = self.lines.recv_timeout(Duration::from_millis(150)) {
            lines.push(line);
        }
        lines
    }
}

// ---------------------------------------------------------------- scenario

fn sleep_ms(ms: u64) {
    thread::sleep(Duration::from_millis(ms));
}

/// Send a line and expect exactly these replies.
fn ask(
    peer: &mut Peer,
    sent: &mut Vec<String>,
    line: &str,
    expected: &[&str],
    timeout_ms: u64,
) -> TestResult {
    peer.send_line(line)?;
    sent.push(line.to_owned());
    let got = peer.replies(expected.len(), Duration::from_millis(timeout_ms));
    check!(
        got == expected,
        "{line:?}: expected replies {expected:?}, got {got:?}"
    );
    Ok(())
}

/// Send a line and let it play for `wait` ms.
fn send(peer: &mut Peer, sent: &mut Vec<String>, line: &str, wait: u64) -> TestResult {
    peer.send_line(line)?;
    sent.push(line.to_owned());
    sleep_ms(wait);
    Ok(())
}

fn scenario(peer: &mut Peer, kind: &str) -> TestResult<Vec<String>> {
    let mut sent = Vec::new();

    sleep_ms(100);
    // Quirk: setup() leaves "R2750" unterminated in the parser. The first line
    // joins it ("R2750D1"), parses as R2 short to 7500, and D1 is lost.
    ask(peer, &mut sent, "D1", &[], 300)?;
    ask(peer, &mut sent, "D0", &["OSR2 ESP32 Beta1"], 1000)?;
    ask(peer, &mut sent, "D1", &["TCode v0.4"], 1000)?;
    ask(peer, &mut sent, "D2", &D2_DEFAULT, 1000)?;
    ask(
        peer,
        &mut sent,
        "$L0-1000-9000",
        &["L0 1000 9000 Stroke"],
        1000,
    )?;
    let mut saved = D2_DEFAULT;
    saved[0] = "L0 1000 9000 Stroke";
    ask(peer, &mut sent, "D2", &saved, 1000)?;
    ask(peer, &mut sent, "d1", &[], 300)?; // Tempest compares device commands case-sensitively
    ask(peer, &mut sent, "D0 D1", &["TCode v0.4"], 1000)?; // each response replaces the unread previous one
    send(peer, &mut sent, "L09999I500<>", 700)?;
    send(peer, &mut sent, "L00I500<", 700)?;
    send(peer, &mut sent, "L05000I500>", 700)?;
    send(peer, &mut sent, "L09000I400G-500", 1600)?;
    send(peer, &mut sent, "L01000S1000", 1000)?;
    send(peer, &mut sent, "L09000I2000", 600)?;
    ask(peer, &mut sent, "DSTOP", &["STOP"], 1000)?;
    sleep_ms(600);
    send(
        peer,
        &mut sent,
        "L19999I400 L20I400 R03000I400<> R17000I400G0 R22000S2000",
        800,
    )?;
    // DSTOP stops, then the line's buffered move runs at the newline.
    ask(peer, &mut sent, "L05000I300 DSTOP", &["STOP"], 1000)?;
    sleep_ms(500);
    send(peer, &mut sent, "l07000i200", 400)?;
    send(peer, &mut sent, "L05000< X1", 300)?;

    if kind == "ws" {
        // Fragmented text, a binary message and a ping.
        peer.ws_frame(0x1, b"D", false)?;
        peer.ws_frame(0x0, b"1\n", true)?;
        let got = peer.replies(1, Duration::from_secs(1));
        check!(got == ["TCode v0.4"], "fragmented WebSocket D1: {got:?}");
        sent.push("D1".to_owned());
        peer.ws_frame(0x2, b"D0\n", true)?;
        let got = peer.replies(1, Duration::from_secs(1));
        check!(got == ["OSR2 ESP32 Beta1"], "binary WebSocket D0: {got:?}");
        sent.push("D0".to_owned());
        peer.ws_frame(0x9, b"hello", true)?;
        let pong = peer.control.recv_timeout(Duration::from_secs(1))?;
        check!(
            pong == (0xA, b"hello".to_vec()),
            "expected pong, got {pong:?}"
        );
    }
    Ok(sent)
}

// ---------------------------------------------------------------- analysis

struct Samples {
    rows: BTreeMap<u32, Vec<i64>>,
    columns: HashMap<String, usize>,
}

impl Samples {
    fn read(path: &Path) -> TestResult<Self> {
        let mut lines = BufReader::new(File::open(path)?).lines();
        let header = lines.next().ok_or("empty samples")??;
        let columns = header
            .split(',')
            .enumerate()
            .map(|(index, name)| (name.to_owned(), index))
            .collect();
        let mut rows = BTreeMap::new();
        for line in lines {
            let line = line?;
            let values: Vec<i64> = line
                .split(',')
                .map(|value| value.parse::<f64>().map(|value| value as i64))
                .collect::<Result<_, _>>()?;
            rows.insert(values[0] as u32, values);
        }
        Ok(Self { rows, columns })
    }

    fn value(&self, column: &str, ms: u64) -> i64 {
        let column = self.columns.get(column).copied().unwrap_or(0);
        self.rows
            .range(..=ms as u32)
            .next_back()
            .and_then(|(_, row)| row.get(column))
            .copied()
            .unwrap_or(i64::MIN)
    }

    fn pos(&self, axis: &str, ms: u64) -> i64 {
        self.value(axis, ms)
    }

    fn vel(&self, axis: &str, ms: u64) -> i64 {
        self.value(&format!("{axis}_vel"), ms)
    }

    fn window(&self, column: &str, start: u64, end: u64) -> Vec<i64> {
        (start..=end).map(|ms| self.value(column, ms)).collect()
    }
}

fn near(value: i64, expected: i64, tolerance: i64) -> bool {
    (value - expected).abs() <= tolerance
}

fn first(times: &HashMap<String, Vec<u64>>, line: &str) -> TestResult<u64> {
    Ok(*times
        .get(line)
        .and_then(|times| times.first())
        .ok_or(format!("{line} not in wire log"))?)
}

fn verify(
    s: &Samples,
    times: &HashMap<String, Vec<u64>>,
    report: &Value,
    extra: &[(&str, u64)],
    unrouted: u64,
) -> TestResult {
    // Boot quirk: the first line moved R2 to 7500 over 100 ms.
    let t = first(times, "D1")?;
    check!(
        s.pos("R2", t + 110) == 7500,
        "R2 boot move: {}",
        s.pos("R2", t + 110)
    );

    // <> from rest: zero velocity at both ends, 1.5x mean velocity mid-move.
    let t = first(times, "L09999I500<>")?;
    check!(
        s.pos("L0", t) == 5000 && s.pos("L0", t + 503) == 9999,
        "L0 <> endpoints"
    );
    check!(
        s.vel("L0", t + 2).abs() <= 40,
        "<> start velocity {}",
        s.vel("L0", t + 2)
    );
    check!(
        s.vel("L0", t + 497).abs() <= 60,
        "<> end velocity {}",
        s.vel("L0", t + 497)
    );
    let peak = s
        .window("L0_vel", t, t + 500)
        .into_iter()
        .max()
        .unwrap_or(0);
    check!(near(peak, 1500, 30), "<> peak velocity {peak}");

    // < : quadratic from rest, arrives at 2x mean velocity, then stops dead.
    let t = first(times, "L00I500<")?;
    check!(
        s.vel("L0", t + 2).abs() <= 50,
        "< start velocity {}",
        s.vel("L0", t + 2)
    );
    check!(
        near(s.vel("L0", t + 497), -4000, 120),
        "< end velocity {}",
        s.vel("L0", t + 497)
    );
    check!(
        s.pos("L0", t + 503) == 0 && s.vel("L0", t + 510) == 0,
        "< ends at rest at 0"
    );

    // > : starts at 2x mean velocity, decelerates to rest.
    let t = first(times, "L05000I500>")?;
    check!(
        near(s.vel("L0", t + 2), 2000, 60),
        "> start velocity {}",
        s.vel("L0", t + 2)
    );
    check!(
        s.vel("L0", t + 497).abs() <= 50,
        "> end velocity {}",
        s.vel("L0", t + 497)
    );
    check!(s.pos("L0", t + 503) == 5000, "> endpoint");

    // G-500: arrival velocity -500, then a one-second rebound to the target.
    let t = first(times, "L09000I400G-500")?;
    let arrival: Vec<i64> = [399, 400, 401]
        .iter()
        .map(|offset| s.vel("L0", t + offset))
        .collect();
    check!(
        arrival.iter().any(|&v| near(v, -500, 25)),
        "G arrival velocity {arrival:?}"
    );
    check!(
        near(s.pos("L0", t + 400), 9000, 15),
        "G arrival position {}",
        s.pos("L0", t + 400)
    );
    let dip = s
        .window("L0", t + 401, t + 1400)
        .into_iter()
        .min()
        .unwrap_or(0);
    check!(
        (8200..=8320).contains(&dip),
        "G rebound minimum {dip} (expected ~8260)"
    );
    check!(
        s.pos("L0", t + 1405) == 9000 && s.vel("L0", t + 1410) == 0,
        "G rebound settles at 9000"
    );

    // S1000: constant 1000 units/100 ms, 8000 units in 800 ms.
    let t = first(times, "L01000S1000")?;
    check!(
        near(s.vel("L0", t + 400), -1000, 5),
        "S velocity {}",
        s.vel("L0", t + 400)
    );
    check!(s.pos("L0", t + 803) == 1000, "S endpoint");

    // DSTOP mid-move freezes every axis in place. A sample is taken after the
    // first loop() of its millisecond, so input arriving later in t shows at t + 1.
    let t = first(times, "DSTOP")?;
    let frozen = s.window("L0", t + 1, t + 500);
    check!(
        frozen[0] > 1000 && frozen[0] < 9000,
        "DSTOP position {} is not mid-move",
        frozen[0]
    );
    check!(
        frozen.iter().all(|&p| p == frozen[0]),
        "L0 moved after DSTOP"
    );
    check!(
        s.window("L0_vel", t + 1, t + 500).iter().all(|&v| v == 0),
        "L0 velocity after DSTOP"
    );

    // Multi-axis line: all axes start together.
    let t = first(
        times,
        "L19999I400 L20I400 R03000I400<> R17000I400G0 R22000S2000",
    )?;
    check!(
        s.pos("R2", t + 278) == 2000,
        "R2 S2000 from 7500: {}",
        s.pos("R2", t + 278)
    );
    for (axis, target) in [("L1", 9999), ("L2", 0), ("R0", 3000), ("R2", 2000)] {
        check!(
            s.pos(axis, t + 405) == target,
            "{axis} multi-axis target {}",
            s.pos(axis, t + 405)
        );
    }
    check!(
        near(s.pos("R1", t + 700), 7000, 5),
        "R1 G0 target {}",
        s.pos("R1", t + 700)
    );

    // Same-line DSTOP: the buffered L0 move still executes after stopAll().
    let t = first(times, "L05000I300 DSTOP")?;
    check!(
        s.pos("L0", t + 303) == 5000,
        "same-line DSTOP left L0 at {}",
        s.pos("L0", t + 303)
    );

    let t = first(times, "l07000i200")?;
    check!(s.pos("L0", t + 203) == 7000, "lowercase axis command");

    // Report
    let mut expected: BTreeMap<&str, u64> = [
        ("D0", 2),
        ("D1", 4),
        ("D2", 2),
        ("DSTOP", 2),
        ("save", 1),
        ("ease_both", 2),
        ("ease_in", 1),
        ("ease_out", 1),
        ("gradient", 2),
        ("speed", 2),
        ("interval", 5),
        ("short", 0),
        ("malformed", 2),
    ]
    .into_iter()
    .collect();
    for (name, count) in extra {
        *expected.entry(name).or_default() += count;
    }
    let commands: BTreeMap<String, u64> = serde_json::from_value(report["commands"].clone())?;
    let expected: BTreeMap<String, u64> = expected
        .into_iter()
        .map(|(k, v)| (k.to_owned(), v))
        .collect();
    check!(
        commands == expected,
        "command counts {commands:?} != {expected:?}"
    );
    check!(
        report["warnings"]["lowercase_device_command_ignored"] == 1,
        "lowercase D warning"
    );
    check!(
        report["warnings"]["modifier_without_interval_or_speed"] == 1,
        "short modifier warning"
    );
    check!(
        report["dstop"]["replies"] == 2 && report["dstop"]["freezes"].as_u64() >= Some(1),
        "dstop {}",
        report["dstop"]
    );
    check!(
        report["first_command_ms"] == first(times, "D1")?,
        "first command time"
    );
    let l0 = &report["limits"]["axes"]["L0"];
    check!(
        l0["above_maximum"].as_u64() > Some(0) && l0["over_velocity"].as_u64() > Some(0),
        "L0 limit violations {l0}"
    );
    check!(
        report["axes"]["L0"]["max"] == 9999 && report["axes"]["L0"]["min"] == 0,
        "L0 extent"
    );
    check!(
        report["axes"]["L0"]["max_abs_velocity"].as_u64() >= Some(3880),
        "L0 max |velocity|"
    );
    check!(
        report["unrouted_reply_bytes"] == unrouted,
        "unrouted replies {}",
        report["unrouted_reply_bytes"]
    );
    check!(
        report["loop"]["mean_hz"].as_u64() >= Some(1000),
        "loop rate {}",
        report["loop"]["mean_hz"]
    );
    Ok(())
}

/// Map each sent line to its emulator arrival times (ms) via the wire log.
fn wire_times(path: &Path, sent: &[String]) -> TestResult<HashMap<String, Vec<u64>>> {
    let mut data = Vec::new();
    let mut times: HashMap<String, Vec<u64>> = HashMap::new();
    for line in BufReader::new(File::open(path)?).lines() {
        let entry: Value = serde_json::from_str(&line?)?;
        let text = entry["data"]
            .as_str()
            .ok_or("wire data")?
            .trim_end_matches('\n')
            .to_owned();
        times
            .entry(text.clone())
            .or_default()
            .push(entry["ms"].as_u64().ok_or("wire ms")?);
        data.push(text);
    }
    check!(
        data == sent,
        "wire log differs from sent lines:\n{data:?}\n{sent:?}"
    );
    Ok(times)
}

// ---------------------------------------------------------------- driver

struct Emulator {
    child: Child,
    ready: Value,
}

impl Emulator {
    fn start(arguments: &[String]) -> TestResult<Self> {
        let mut child = Command::new(env!("CARGO_BIN_EXE_rfp-sr6-emu"))
            .args(arguments)
            .stdout(Stdio::piped())
            .spawn()?;
        let stdout = child.stdout.take().ok_or("no stdout")?;
        let mut line = String::new();
        BufReader::new(stdout).read_line(&mut line)?;
        check!(!line.is_empty(), "emulator did not start");
        let ready: Value = serde_json::from_str(&line)?;
        check!(ready["event"] == "ready", "emulator did not start: {ready}");
        Ok(Self { child, ready })
    }

    /// SIGINT, which writes the report, and wait for a clean exit.
    fn stop(mut self) -> TestResult {
        kill(Pid::from_raw(self.child.id() as i32), Signal::SIGINT)?;
        let status = self.child.wait()?;
        check!(status.success(), "emulator exited with {status}");
        Ok(())
    }
}

impl Drop for Emulator {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// A directory short enough for a Unix socket path (sockaddr_un holds 107 bytes).
fn work_directory() -> TestResult<tempfile::TempDir> {
    let directory = tempfile::Builder::new().prefix("rfp-sr6-").tempdir()?;
    if directory.path().as_os_str().len() < 80 {
        return Ok(directory);
    }
    let base =
        std::env::var_os("XDG_RUNTIME_DIR").map_or_else(|| PathBuf::from("/tmp"), PathBuf::from);
    Ok(tempfile::Builder::new()
        .prefix("rfp-sr6-")
        .tempdir_in(base)?)
}

fn run_transport(kind: &str) -> TestResult {
    let work = work_directory()?;
    let file = |name: &str| work.path().join(name);
    let endpoint = match kind {
        "pty" => file("tty").display().to_string(),
        "unix" => file("sr6.sock").display().to_string(),
        _ => "127.0.0.1:0".to_owned(),
    };
    let path = |name: &str| file(name).display().to_string();
    let emulator = Emulator::start(&[
        format!("--{kind}"),
        endpoint.clone(),
        "--wire".into(),
        path("wire.jsonl"),
        "--samples".into(),
        path("samples.csv"),
        "--report".into(),
        path("report.json"),
        "--maximum".into(),
        "L0=9500".into(),
        "--max-velocity".into(),
        "3000".into(),
    ])?;
    check!(
        emulator.ready["boot"] == BOOT,
        "boot banner {}",
        emulator.ready["boot"]
    );
    let bound = emulator.ready[kind].as_str().unwrap_or_default().to_owned();
    let address = bound
        .trim_start_matches("ws://")
        .trim_end_matches('/')
        .to_owned();

    let mut peer = match kind {
        "pty" => Peer::pty(Path::new(&endpoint))?,
        "tcp" => {
            let stream = TcpStream::connect(&address)?;
            Peer::stream(stream.try_clone()?, stream)
        }
        "unix" => {
            let stream = UnixStream::connect(&endpoint)?;
            Peer::stream(stream.try_clone()?, stream)
        }
        "udp" => Peer::udp(&address)?,
        _ => Peer::websocket(&address)?,
    };
    let mut sent = scenario(&mut peer, kind)?;
    if kind == "unix" {
        // The app's Pipe output shuts its read half; replies must not kill the emulator.
        let mut writer = UnixStream::connect(&endpoint)?;
        writer.shutdown(std::net::Shutdown::Read)?;
        writer.write_all(b"D1\n")?;
        sent.push("D1".to_owned());
        sleep_ms(200);
        drop(writer);
        ask(&mut peer, &mut sent, "D0", &["OSR2 ESP32 Beta1"], 1000)?;
    }
    drop(peer);
    sleep_ms(100);
    emulator.stop()?;

    let report: Value = serde_json::from_str(&std::fs::read_to_string(file("report.json"))?)?;
    let times = wire_times(&file("wire.jsonl"), &sent)?;
    let extra: &[(&str, u64)] = if matches!(kind, "ws" | "unix") {
        &[("D0", 1), ("D1", 1)]
    } else {
        &[]
    };
    // The write-only Pipe-style client cannot take its "TCode v0.4\r\n" reply.
    let unrouted = if kind == "unix" {
        b"TCode v0.4\r\n".len() as u64
    } else {
        0
    };
    verify(
        &Samples::read(&file("samples.csv"))?,
        &times,
        &report,
        extra,
        unrouted,
    )?;
    if matches!(kind, "pty" | "unix") {
        check!(
            std::fs::symlink_metadata(&endpoint).is_err(),
            "{endpoint} was not removed"
        );
    }
    Ok(())
}

#[test]
fn pty() -> TestResult {
    run_transport("pty")
}

#[test]
fn tcp() -> TestResult {
    run_transport("tcp")
}

#[test]
fn udp() -> TestResult {
    run_transport("udp")
}

#[test]
fn websocket() -> TestResult {
    run_transport("ws")
}

#[test]
fn unix() -> TestResult {
    run_transport("unix")
}

/// Strict grammar edge cases end up in the report.
#[test]
fn grammar_edge_cases_reach_the_report() -> TestResult {
    let work = work_directory()?;
    let report = work.path().join("report.json");
    let emulator = Emulator::start(&[
        "--udp".into(),
        "127.0.0.1:0".into(),
        "--report".into(),
        report.display().to_string(),
    ])?;
    let address = emulator.ready["udp"]
        .as_str()
        .ok_or("udp endpoint")?
        .to_owned();
    let mut peer = Peer::udp(&address)?;
    peer.send(
        b"L05000I0 L09999I500>< L19999I500<G100 L29999I99999999999 D3 dstop L3500 L0123456 \
          $L0-100-9000 $L0-9000-1000 R0500S0\r\n",
    )?;
    sleep_ms(300);
    emulator.stop()?;
    let report: Value = serde_json::from_str(&std::fs::read_to_string(&report)?)?;
    check!(
        report["lines"] == 1 && report["empty_lines"] == 0,
        "CRLF is one line: {report}"
    );
    let commands = &report["commands"];
    check!(
        commands["malformed"] == 4
            && commands["short"] == 2
            && commands["interval"] == 1
            && commands["speed"] == 1
            && commands["gradient"] == 1
            && commands["DSTOP"] == 1
            && commands["save"] == 1,
        "commands {commands}"
    );
    let warnings = &report["warnings"];
    for (name, count) in [
        ("ease_ignored_by_gradient", 1),
        ("lowercase_device_command_ignored", 1),
        ("magnitude_truncated", 1),
        ("parameter_overflow", 1),
        ("save_minimum_above_maximum", 1),
        ("unregistered_channel", 1),
        ("zero_parameter_treated_as_short", 2),
    ] {
        check!(warnings[name] == count, "warning {name}: {warnings}");
    }
    Ok(())
}

/// `--flush-boot-line` and `--prefs`: the first D1 answers and saves persist.
#[test]
fn flushed_boot_line_and_persistent_preferences() -> TestResult {
    let work = work_directory()?;
    let prefs = work.path().join("prefs.txt").display().to_string();
    let arguments = |extra: &[&str]| -> Vec<String> {
        let mut arguments: Vec<String> = ["--tcp", "127.0.0.1:0", "--prefs", &prefs]
            .map(String::from)
            .to_vec();
        arguments.extend(extra.iter().map(|argument| (*argument).to_owned()));
        arguments
    };
    let connect = |emulator: &Emulator| -> TestResult<Peer> {
        let stream = TcpStream::connect(emulator.ready["tcp"].as_str().ok_or("tcp endpoint")?)?;
        Ok(Peer::stream(stream.try_clone()?, stream))
    };

    let emulator = Emulator::start(&arguments(&["--flush-boot-line"]))?;
    let mut peer = connect(&emulator)?;
    let mut sent = Vec::new();
    ask(&mut peer, &mut sent, "D1", &["TCode v0.4"], 1000)?;
    ask(
        &mut peer,
        &mut sent,
        "$R1-0100-9900",
        &["R1 100 9900 Roll"],
        1000,
    )?;
    drop(peer);
    emulator.stop()?;

    let samples = work.path().join("samples.csv");
    let emulator = Emulator::start(&arguments(&[
        "--initial",
        "1000,2000,3000,4000,5000,6000",
        "--samples",
        &samples.display().to_string(),
    ]))?;
    let mut peer = connect(&emulator)?;
    ask(&mut peer, &mut sent, "D1", &[], 300)?; // the boot quirk again
    let mut expected = D2_DEFAULT;
    expected[4] = "R1 100 9900 Roll";
    ask(&mut peer, &mut sent, "D2", &expected, 1000)?;
    drop(peer);
    emulator.stop()?;
    let samples = Samples::read(&samples)?;
    let start: Vec<i64> = ["L0", "L1", "L2", "R0", "R1", "R2"]
        .iter()
        .map(|axis| samples.pos(axis, 0))
        .collect();
    check!(
        start == [1000, 2000, 3000, 4000, 5000, 6000],
        "initial positions {start:?}"
    );
    Ok(())
}
