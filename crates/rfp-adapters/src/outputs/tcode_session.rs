//! One TCode output session over a byte, datagram or message transport.
//!
//! The session samples, prepares and acknowledges frames; the transport
//! supplies only its peer check, input and writes. Serial keeps its own
//! session because it also owns ASCII culture symbols, protocol probing and
//! timed ramps.

use std::{
    convert::Infallible,
    error::Error,
    fmt,
    time::{Duration, Instant},
};

use rfp_core::{
    axis::AxisId,
    output::{
        DuplicateOutputAxis, OutputError, PolledEncoding, PolledFrame, PolledMotion, TCodeOutput,
    },
    tcode::{TCode, input::InputError},
};

use crate::{
    outputs::{
        tcode_device::{DeviceControl, STOP_ATTEMPTS, STOP_RETRY},
        tcode_worker::{FixedOutputState, PolledOutputState},
    },
    playback::PolledEvent,
};

/// How often closing checks for the answer to its `DSTOP`.
const STOP_REPLY_POLL: Duration = Duration::from_millis(5);

pub(crate) enum PolledReadiness {
    Pending,
    Ready { motion: PolledMotion },
    Closed,
}

/// Transport-specific steps of a [`TCodeSession`].
pub(crate) trait TCodeTransport: Sized {
    type Error: Error;

    /// Message prefixes that keep each transport's original error text for
    /// the session's own steps. A transport that parses peer input names its
    /// prefix where it reports [`SessionError::Input`].
    const SAMPLE_FAILED: &'static str;
    const PREPARE_FAILED: &'static str;
    /// Validate axes before announcing the connection, so an unusable
    /// configuration never reports a connected transport.
    const VALIDATE_BEFORE_CONNECTING: bool = false;

    /// Observe the peer and publish its input before every frame.
    fn receive<S: FixedOutputState>(
        &mut self,
        state: &S,
    ) -> Result<(), SessionError<Self, S::Error>>;

    /// Polled readiness before every event wait.
    fn poll_ready<S: FixedOutputState>(&mut self, state: &S) -> Result<PolledReadiness, String> {
        match self.receive(state) {
            Ok(()) => Ok(PolledReadiness::Ready {
                motion: PolledMotion::Linear,
            }),
            Err(SessionError::Transport(error)) if Self::is_closed(&error) => {
                Ok(PolledReadiness::Closed)
            }
            Err(error) => Err(error.to_string()),
        }
    }

    /// Write a complete fixed frame. `false` reports a transient loss; the
    /// session then discards the frame instead of acknowledging it.
    fn send_fixed(&mut self, frame: &str) -> Result<bool, Self::Error>;

    /// Write a complete fixed frame unless `halted` holds before its first
    /// byte, which also reports `false`.
    fn send_fixed_unless(
        &mut self,
        frame: &str,
        halted: impl Fn() -> bool,
    ) -> Result<bool, Self::Error> {
        if halted() {
            return Ok(false);
        }
        self.send_fixed(frame)
    }

    /// Write a polled frame unless `is_current` fails before its first byte.
    fn send_current(
        &mut self,
        frame: &str,
        is_current: impl Fn() -> bool,
    ) -> Result<bool, Self::Error>;

    /// Whether the error is the peer's orderly close rather than a failure.
    fn is_closed(_error: &Self::Error) -> bool {
        false
    }

    /// Whether the peer's replies reach [`Self::take_replies`]. Only then
    /// can the session ask for its TCode version or saved ranges.
    fn replies(&self) -> bool {
        false
    }

    /// Append device text received since the last call.
    fn take_replies(&mut self, _text: &mut String) {}

    fn finish(self) -> Result<(), Self::Error> {
        Ok(())
    }
}

pub(crate) enum SessionError<T: TCodeTransport, E> {
    Transport(T::Error),
    Sample(OutputError<E>),
    Input {
        /// The transport's message prefix.
        context: &'static str,
        error: InputError<E>,
    },
    Prepare(OutputError<Infallible>),
}

impl<T: TCodeTransport, E: fmt::Debug> fmt::Debug for SessionError<T, E> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Transport(error) => formatter.debug_tuple("Transport").field(error).finish(),
            Self::Sample(error) => formatter.debug_tuple("Sample").field(error).finish(),
            Self::Input { context, error } => formatter
                .debug_struct("Input")
                .field("context", context)
                .field("error", error)
                .finish(),
            Self::Prepare(error) => formatter.debug_tuple("Prepare").field(error).finish(),
        }
    }
}

impl<T: TCodeTransport, E: fmt::Display> fmt::Display for SessionError<T, E> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Transport(error) => fmt::Display::fmt(error, formatter),
            Self::Sample(error) => write!(formatter, "{}: {error}", T::SAMPLE_FAILED),
            Self::Input { context, error } => write!(formatter, "{context}: {error}"),
            Self::Prepare(error) => write!(formatter, "{}: {error}", T::PREPARE_FAILED),
        }
    }
}

impl<T, E> Error for SessionError<T, E>
where
    T: TCodeTransport,
    E: Error + 'static,
{
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Transport(error) => error.source(),
            Self::Sample(error) => Some(error),
            Self::Input { error, .. } => Some(error),
            Self::Prepare(error) => Some(error),
        }
    }
}

pub(crate) struct TCodeSession<T> {
    pub(crate) transport: T,
    output: TCodeOutput,
    device: DeviceControl,
    replies: String,
    /// A write failed, possibly after part of a frame went out.
    failed: bool,
}

impl<T: TCodeTransport> TCodeSession<T> {
    pub(crate) fn new(
        transport: T,
        axes: impl IntoIterator<Item = (AxisId, f64)>,
        encoder: TCode,
    ) -> Result<Self, DuplicateOutputAxis> {
        Ok(Self {
            transport,
            output: TCodeOutput::new(axes, encoder)?,
            device: DeviceControl::default(),
            replies: String::new(),
            failed: false,
        })
    }

    /// Sample, receive, then format and send. An error ends the worker
    /// without acknowledging an unsent frame.
    pub(crate) fn update<S: FixedOutputState>(
        &mut self,
        elapsed: f64,
        state: &S,
    ) -> Result<usize, SessionError<T, S::Error>> {
        self.output
            .sample_values_with_ranges(|axis| state.value(axis), |axis| state.range(axis))
            .map_err(SessionError::Sample)?;
        let received = self.transport.receive(state);
        if let Err(SessionError::Transport(_)) = &received {
            // The peer is gone, so closing does not try to stop it.
            self.failed = true;
        }
        received?;
        self.receive_replies(state);
        if self.service_device(state)?.is_some() {
            self.output.forget_sent();
        }
        let sends = FixedAxes::new(state, self.device.stop_pending());
        if sends.stopped() {
            self.output
                .sample_values_with_ranges(
                    |axis| sends.value(state, axis),
                    |axis| state.range(axis),
                )
                .map_err(SessionError::Sample)?;
        }
        let frame = self
            .output
            .prepare_fixed_with_enabled(elapsed, state.update_settings(), |axis| {
                sends.prepare(state, axis)
            })
            .map_err(SessionError::Prepare)?;
        if frame.is_empty() {
            return Ok(0);
        }
        // Stop all may arrive until the frame's first byte leaves; the worker
        // then closes with `DSTOP` instead.
        let written = frame.len();
        let sent = self.transport.send_fixed_unless(frame, || state.halted());
        if !self.written(sent)? {
            self.output.discard_fixed();
            return Ok(0);
        }
        self.output
            .acknowledge_fixed_with_enabled(|axis| sends.acknowledge(state, axis));
        Ok(written)
    }

    /// The transport's polled readiness. A closed or failed peer is not sent
    /// a closing `DSTOP`.
    pub(crate) fn poll_ready(
        &mut self,
        state: &impl FixedOutputState,
    ) -> Result<PolledReadiness, String> {
        let readiness = self.transport.poll_ready(state);
        if !matches!(
            readiness,
            Ok(PolledReadiness::Ready { .. } | PolledReadiness::Pending)
        ) {
            self.failed = true;
        }
        readiness
    }

    /// Whether a `DSTOP` awaits its answer; motion waits meanwhile.
    pub(crate) fn device_stop_pending(&self) -> bool {
        self.device.stop_pending()
    }

    /// Ask for the peer's TCode version before the first polled move.
    pub(crate) fn negotiate(&mut self) {
        if self.transport.replies() {
            self.device.negotiate();
        }
    }

    /// The negotiated motion, or `None` while the version reply is pending.
    /// Without a delivery receipt, TCode v0.4 moves use ease modifiers.
    pub(crate) fn motion(&mut self) -> Option<PolledMotion> {
        self.device.v04().map(|v04| {
            if v04 {
                PolledMotion::Eased
            } else {
                PolledMotion::Linear
            }
        })
    }

    pub(crate) fn receive_replies(&mut self, state: &impl FixedOutputState) {
        self.transport.take_replies(&mut self.replies);
        if !self.replies.is_empty() {
            self.device.receive(&self.replies, state);
            self.replies.clear();
        }
    }

    /// Write due device commands. Returns when a `DSTOP` that stopped the
    /// device began to be written.
    pub(crate) fn service_device<S: FixedOutputState>(
        &mut self,
        state: &S,
    ) -> Result<Option<Instant>, SessionError<T, S::Error>> {
        let transport = &mut self.transport;
        let serviced = self
            .device
            .service(state, |line| transport.send_fixed(&format!("{line}\n")));
        self.written(serviced)
    }

    /// Note a failed write, which ends the session.
    fn written<V, E>(&mut self, result: Result<V, T::Error>) -> Result<V, SessionError<T, E>> {
        result.map_err(|error| {
            self.failed = true;
            SessionError::Transport(error)
        })
    }

    /// These transports cannot report when the peer applies a move, so each
    /// frame is hard-limited for an unknown origin.
    pub(crate) fn write_event<S: PolledOutputState>(
        &mut self,
        event: PolledEvent,
        motion: PolledMotion,
        state: &S,
        is_current: impl Fn() -> bool,
    ) -> Result<usize, SessionError<T, S::Error>> {
        let Some((frame, settings)) =
            prepare_unconfirmed_frame(&mut self.output, event, motion, state)
                .map_err(SessionError::Prepare)?
        else {
            return Ok(0);
        };
        let length = frame.data.len();
        let sent = self
            .transport
            .send_current(frame.data, || is_current() && settings.is_current(state));
        Ok(if self.written(sent)? { length } else { 0 })
    }

    /// Stop the device as the output closes, as pausing would, when the
    /// user chose to stop it on pause or stopped everything. Like a pause, an
    /// unsent or unanswered `DSTOP` is tried again, within `STOP_ATTEMPTS`
    /// retry intervals.
    pub(crate) fn stop_on_close(&mut self, state: &impl FixedOutputState) {
        // A failed write can leave part of a frame, which `DSTOP` would
        // complete into a move instead.
        if !state.stop_on_close() || self.failed {
            return;
        }
        let mut delivered = false;
        for _ in 0..STOP_ATTEMPTS {
            match self.transport.send_fixed("DSTOP\n") {
                Ok(true) => delivered = true,
                Ok(false) => {
                    std::thread::sleep(STOP_RETRY);
                    continue;
                }
                // A closed connection, such as one retired with unsent motion
                // queued, cannot take `DSTOP`.
                Err(error) if T::is_closed(&error) => {
                    log::debug!("Could not stop the device as its output closed: {error}");
                    return;
                }
                Err(error) => {
                    log::warn!("Could not stop the device as its output closed: {error}");
                    return;
                }
            }
            if !self.transport.replies() {
                return;
            }
            self.device.stop_sent();
            let deadline = Instant::now() + STOP_RETRY;
            while Instant::now() < deadline {
                if let Err(SessionError::Transport(_)) = self.transport.receive(state) {
                    // The peer closed while answering; nothing more reaches it.
                    return;
                }
                self.receive_replies(state);
                if self.device.stop_acknowledged() {
                    return;
                }
                std::thread::sleep(STOP_REPLY_POLL);
            }
        }
        if delivered {
            log::debug!("The device did not answer DSTOP as its output closed");
        } else {
            log::warn!("Could not stop the device as its output closed: DSTOP was not sent");
        }
    }

    pub(crate) fn finish(self) -> Result<(), T::Error> {
        self.transport.finish()
    }
}

/// The axes one fixed frame carries. While `DSTOP` holds a paused device,
/// only homing moves it: any other value, even an unchanged one, would undo
/// the stop. Vibration stays silent, since `DSTOP` already zeroed it and its
/// homing ramp would only restart it. Nothing moves while a stop is in
/// progress, so motion never starts before `DSTOP` left and a resend cannot
/// cut a homing move short. The session forgets its sent values at the stop,
/// so every axis is sent again when playback resumes.
///
/// The pause is decided once per frame. While stopped, each axis's homing
/// and its value come from one playback state, read once, so a seek is never
/// sent as homing, and acknowledging covers exactly the prepared axes even
/// when playback resumes or an axis is enabled during the write.
pub(crate) struct FixedAxes {
    stopped: bool,
    stop_pending: bool,
    homing: std::cell::RefCell<Vec<(AxisId, Option<f64>)>>,
    sent: std::cell::RefCell<Vec<AxisId>>,
}

impl FixedAxes {
    pub(crate) fn new(state: &impl FixedOutputState, stop_pending: bool) -> Self {
        Self {
            stopped: state.stop_on_pause() && !state.playing(),
            stop_pending,
            homing: std::cell::RefCell::default(),
            sent: std::cell::RefCell::default(),
        }
    }

    /// Whether a paused device is held by `DSTOP`, so the frame needs the
    /// values from [`Self::value`].
    pub(crate) fn stopped(&self) -> bool {
        self.stopped
    }

    fn homing(&self, state: &impl FixedOutputState, axis: AxisId) -> Option<f64> {
        if let Some(&(_, value)) = self.homing.borrow().iter().find(|(id, _)| *id == axis) {
            return value;
        }
        let value = state.homing(axis);
        self.homing.borrow_mut().push((axis, value));
        value
    }

    /// The value a stopped frame samples: the homing value, read with the
    /// homing state, or the live value of an axis it will not carry.
    pub(crate) fn value<S: FixedOutputState>(
        &self,
        state: &S,
        axis: AxisId,
    ) -> Result<f64, S::Error> {
        self.homing(state, axis)
            .map_or_else(|| state.value(axis), Ok)
    }

    /// Whether the frame being prepared carries `axis`.
    pub(crate) fn prepare(&self, state: &impl FixedOutputState, axis: AxisId) -> bool {
        if !self.stopped {
            return state.enabled(axis);
        }
        let sent = !self.stop_pending
            && axis.as_bytes()[0] != b'V'
            && self.homing(state, axis).is_some()
            && state.enabled(axis);
        if sent {
            self.sent.borrow_mut().push(axis);
        }
        sent
    }

    /// Whether the written frame carried `axis`, as [`Self::prepare`] decided.
    pub(crate) fn acknowledge(&self, state: &impl FixedOutputState, axis: AxisId) -> bool {
        if self.stopped {
            self.sent.borrow().contains(&axis)
        } else {
            state.enabled(axis)
        }
    }
}

struct PolledFrameSettings {
    axis: AxisId,
    range: (f64, f64),
    additional_ms: f64,
}

impl PolledFrameSettings {
    fn is_current(&self, state: &impl PolledOutputState) -> bool {
        state.enabled(self.axis)
            && state.range(self.axis) == self.range
            && state.additional_duration_ms() == self.additional_ms
    }
}

/// Encode for an unknown physical origin. These transports cannot tell when
/// the peer applies a command, so every frame must be safe from either endpoint.
fn prepare_unconfirmed_frame<'a>(
    output: &'a mut TCodeOutput,
    event: PolledEvent,
    motion: PolledMotion,
    state: &impl PolledOutputState,
) -> Result<Option<(PolledFrame<'a>, PolledFrameSettings)>, OutputError<Infallible>> {
    let settings = output
        .settings_mut(event.axis)
        .ok_or(OutputError::UnknownAxis(event.axis))?;
    let range = state.range(event.axis);
    let additional_ms = state.additional_duration_ms();
    (settings.minimum, settings.maximum) = range;
    settings.enabled = state.enabled(event.axis);
    let frame = output.prepare_polled_ascii(
        event.axis,
        event.movement,
        None,
        PolledEncoding {
            additional_ms,
            motion,
            symbols: &state.output_symbols(),
        },
    )?;
    Ok(frame.map(|frame| {
        (
            frame,
            PolledFrameSettings {
                axis: event.axis,
                range,
                additional_ms,
            },
        )
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::FixedState;

    #[derive(Debug, thiserror::Error)]
    #[error("lossy transport failed")]
    struct Never;

    /// Records every fixed frame and reports it delivered only when `deliver`.
    #[derive(Default)]
    struct Lossy {
        frames: Vec<String>,
        deliver: bool,
        /// Device text the session reads on its next update.
        replies: String,
    }

    impl TCodeTransport for Lossy {
        type Error = Never;

        const SAMPLE_FAILED: &'static str = "sampling failed";
        const PREPARE_FAILED: &'static str = "preparation failed";

        fn receive<S: FixedOutputState>(
            &mut self,
            _state: &S,
        ) -> Result<(), SessionError<Self, S::Error>> {
            Ok(())
        }

        fn send_fixed(&mut self, frame: &str) -> Result<bool, Never> {
            self.frames.push(frame.to_owned());
            Ok(self.deliver)
        }

        fn send_current(
            &mut self,
            _frame: &str,
            _is_current: impl Fn() -> bool,
        ) -> Result<bool, Never> {
            Ok(false)
        }

        fn replies(&self) -> bool {
            true
        }

        fn take_replies(&mut self, text: &mut String) {
            text.push_str(&std::mem::take(&mut self.replies));
        }
    }

    /// Updates until the stop retry interval has passed.
    fn after_stop_retry(
        session: &mut TCodeSession<Lossy>,
        state: &FixedState,
    ) -> Result<(), Box<dyn std::error::Error>> {
        std::thread::sleep(STOP_RETRY + std::time::Duration::from_millis(10));
        session.update(0.01, state)?;
        Ok(())
    }

    #[test]
    fn an_unanswered_stop_is_resent_until_the_device_answers()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut session =
            TCodeSession::new(Lossy::default(), [(AxisId::STROKE, 0.5)], TCode::new(4)?)?;
        session.transport.deliver = true;
        let mut state = FixedState::new(0.8);
        state.stop_on_pause = true;
        session.update(0.01, &state)?;
        state.playing.set(false);
        session.update(0.01, &state)?;
        after_stop_retry(&mut session, &state)?;
        session.transport.replies = "STOP\r\n".into();
        after_stop_retry(&mut session, &state)?;
        after_stop_retry(&mut session, &state)?;
        assert_eq!(session.transport.frames, ["L07999\n", "DSTOP\n", "DSTOP\n"]);

        // A silent device gets three attempts.
        state.playing.set(true);
        session.update(0.01, &state)?;
        state.playing.set(false);
        session.transport.frames.clear();
        for _ in 0..4 {
            after_stop_retry(&mut session, &state)?;
        }
        assert_eq!(session.transport.frames, ["DSTOP\n"; 3]);
        Ok(())
    }

    #[test]
    fn homing_waits_for_the_stop_answer_and_closing_stops_the_device()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut session =
            TCodeSession::new(Lossy::default(), [(AxisId::STROKE, 0.5)], TCode::new(4)?)?;
        session.transport.deliver = true;
        let mut state = FixedState::new(0.8);
        state.stop_on_pause = true;
        session.update(0.01, &state)?;
        state.playing.set(false);
        session.update(0.01, &state)?;
        // Homing waits, so resending an unanswered `DSTOP` cannot cut it short.
        state.homing.set(true);
        state.value.set(0.5);
        session.update(0.01, &state)?;
        session.transport.replies = "STOP\r\n".into();
        session.update(0.01, &state)?;
        // Closing sends `DSTOP` and returns once the device answers.
        session.transport.replies = "STOP\r\n".into();
        session.stop_on_close(&state);
        assert_eq!(
            session.transport.frames,
            ["L07999\n", "DSTOP\n", "L05000\n", "DSTOP\n"]
        );
        Ok(())
    }

    #[test]
    fn closing_retries_an_unanswered_stop_and_skips_a_broken_connection()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut session =
            TCodeSession::new(Lossy::default(), [(AxisId::STROKE, 0.5)], TCode::new(4)?)?;
        let mut state = FixedState::new(0.8);
        state.stop_on_pause = true;
        // Unsent, then sent but unanswered: three attempts in all.
        session.transport.deliver = false;
        session.stop_on_close(&state);
        assert_eq!(session.transport.frames, ["DSTOP\n"; 3]);
        session.transport.frames.clear();
        session.transport.deliver = true;
        session.stop_on_close(&state);
        assert_eq!(session.transport.frames, ["DSTOP\n"; 3]);
        // After a failed write, `DSTOP` could complete a partial frame.
        session.transport.frames.clear();
        session.failed = true;
        session.stop_on_close(&state);
        state.stop_on_pause = false;
        session.failed = false;
        session.stop_on_close(&state);
        assert!(session.transport.frames.is_empty());
        // Stop all stops the device even when pausing does not.
        state.halt.set(true);
        session.transport.deliver = true;
        session.transport.replies = "STOP\r\n".into();
        session.stop_on_close(&state);
        assert_eq!(session.transport.frames, ["DSTOP\n"]);
        Ok(())
    }

    #[test]
    fn motion_waits_until_an_unsent_stop_has_left() -> Result<(), Box<dyn std::error::Error>> {
        let mut session =
            TCodeSession::new(Lossy::default(), [(AxisId::STROKE, 0.5)], TCode::new(4)?)?;
        session.transport.deliver = true;
        let mut state = FixedState::new(0.8);
        state.stop_on_pause = true;
        session.update(0.01, &state)?;
        session.transport.frames.clear();
        // No `DSTOP` leaves, even past the attempt limit; homing must not
        // start before one does.
        state.playing.set(false);
        session.transport.deliver = false;
        session.update(0.01, &state)?;
        state.homing.set(true);
        state.value.set(0.5);
        session.update(0.01, &state)?;
        for _ in 0..STOP_ATTEMPTS {
            after_stop_retry(&mut session, &state)?;
        }
        session.transport.deliver = true;
        after_stop_retry(&mut session, &state)?;
        session.transport.replies = "STOP\r\n".into();
        session.update(0.01, &state)?;
        assert_eq!(
            session.transport.frames,
            [
                "DSTOP\n", "DSTOP\n", "DSTOP\n", "DSTOP\n", "DSTOP\n", "L05000\n"
            ]
        );
        Ok(())
    }

    #[test]
    fn enabling_stop_on_pause_while_paused_stops_the_device()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut session =
            TCodeSession::new(Lossy::default(), [(AxisId::STROKE, 0.5)], TCode::new(4)?)?;
        session.transport.deliver = true;
        let mut state = FixedState::new(0.8);
        state.playing.set(false);
        session.update(0.01, &state)?;
        state.stop_on_pause = true;
        session.transport.replies = "STOP\r\n".into();
        session.update(0.01, &state)?;
        assert_eq!(session.transport.frames, ["L07999\n", "DSTOP\n"]);
        Ok(())
    }

    #[test]
    fn a_halted_output_sends_no_frame_and_closes_with_a_stop()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut session =
            TCodeSession::new(Lossy::default(), [(AxisId::STROKE, 0.5)], TCode::new(4)?)?;
        session.transport.deliver = true;
        let mut state = FixedState::new(0.8);
        // Stop all arrives while the frame is prepared, after the worker
        // last looked.
        state.halt_on_sample = true;
        assert_eq!(session.update(0.01, &state)?, 0);
        session.transport.replies = "STOP\r\n".into();
        session.stop_on_close(&state);
        assert_eq!(session.transport.frames, ["DSTOP\n"]);
        // The withheld value stays dirty for a later connection.
        state.halt_on_sample = false;
        state.halt.set(false);
        session.update(0.01, &state)?;
        assert_eq!(session.transport.frames, ["DSTOP\n", "L07999\n"]);
        Ok(())
    }

    #[test]
    fn a_lost_fixed_frame_is_discarded_and_resent_until_delivered()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut session =
            TCodeSession::new(Lossy::default(), [(AxisId::STROKE, 0.5)], TCode::new(4)?)?;
        let state = FixedState::new(0.8);
        // An undelivered frame counts no bytes and keeps its dirty value.
        assert_eq!(session.update(0.01, &state)?, 0);
        assert_eq!(session.update(0.01, &state)?, 0);
        session.transport.deliver = true;
        assert_eq!(session.update(0.01, &state)?, "L07999\n".len());
        // The delivered frame is acknowledged, so the unchanged value is clean.
        assert_eq!(session.update(0.01, &state)?, 0);
        assert_eq!(session.transport.frames, ["L07999\n"; 3]);
        Ok(())
    }

    #[test]
    fn a_lost_stop_is_resent_and_only_homing_moves_the_stopped_device()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut session =
            TCodeSession::new(Lossy::default(), [(AxisId::STROKE, 0.5)], TCode::new(4)?)?;
        session.transport.deliver = true;
        let mut state = FixedState::new(0.8);
        state.stop_on_pause = true;
        // Every value is sent while playing.
        state.send_dirty_values_only = false;
        session.update(0.01, &state)?;
        session.update(0.01, &state)?;
        assert_eq!(session.transport.frames, ["L07999\n"; 2]);
        session.transport.frames.clear();
        state.playing.set(false);
        session.transport.deliver = false;
        session.update(0.01, &state)?;
        session.transport.deliver = true;
        after_stop_retry(&mut session, &state)?;
        // Neither an unchanged value nor a seek or provider change moves it.
        session.transport.replies = "STOP\r\n".into();
        session.update(0.01, &state)?;
        state.value.set(0.6);
        session.update(0.01, &state)?;
        // Homing does.
        state.homing.set(true);
        state.value.set(0.5);
        session.update(0.01, &state)?;
        assert_eq!(session.transport.frames, ["DSTOP\n", "DSTOP\n", "L05000\n"]);
        Ok(())
    }

    #[test]
    fn resuming_after_a_stop_sends_every_value_again() -> Result<(), Box<dyn std::error::Error>> {
        let mut session =
            TCodeSession::new(Lossy::default(), [(AxisId::STROKE, 0.5)], TCode::new(4)?)?;
        session.transport.deliver = true;
        let mut state = FixedState::new(0.8);
        state.stop_on_pause = true;
        session.update(0.01, &state)?;
        state.playing.set(false);
        session.update(0.01, &state)?;
        // The unchanged value was cleared by the stop, so resuming resends it
        // until a frame carrying it is delivered.
        state.playing.set(true);
        session.transport.deliver = false;
        session.update(0.01, &state)?;
        session.transport.deliver = true;
        session.update(0.01, &state)?;
        session.update(0.01, &state)?;
        assert_eq!(
            session.transport.frames,
            ["L07999\n", "DSTOP\n", "L07999\n", "L07999\n"]
        );
        Ok(())
    }

    #[test]
    fn session_errors_keep_each_transports_message_prefixes() {
        let error = SessionError::<Lossy, std::io::Error>::Input {
            context: "UDP input processing failed",
            error: InputError::Conversion(std::io::Error::other("bad")),
        };
        assert_eq!(
            error.to_string(),
            "UDP input processing failed: input integer conversion failed: bad"
        );
        assert!(error.source().is_some());
        let error = SessionError::<Lossy, std::io::Error>::Transport(Never);
        assert_eq!(error.to_string(), "lossy transport failed");
    }
}
