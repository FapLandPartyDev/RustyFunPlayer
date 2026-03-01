//! Unchanged original output traces through the real connection-owned body.
//! Owned PTYs carry both commands and the synchronous input-phase mutation.

#![cfg(unix)]

use std::{
    cell::RefCell,
    collections::HashMap,
    error::Error,
    io::{self, Read, Write},
    sync::Arc,
    time::{Duration, Instant},
};

use rfp_adapters::outputs::serial::{
    BlockingSerialConnection, FixedSerialError, FixedSerialSession, FixedSerialState, SerialError,
    SerialSettings,
};
use rfp_core::{
    axis::AxisId,
    number::culture::NumberSymbols,
    output::{AxisOutputSettings, FixedOutputSettings},
    tcode::{
        TCode,
        input::{Gesture, InputError, parse_integer},
    },
    text::ClrString,
};
use serde::Deserialize;
use serialport::SerialPort;

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Fixture {
    precision: u8,
    cases: Vec<Case>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Case {
    name: String,
    steps: Vec<Step>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Step {
    elapsed: String,
    values: Vec<String>,
    settings: Vec<Settings>,
    send_dirty_values_only: bool,
    offload_elapsed_time: bool,
    change_after_sampling: bool,
    reads: Vec<AxisId>,
    writes: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Settings {
    axis: AxisId,
    enabled: bool,
    minimum: String,
    maximum: String,
}

struct State {
    values: HashMap<AxisId, f64>,
    settings: RefCell<HashMap<AxisId, AxisOutputSettings>>,
    reads: RefCell<Vec<AxisId>>,
    input_axes: [AxisId; 2],
    updates: FixedOutputSettings,
    input_count: RefCell<usize>,
    symbols: Arc<NumberSymbols>,
}

impl FixedSerialState for State {
    type Error = io::Error;

    fn parse_input_integer(&self, text: &str) -> io::Result<i32> {
        text.parse().map_err(io::Error::other)
    }

    fn value(&self, axis: AxisId) -> io::Result<f64> {
        self.reads.borrow_mut().push(axis);
        self.values
            .get(&axis)
            .copied()
            .ok_or_else(|| io::Error::other("missing fixture value"))
    }

    fn range(&self, axis: AxisId) -> (f64, f64) {
        let settings = self.settings.borrow()[&axis];
        (settings.minimum, settings.maximum)
    }

    fn enabled(&self, axis: AxisId) -> bool {
        self.settings.borrow()[&axis].enabled
    }

    fn publish(&self, gesture: Gesture<'_>) -> io::Result<()> {
        assert_eq!(
            gesture,
            Gesture::Button {
                name: "apply",
                pressed: true
            }
        );
        let mut settings = self.settings.borrow_mut();
        settings
            .get_mut(&self.input_axes[0])
            .ok_or_else(|| io::Error::other("missing first axis"))?
            .enabled = false;
        let range = settings
            .get_mut(&self.input_axes[1])
            .ok_or_else(|| io::Error::other("missing second axis"))?;
        range.minimum = 0.2;
        range.maximum = 0.8;
        *self.input_count.borrow_mut() += 1;
        Ok(())
    }

    fn update_settings(&self) -> FixedOutputSettings {
        self.updates
    }

    fn output_symbols(&self) -> Arc<NumberSymbols> {
        self.symbols.clone()
    }
}

fn bits(text: &str) -> Result<f64, std::num::ParseIntError> {
    u64::from_str_radix(text, 16).map(f64::from_bits)
}

struct CultureState {
    symbols: RefCell<Arc<NumberSymbols>>,
    changed: Arc<NumberSymbols>,
    button_name: &'static str,
    positive_sign: ClrString,
}

impl FixedSerialState for CultureState {
    type Error = io::Error;

    fn parse_input_integer(&self, text: &str) -> io::Result<i32> {
        parse_integer(
            text,
            &self.positive_sign,
            &self.symbols.borrow().negative_sign,
        )
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "FormatException"))
    }

    fn value(&self, _: AxisId) -> io::Result<f64> {
        Ok(0.5)
    }
    fn range(&self, _: AxisId) -> (f64, f64) {
        (-1.0, 0.0)
    }
    fn enabled(&self, _: AxisId) -> bool {
        true
    }
    fn publish(&self, gesture: Gesture<'_>) -> io::Result<()> {
        assert_eq!(
            gesture,
            Gesture::Button {
                name: self.button_name,
                pressed: true
            }
        );
        *self.symbols.borrow_mut() = self.changed.clone();
        Ok(())
    }
    fn update_settings(&self) -> FixedOutputSettings {
        FixedOutputSettings {
            offload_elapsed_time: true,
            send_dirty_values_only: true,
            additional_elapsed_ms: 0.0,
        }
    }
    fn output_symbols(&self) -> Arc<NumberSymbols> {
        self.symbols.borrow().clone()
    }
}

#[test]
fn input_observer_can_change_outgoing_symbols_before_this_frames_ascii_encoding()
-> Result<(), Box<dyn Error>> {
    let state = CultureState {
        symbols: RefCell::new(Arc::new(NumberSymbols::default())),
        changed: Arc::new(NumberSymbols {
            negative_sign: "\u{2212}".into(),
            ..NumberSymbols::default()
        }),
        button_name: "culture",
        positive_sign: "+".into(),
    };
    let (mut peer, slave) = serialport::TTYPort::pair()?;
    peer.set_timeout(Duration::from_secs(1))?;
    let mut settings = SerialSettings::new(slave.name().ok_or("missing slave path")?.into());
    settings.dtr = None;
    settings.rts = None;
    let mut session = FixedSerialSession::new(
        BlockingSerialConnection::open(&settings)?,
        [(AxisId::STROKE, 0.5)],
        TCode::new(3)?,
    )?;
    peer.write_all(b"#culture:1\n")?;
    let deadline = Instant::now() + Duration::from_secs(1);
    while slave.bytes_to_read()? != 11 {
        if Instant::now() >= deadline {
            return Err("owned culture input did not reach the slave".into());
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    // Select the unchanged original DeviceAxis/ASCII witness, rather than
    // formatting a second Rust frame to manufacture the expected wire.
    let fixture: serde_json::Value = serde_json::from_str(include_str!(
        "../../../parity/fixtures/upstream-tcode-symbols-3.json"
    ))?;
    let expected = fixture["Cases"]
        .as_array()
        .ok_or("missing symbol cases")?
        .iter()
        .find(|case| case["Name"] == "observed-finnish-icu72")
        .ok_or("missing Finnish symbol case")?["Commands"]
        .as_array()
        .ok_or("missing commands")?
        .iter()
        .find(|command| command["Value"] == "bfe0000000000000" && command["Interval"].is_null())
        .ok_or("missing original negative frame")?["Ascii"]
        .as_str()
        .ok_or("missing ASCII witness")?;
    let expected = (0..expected.len())
        .step_by(2)
        .map(|index| u8::from_str_radix(&expected[index..index + 2], 16))
        .collect::<Result<Vec<_>, _>>()?;
    assert_eq!(session.update(0.01, &state)?, expected.len());
    let mut received = vec![0; expected.len()];
    peer.read_exact(&mut received)?;
    assert_eq!(received, expected);
    assert!(Arc::ptr_eq(&state.symbols.borrow(), &state.changed));
    Ok(())
}

#[test]
fn one_input_batch_observes_a_conversion_policy_changed_by_its_first_gesture()
-> Result<(), Box<dyn Error>> {
    let state = CultureState {
        symbols: RefCell::new(Arc::new(NumberSymbols::default())),
        changed: Arc::new(NumberSymbols {
            negative_sign: "--".into(),
            ..NumberSymbols::default()
        }),
        button_name: "switch",
        positive_sign: "+".into(),
    };
    let (mut peer, slave) = serialport::TTYPort::pair()?;
    let mut settings = SerialSettings::new(slave.name().ok_or("missing slave path")?.into());
    settings.dtr = None;
    settings.rts = None;
    let mut session = FixedSerialSession::new(
        BlockingSerialConnection::open(&settings)?,
        [(AxisId::STROKE, 0.5)],
        TCode::new(3)?,
    )?;
    let fixture: serde_json::Value = serde_json::from_str(include_str!(
        "../../../parity/fixtures/upstream-input-live-culture.json"
    ))?;
    let original = &fixture["Cases"][0]["Steps"][0];
    assert_eq!(original["Error"], "FormatException");
    let input = original["Input"].as_str().ok_or("missing original input")?;
    peer.write_all(input.as_bytes())?;
    let deadline = Instant::now() + Duration::from_secs(1);
    while slave.bytes_to_read()? as usize != input.len() {
        if Instant::now() >= deadline {
            return Err("owned live parsing input did not reach the slave".into());
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(matches!(
        session.update(0.01, &state),
        Err(FixedSerialError::Input(InputError::Conversion(_)))
    ));
    assert!(Arc::ptr_eq(&state.symbols.borrow(), &state.changed));
    assert_eq!(
        peer.bytes_to_read()?,
        0,
        "conversion failure must precede formatting/writing"
    );
    assert!(matches!(
        session.update(0.01, &state),
        Err(FixedSerialError::Serial(SerialError::Disconnected))
    ));
    Ok(())
}

#[test]
fn fixed_body_wire_and_input_phase_match_original_traces() -> Result<(), Box<dyn Error>> {
    let mut bodies = 0;
    let mut gestures = 0;
    let symbols = Arc::new(NumberSymbols::default());
    for text in [
        include_str!("../../../parity/fixtures/upstream-output-3.json"),
        include_str!("../../../parity/fixtures/upstream-output-4.json"),
    ] {
        let fixture: Fixture = serde_json::from_str(text)?;
        for case in fixture.cases.into_iter().filter(|case| {
            matches!(
                case.name.as_str(),
                "dirty-and-enabled" | "all-and-offload" | "change-after-sampling"
            )
        }) {
            let first = case.steps.first().ok_or("empty fixture")?;
            let axes: Vec<_> = first
                .settings
                .iter()
                .map(|settings| {
                    (
                        settings.axis,
                        if settings.axis.as_bytes()[0] == b'V' {
                            0.0
                        } else {
                            0.5
                        },
                    )
                })
                .collect();
            let (mut peer, slave) = serialport::TTYPort::pair()?;
            peer.set_timeout(Duration::from_secs(1))?;
            let mut settings =
                SerialSettings::new(slave.name().ok_or("missing slave path")?.into());
            settings.dtr = None;
            settings.rts = None;
            // Retain the owned original slave only to observe input readiness;
            // it never reads bytes or participates in session output.
            let connection = BlockingSerialConnection::open(&settings)?;
            let mut session = FixedSerialSession::new(
                connection,
                axes.iter().copied(),
                TCode::new(fixture.precision)?,
            )?;
            for (index, step) in case.steps.into_iter().enumerate() {
                let state = State {
                    values: axes
                        .iter()
                        .zip(&step.values)
                        .map(|((axis, _), value)| Ok((*axis, bits(value)?)))
                        .collect::<Result<_, std::num::ParseIntError>>()?,
                    settings: RefCell::new(
                        step.settings
                            .iter()
                            .map(|settings| {
                                Ok((
                                    settings.axis,
                                    AxisOutputSettings {
                                        minimum: bits(&settings.minimum)?,
                                        maximum: bits(&settings.maximum)?,
                                        enabled: settings.enabled,
                                    },
                                ))
                            })
                            .collect::<Result<_, std::num::ParseIntError>>()?,
                    ),
                    reads: RefCell::new(Vec::new()),
                    input_axes: [axes[0].0, axes[1].0],
                    updates: FixedOutputSettings {
                        send_dirty_values_only: step.send_dirty_values_only,
                        offload_elapsed_time: step.offload_elapsed_time,
                        additional_elapsed_ms: 0.0,
                    },
                    input_count: RefCell::new(0),
                    symbols: symbols.clone(),
                };
                if step.change_after_sampling {
                    peer.write_all(b"#apply:1\n")?;
                    let deadline = Instant::now() + Duration::from_secs(1);
                    while slave.bytes_to_read()? != 9 {
                        if Instant::now() >= deadline {
                            return Err("owned input did not reach the slave".into());
                        }
                        std::thread::sleep(Duration::from_millis(1));
                    }
                }
                let expected = step.writes.concat();
                let length = session.update(bits(&step.elapsed)?, &state)?;
                assert_eq!(
                    length,
                    expected.len(),
                    "{} precision {} step {index}",
                    case.name,
                    fixture.precision
                );
                let mut received = vec![0; length];
                peer.read_exact(&mut received)?;
                assert_eq!(
                    received,
                    expected.as_bytes(),
                    "{} precision {} step {index}",
                    case.name,
                    fixture.precision
                );
                assert_eq!(*state.reads.borrow(), step.reads);
                assert_eq!(
                    *state.input_count.borrow(),
                    usize::from(step.change_after_sampling)
                );
                bodies += 1;
                gestures += *state.input_count.borrow();
            }
            drop(session);
            drop(slave);
            let mut tail = [0; 1];
            match peer.read(&mut tail) {
                Err(error)
                    if matches!(
                        error.kind(),
                        io::ErrorKind::BrokenPipe | io::ErrorKind::Other
                    ) => {}
                Ok(0) => {}
                result => {
                    return Err(
                        format!("unexpected output after the final frame: {result:?}").into(),
                    );
                }
            }
        }
    }
    assert_eq!(bodies, 768);
    assert_eq!(gestures, 256);
    Ok(())
}
