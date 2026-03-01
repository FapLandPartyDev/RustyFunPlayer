//! Real kernel pseudoterminals exercise the same serial driver path as configured devices.

#![cfg(unix)]

use std::{
    error::Error,
    io::{self, BufRead, BufReader, Write},
    path::PathBuf,
    time::{Duration, Instant},
};

use rfp_adapters::outputs::serial::{BlockingSerialConnection, SerialError, SerialSettings};
use rfp_core::{
    axis::AxisId,
    keyframes::{Keyframe, Keyframes},
    math::Interpolation,
    output::{FixedOutputSettings, TCodeOutput},
    tcode::{
        TCode,
        input::{Gesture, InputProcessor},
    },
};
use serde::Deserialize;
use serialport::SerialPort;

#[test]
#[cfg(target_os = "linux")]
fn blocking_ready_hangup_retains_the_buffered_tail_and_ready_writes() -> Result<(), Box<dyn Error>>
{
    use std::io::Read;

    // On Linux this master endpoint remains readable/writable together with
    // HUP after its owned slave closes. The unchanged original serial API
    // returns the queued bytes and accepts a ready write in this state.
    for payload in [b"L0\x80\xff\n".to_vec(), (0..=255).collect::<Vec<u8>>()] {
        let (mut master, mut slave) = serialport::TTYPort::pair()?;
        master.set_timeout(Duration::from_millis(250))?;
        slave.write_all(&payload)?;
        let deadline = std::time::Instant::now() + Duration::from_secs(1);
        while master.bytes_to_read()? as usize != payload.len() {
            if std::time::Instant::now() >= deadline {
                return Err("owned PTY input did not reach the expected queue length".into());
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        drop(slave);
        assert_eq!(master.bytes_to_read()? as usize, payload.len());
        let mut received = vec![0; payload.len()];
        master.read_exact(&mut received)?;
        assert_eq!(received, payload);
        master.write_all(b"L0500\n")?;
    }
    Ok(())
}

#[test]
#[cfg(target_os = "linux")]
fn constructor_pin_errors_follow_original_false_and_handshake_exceptions()
-> Result<(), Box<dyn Error>> {
    use rfp_adapters::outputs::serial::FlowControl;
    let (_peer, slave) = serialport::TTYPort::pair()?;
    let mut settings = SerialSettings::new(slave.name().ok_or("missing slave path")?.into());
    drop(slave);
    // PTYs have no modem-control ioctls. The original 9.0.14 Unix
    // constructor tolerates their failure for false, and skips manual RTS
    // completely when the handshake controls it. True DTR must still fail.
    settings.dtr = Some(false);
    settings.rts = Some(false);
    drop(BlockingSerialConnection::open(&settings)?);
    settings.rts = Some(true);
    assert!(BlockingSerialConnection::open(&settings).is_err());
    settings.flow_control = FlowControl::Hardware;
    for rts in [false, true] {
        settings.rts = Some(rts);
        drop(BlockingSerialConnection::open(&settings)?);
    }
    settings.flow_control = FlowControl::None;
    settings.rts = None;
    settings.dtr = Some(true);
    assert!(BlockingSerialConnection::open(&settings).is_err());
    settings.dtr = None;
    settings.baud_rate = 0;
    assert!(matches!(
        BlockingSerialConnection::open(&settings),
        Err(SerialError::InvalidBaudRate)
    ));
    Ok(())
}

#[test]
fn invalid_finite_timeouts_fail_before_touching_a_device() {
    let mut settings = SerialSettings::new("/not-opened".into());
    for invalid in [Duration::ZERO, Duration::from_millis(i32::MAX as u64 + 1)] {
        settings.write_timeout = Some(invalid);
        assert!(matches!(
            BlockingSerialConnection::open(&settings),
            Err(SerialError::InvalidTimeout)
        ));
    }
    settings.write_timeout = Some(Duration::from_millis(250));
    settings.read_timeout = Some(Duration::from_millis(i32::MAX as u64 + 1));
    assert!(matches!(
        BlockingSerialConnection::open(&settings),
        Err(SerialError::InvalidTimeout)
    ));
}

#[test]
fn connection_owned_existing_input_requeries_and_decodes_one_bounded_ascii_batch()
-> Result<(), Box<dyn Error>> {
    let (mut peer, slave) = serialport::TTYPort::pair()?;
    let mut settings = SerialSettings::new(slave.name().ok_or("missing slave path")?.into());
    settings.dtr = None;
    settings.rts = None;
    drop(slave);
    let mut connection = BlockingSerialConnection::open(&settings)?;
    let mut bytes = Vec::new();
    let mut text = String::new();
    assert_eq!(connection.read_existing_ascii(&mut bytes, &mut text)?, 0);
    assert!(text.is_empty());
    assert_eq!(connection.bytes_to_read()?, 0);
    let payload: Vec<_> = (0..=255).collect();
    peer.write_all(&payload)?;
    let deadline = std::time::Instant::now() + Duration::from_secs(1);
    while connection.bytes_to_read()? != 256 {
        if std::time::Instant::now() >= deadline {
            return Err("PTY input not ready".into());
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(connection.read_existing_ascii(&mut bytes, &mut text)?, 256);
    assert_eq!(bytes, payload);
    assert_eq!(
        text.as_bytes(),
        (0..=255)
            .map(|byte: u8| if byte.is_ascii() { byte } else { b'?' })
            .collect::<Vec<_>>()
    );
    assert_eq!(connection.read_existing_ascii(&mut bytes, &mut text)?, 0);
    assert!(text.is_empty());
    Ok(())
}

#[test]
fn a_slow_draining_peer_cannot_renew_the_connection_owned_write_deadline()
-> Result<(), Box<dyn Error>> {
    use std::{
        io::Read,
        sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        },
    };
    let (mut peer, slave) = serialport::TTYPort::pair()?;
    let mut settings = SerialSettings::new(slave.name().ok_or("missing slave path")?.into());
    settings.dtr = None;
    settings.rts = None;
    settings.write_timeout = Some(Duration::from_millis(80));
    drop(slave);
    let mut connection = BlockingSerialConnection::open(&settings)?;
    let finished = Arc::new(AtomicBool::new(false));
    let stopped = finished.clone();
    let reader = std::thread::spawn(move || -> std::io::Result<()> {
        let mut buffer = [0; 4096];
        while !stopped.load(Ordering::Acquire) {
            std::thread::sleep(Duration::from_millis(40));
            if peer.bytes_to_read()? > 0 {
                let _ = peer.read(&mut buffer)?;
            }
        }
        Ok(())
    });
    let began = std::time::Instant::now();
    let result = connection.write(&vec![b'7'; 256 * 1024]);
    let elapsed = began.elapsed();
    finished.store(true, Ordering::Release);
    reader.join().map_err(|_| "peer reader panicked")??;
    assert!(
        matches!(result, Err(SerialError::Timeout)),
        "{result:?} after {elapsed:?}"
    );
    assert!(
        elapsed < Duration::from_millis(500),
        "write deadline renewed: {elapsed:?}"
    );
    assert!(matches!(
        connection.write(b"L0500\n"),
        Err(SerialError::Disconnected)
    ));
    Ok(())
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct SerialOracle {
    native_serial: Vec<WireFrame>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct WireFrame {
    device: String,
    offload: String,
}

fn terminal() -> Result<
    (
        serialport::TTYPort,
        SerialSettings,
        BlockingSerialConnection,
    ),
    Box<dyn Error>,
> {
    let (mut master, slave) = serialport::TTYPort::pair()?;
    master.set_timeout(Duration::from_secs(1))?;
    let path = slave.name().ok_or("pseudoterminal has no device name")?;
    drop(slave);
    let mut settings = SerialSettings::new(PathBuf::from(path));
    settings.dtr = None;
    settings.rts = None;
    let connection = BlockingSerialConnection::open(&settings)?;
    Ok((master, settings, connection))
}

/// Wait until the connection's driver queue holds exactly `expected` bytes,
/// so the following ReadExisting call observes one deterministic fragment.
fn wait_for_input(
    connection: &BlockingSerialConnection,
    expected: usize,
) -> Result<(), Box<dyn Error>> {
    let deadline = Instant::now() + Duration::from_secs(1);
    while usize::try_from(connection.bytes_to_read()?)? != expected {
        if Instant::now() >= deadline {
            return Err("PTY input did not reach the expected queue length".into());
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    Ok(())
}

#[test]
fn serial_tcode_all_axes_both_precisions_and_interval_modes() -> Result<(), Box<dyn Error>> {
    let axes = ["L0", "L1", "L2", "R0", "R1", "R2"]
        .map(str::parse)
        .into_iter()
        .collect::<Result<Vec<AxisId>, _>>()?;
    let frames = Keyframes::from_frames([
        Keyframe::new(0.0, 0.2),
        Keyframe::new(0.3, 0.8),
        Keyframe::new(0.6, 0.2),
    ]);
    for (precision, fixture) in [
        (
            3,
            include_str!("../../../parity/fixtures/upstream-wire-3.json"),
        ),
        (
            4,
            include_str!("../../../parity/fixtures/upstream-wire-4.json"),
        ),
    ] {
        let oracle: SerialOracle = serde_json::from_str(fixture)?;
        let encoder = TCode::new(precision)?;
        assert_eq!(oracle.native_serial.len(), 30);
        for milliseconds in [None, Some(20.0)] {
            let (master, settings, mut connection) = terminal()?;
            let mut pipeline = TCodeOutput::new(axes.iter().map(|axis| (*axis, 0.5)), encoder)?;
            let mut reader = BufReader::new(master);
            let started = Instant::now();
            let mut capture = String::new();
            let mut received = String::new();
            let mut encoded = String::with_capacity(512);
            for (tick, expected) in (0_i32..30).zip(&oracle.native_serial) {
                // Pace frames like the original 20 ms fixed-rate loop.
                let due = started + Duration::from_millis(20) * tick.unsigned_abs();
                std::thread::sleep(due.saturating_duration_since(Instant::now()));
                let position = f64::from(tick) * 0.02;
                let index = frames.index_before(position).max(0) as usize;
                let value = frames
                    .interpolate(index, position, Interpolation::Pchip)
                    .ok_or("invalid fixture segment")?;
                pipeline.sample_values(|axis| {
                    let index = axes
                        .iter()
                        .position(|candidate| *candidate == axis)
                        .ok_or_else(|| io::Error::other("unexpected output axis"))?;
                    Ok::<_, io::Error>(if index % 2 == 0 { value } else { 1.0 - value })
                })?;
                let command = pipeline.prepare_fixed(
                    0.02,
                    FixedOutputSettings {
                        offload_elapsed_time: milliseconds.is_none(),
                        send_dirty_values_only: false,
                        additional_elapsed_ms: 0.0,
                    },
                )?;
                connection.write(command.as_bytes())?;
                pipeline.acknowledge_fixed();
                received.clear();
                reader.read_line(&mut received)?;
                assert_eq!(
                    &received,
                    if milliseconds.is_some() {
                        &expected.device
                    } else {
                        &expected.offload
                    },
                    "native serial frame {tick} differs from untouched upstream"
                );
                assert!(received.ends_with('\n'), "missing serial frame boundary");
                assert_eq!(received.split_whitespace().count(), axes.len());
                for (command, axis) in received.split_whitespace().zip(&axes) {
                    assert!(command.starts_with(&axis.to_string()), "axis order changed");
                    assert_eq!(command.contains('I'), milliseconds.is_some());
                }
                let packet = serde_json::json!({ "time": started.elapsed().as_secs_f64(), "data": received });
                capture.push_str(&serde_json::to_string(&packet)?);
                capture.push('\n');
            }
            // Close the connection before reopening the same native port.
            drop(connection);
            let mut connection = BlockingSerialConnection::open(&settings)?;
            encoded.clear();
            encoder.write_frame(&mut encoded, [(AxisId::STROKE, 0.5)], milliseconds)?;
            connection.write(encoded.as_bytes())?;
            received.clear();
            reader.read_line(&mut received)?;
            assert!(received.starts_with("L0"));

            if let Some(directory) = std::env::var_os("RFP_CAPTURE_DIR") {
                let directory = PathBuf::from(directory);
                std::fs::create_dir_all(&directory)?;
                let mode = if milliseconds.is_some() {
                    "device"
                } else {
                    "offload"
                };
                std::fs::write(
                    directory.join(format!("serial-p{precision}-{mode}.jsonl")),
                    capture,
                )?;
            }
        }
    }
    Ok(())
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct InputFixture {
    engine: InputEngine,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct InputEngine {
    t_code_input: Vec<InputCase>,
    serial_input: Vec<SerialInputCase>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct SerialInputCase {
    steps: Vec<SerialInputStep>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct SerialInputStep {
    bytes: Vec<u8>,
    text: String,
    events: Vec<serde_json::Value>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct InputCase {
    throw_at: Option<usize>,
    steps: Vec<InputStep>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct InputStep {
    input: String,
    error: Option<String>,
    events: Vec<serde_json::Value>,
}

fn gesture_json(gesture: Gesture<'_>) -> serde_json::Value {
    match gesture {
        Gesture::Button { name, pressed } => serde_json::json!({
            "Kind": "button", "Name": name, "State": pressed,
            "Value": null, "Delta": null, "Elapsed": null,
        }),
        Gesture::Axis {
            name,
            value,
            delta,
            elapsed,
        } => serde_json::json!({
            "Kind": "axis", "Name": name, "State": null,
            "Value": format!("{:016x}", value.to_bits()),
            "Delta": format!("{:016x}", delta.to_bits()),
            "Elapsed": format!("{:016x}", elapsed.to_bits()),
        }),
    }
}

#[test]
fn serial_input_fragments_emit_original_button_and_axis_gestures() -> Result<(), Box<dyn Error>> {
    let fixture: InputFixture = serde_json::from_str(include_str!(
        "../../../parity/fixtures/upstream-engine.json"
    ))?;
    let mut cases = 0;
    let mut bytes = Vec::new();
    let mut text = String::new();
    for case in fixture
        .engine
        .t_code_input
        .into_iter()
        .take(12)
        .filter(|case| case.throw_at.is_none())
    {
        let (mut master, _, mut connection) = terminal()?;
        let mut processor = InputProcessor::default();
        for step in case.steps {
            assert!(step.input.is_ascii());
            assert!(step.error.is_none());
            let mut events = Vec::new();
            // Three-byte fragments split commands inside their fields.
            for fragment in step.input.as_bytes().chunks(3) {
                master.write_all(fragment)?;
                wait_for_input(&connection, fragment.len())?;
                let length = connection.read_existing_ascii(&mut bytes, &mut text)?;
                assert_eq!(length, fragment.len());
                assert_eq!(bytes, fragment);
                processor.parse(&text, |gesture| {
                    events.push(gesture_json(gesture));
                    Ok::<_, std::convert::Infallible>(())
                })?;
            }
            assert_eq!(
                events, step.events,
                "native serial input payload/order changed"
            );
        }
        cases += 1;
    }
    assert_eq!(cases, 4);
    Ok(())
}

#[test]
fn interrupted_serial_write_requires_reconnect() -> Result<(), Box<dyn Error>> {
    let (_master, mut settings, connection) = terminal()?;
    drop(connection);
    settings.write_timeout = Some(Duration::from_millis(20));
    let mut connection = BlockingSerialConnection::open(&settings)?;
    let values = std::iter::repeat_n((AxisId::STROKE, 0.5), 10_000);
    let mut encoded = String::with_capacity(150_000);
    TCode::new(4)?.write_frame(&mut encoded, values, Some(20.0))?;
    // Nothing drains the peer, so the frame cannot finish within its deadline.
    assert!(matches!(
        connection.write(encoded.as_bytes()),
        Err(SerialError::Timeout)
    ));
    assert!(matches!(
        connection.write(b"L05000\n"),
        Err(SerialError::Disconnected)
    ));
    Ok(())
}

#[test]
fn serial_default_ascii_decoding_matches_original_for_every_byte() -> Result<(), Box<dyn Error>> {
    let fixture: InputFixture = serde_json::from_str(include_str!(
        "../../../parity/fixtures/upstream-engine.json"
    ))?;
    let mut bytes = Vec::new();
    let mut text = String::new();
    for case in fixture.engine.serial_input {
        let (mut master, _, mut connection) = terminal()?;
        let mut processor = InputProcessor::default();
        for step in case.steps {
            let mut decoded = String::new();
            let mut events = Vec::new();
            for fragment in step.bytes.chunks(3) {
                master.write_all(fragment)?;
                wait_for_input(&connection, fragment.len())?;
                let length = connection.read_existing_ascii(&mut bytes, &mut text)?;
                assert_eq!(length, fragment.len());
                decoded.push_str(&text);
                processor.parse(&text, |gesture| {
                    events.push(gesture_json(gesture));
                    Ok::<_, std::convert::Infallible>(())
                })?;
            }
            assert_eq!(
                decoded, step.text,
                "SerialPort default ASCII decoding changed"
            );
            assert_eq!(
                events, step.events,
                "decoded serial gesture payloads changed"
            );
        }
    }
    Ok(())
}
