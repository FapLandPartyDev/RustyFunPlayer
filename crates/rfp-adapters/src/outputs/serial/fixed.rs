//! One original fixed-update body. Scheduling, connection status and lifetime
//! belong to the target owner; this state is fresh after each connection's sync.

use std::{convert::Infallible, time::Instant};

use rfp_core::{
    axis::AxisId,
    output::{DuplicateOutputAxis, OutputError, PolledEncoding, PolledMotion, TCodeOutput},
    tcode::{
        TCode,
        input::{InputError, InputProcessor},
    },
};

use super::{BlockingSerialConnection, FixedSerialState, SerialError};
use crate::{
    outputs::{
        tcode_device::DeviceControl, tcode_ramp::TimedRamp, tcode_session::FixedAxes,
        tcode_worker::PolledOutputState,
    },
    playback::PolledEvent,
};

#[derive(Debug, thiserror::Error)]
pub enum FixedSerialError<E: std::error::Error> {
    #[error(transparent)]
    Serial(#[from] SerialError),
    #[error("serial value sampling failed: {0}")]
    Sample(#[source] OutputError<E>),
    #[error("serial input processing failed: {0}")]
    Input(#[source] InputError<E>),
    #[error("serial frame preparation failed: {0}")]
    Prepare(#[source] OutputError<Infallible>),
}

#[derive(Debug)]
pub struct FixedSerialSession {
    connection: BlockingSerialConnection,
    output: TCodeOutput,
    input: InputProcessor,
    bytes: Vec<u8>,
    text: String,
    device: DeviceControl,
    usable: bool,
}

impl FixedSerialSession {
    pub fn check_connected(&self) -> Result<(), SerialError> {
        self.connection.check_connected()
    }
    /// Call after open, Connected publication and the awaited synchronization
    /// request. Both dirty caches and parser history begin fresh at this point.
    pub fn new(
        connection: BlockingSerialConnection,
        axes: impl IntoIterator<Item = (AxisId, f64)>,
        encoder: TCode,
    ) -> Result<Self, DuplicateOutputAxis> {
        Ok(Self {
            connection,
            output: TCodeOutput::new(axes, encoder)?,
            input: InputProcessor::default(),
            bytes: Vec::new(),
            text: String::new(),
            device: DeviceControl::default(),
            usable: true,
        })
    }

    /// Sample/map all axes, acquire one bounded input batch, synchronously
    /// publish its gestures, format, write, then re-enumerate enabled axes for
    /// acknowledgment. A failure ends this session; do not retry its caches.
    /// The owner updates statistics and sleeps after every successful body,
    /// including a body returning zero bytes.
    pub fn update<S: FixedSerialState>(
        &mut self,
        elapsed: f64,
        state: &S,
    ) -> Result<usize, FixedSerialError<S::Error>> {
        if !self.usable {
            return Err(SerialError::Disconnected.into());
        }
        self.usable = false;
        self.output
            .sample_values_with_ranges(|axis| state.value(axis), |axis| state.range(axis))
            .map_err(FixedSerialError::Sample)?;
        // Replies already received count before a request times out.
        self.read_input(state)?;
        if self.service_device(state)?.is_some() {
            self.output.forget_sent();
        }
        let settings = state.update_settings();
        let symbols = state.output_symbols();
        let sends = FixedAxes::new(state, self.device.stop_pending());
        if sends.stopped() {
            self.output
                .sample_values_with_ranges(
                    |axis| sends.value(state, axis),
                    |axis| state.range(axis),
                )
                .map_err(FixedSerialError::Sample)?;
        }
        let frame = self
            .output
            .prepare_fixed_ascii_with_enabled(elapsed, settings, &symbols, |axis| {
                sends.prepare(state, axis)
            })
            .map_err(FixedSerialError::Prepare)?;
        let length = frame.len();
        // Stop all may arrive until the frame's first byte leaves; the worker
        // then closes with `DSTOP` instead.
        if length != 0 {
            if !self
                .connection
                .write_current(frame.as_bytes(), || !state.halted())?
            {
                self.output.discard_fixed();
                self.usable = true;
                return Ok(0);
            }
            self.output
                .acknowledge_fixed_with_enabled(|axis| sends.acknowledge(state, axis));
        }
        self.usable = true;
        Ok(length)
    }

    pub(crate) fn read_input<S: FixedSerialState>(
        &mut self,
        state: &S,
    ) -> Result<(), FixedSerialError<S::Error>> {
        if self.connection.bytes_to_read()? > 0 {
            self.connection
                .read_existing_ascii(&mut self.bytes, &mut self.text)?;
            self.device.receive(&self.text, state);
            self.input
                .parse_with_integer(
                    &self.text,
                    |text| state.parse_input_integer(text),
                    |gesture| state.publish(gesture),
                )
                .map_err(FixedSerialError::Input)?;
        }
        Ok(())
    }

    /// Negotiate before the first polled move: TCode v0.4 firmware answers
    /// the version request, older firmware stays linear.
    pub(crate) fn request_tcode_version(&mut self) {
        self.device.negotiate();
    }

    pub(crate) fn tempest_v04(&mut self) -> Option<bool> {
        self.device.v04()
    }

    /// Write due device commands. Returns when a `DSTOP` that stopped the
    /// device began to be written.
    pub(crate) fn service_device<S: FixedSerialState>(
        &mut self,
        state: &S,
    ) -> Result<Option<Instant>, SerialError> {
        let connection = &mut self.connection;
        self.device.service(state, |line| {
            connection
                .write(format!("{line}\n").as_bytes())
                .map(|()| true)
        })
    }

    /// Stop the device as the output closes, as pausing would, when the
    /// user chose to stop it on pause or stopped everything. A connection
    /// that left a frame incomplete refuses the write, so `DSTOP` never
    /// completes it. A write fails here mostly because the port is gone, so
    /// that is only logged for debugging.
    pub(crate) fn stop_on_close(&mut self, state: &impl FixedSerialState) {
        if state.stop_on_close()
            && let Err(error) = self.connection.write_after_stop(b"DSTOP\n")
        {
            log::debug!("Could not stop the device as its output closed: {error}");
        }
    }

    /// Whether a `DSTOP` awaits its answer; motion waits meanwhile.
    pub(crate) fn device_stop_pending(&self) -> bool {
        self.device.stop_pending()
    }

    /// Bound a ramp after a `DSTOP` whose write began at `stopped`. It
    /// reaches the device after that, within the time since, the wire delay
    /// and one more write timeout.
    pub(crate) fn freeze_ramp(&self, ramp: &mut Option<TimedRamp>, stopped: Instant) {
        let wire_delay = self.connection.estimated_wire_delay(6);
        let wait = self
            .connection
            .frame_timeout()
            .map_or(f64::INFINITY, |limit| limit.as_secs_f64());
        if let Some(ramp) = ramp {
            let since = stopped.elapsed().as_secs_f64();
            ramp.freeze(stopped, since + wire_delay + wait);
        }
    }

    pub(crate) fn write_event<S: PolledOutputState>(
        &mut self,
        event: PolledEvent,
        motion: PolledMotion,
        ramp: &mut Option<TimedRamp>,
        state: &S,
        is_current: impl Fn() -> bool,
    ) -> Result<usize, FixedSerialError<S::Error>> {
        let settings = self
            .output
            .settings_mut(event.axis)
            .ok_or_else(|| FixedSerialError::Prepare(OutputError::UnknownAxis(event.axis)))?;
        let range = state.range(event.axis);
        let additional_ms = state.additional_duration_ms();
        (settings.minimum, settings.maximum) = range;
        settings.enabled = state.enabled(event.axis);
        let now = Instant::now();
        // One axis, at most four positions, two 32-bit values and a newline.
        let wire_delay = self.connection.estimated_wire_delay(32);
        let wait = self
            .connection
            .frame_timeout()
            .map_or(f64::INFINITY, |limit| limit.as_secs_f64());
        let commanded = ramp
            .as_ref()
            .map(|ramp| ramp.position(now, wire_delay + wait));
        let frame = self
            .output
            .prepare_polled_ascii(
                event.axis,
                event.movement,
                commanded,
                PolledEncoding {
                    additional_ms,
                    motion,
                    symbols: &state.output_symbols(),
                },
            )
            .map_err(FixedSerialError::Prepare)?;
        let Some(frame) = frame else {
            return Ok(0);
        };
        if !self.connection.write_current(frame.data.as_bytes(), || {
            is_current()
                && state.enabled(event.axis)
                && state.range(event.axis) == range
                && state.additional_duration_ms() == additional_ms
        })? {
            return Ok(0);
        }
        *ramp = Some(TimedRamp::new(&frame, now, wire_delay));
        Ok(frame.data.len())
    }
}
