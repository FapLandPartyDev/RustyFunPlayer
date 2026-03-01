//! Connection-owned operations for the original fixed-update serial loop.
//! This port stays on its I/O worker; it is never shared with GPUI or playback.

use std::{
    io::{self, Read, Write},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use super::{DataBits, Parity, SerialError, SerialSettings, StopBits, append_ascii, port_builder};
use serialport::SerialPort;

#[cfg(unix)]
type NativePort = serialport::TTYPort;
#[cfg(windows)]
type NativePort = serialport::COMPort;

const STOP_POLL_INTERVAL: Duration = Duration::from_millis(20);
const FINISH_FRAME_ON_STOP: Duration = Duration::from_millis(250);

#[derive(Debug)]
pub struct BlockingSerialConnection {
    port: NativePort,
    read_timeout: Option<Duration>,
    write_timeout: Option<Duration>,
    stop: Option<Arc<AtomicBool>>,
    seconds_per_byte: f64,
    usable: bool,
}

impl BlockingSerialConnection {
    pub fn open(settings: &SerialSettings) -> Result<Self, SerialError> {
        let builder = port_builder(settings)?;
        // The binding's best-effort DTR setting swallows errors even for true.
        // Apply Unix pins explicitly using the original constructor policy.
        #[cfg(unix)]
        let builder = builder.preserve_dtr_on_open();
        let mut port = builder.open_native()?;
        // A blocking write syscall may outlive its preceding readiness wait.
        // Keep the syscall nonblocking so our whole-frame deadline can apply.
        #[cfg(unix)]
        port.set_nonblocking(true)?;
        #[cfg(target_os = "linux")]
        super::apply_extended_framing(&port, settings)?;
        initialize_pins(&mut port, settings)?;
        let data_bits = match settings.data_bits {
            DataBits::Five => 5,
            DataBits::Six => 6,
            DataBits::Seven => 7,
            DataBits::Eight => 8,
        };
        let stop_bits = match settings.stop_bits {
            StopBits::One => 1.0,
            StopBits::Two if cfg!(target_os = "linux") && data_bits == 5 => 1.5,
            StopBits::Two => 2.0,
        };
        let parity = i32::from(settings.parity != Parity::None || settings.stick_parity.is_some());
        let bits_per_byte = f64::from(1 + data_bits + parity) + stop_bits;
        Ok(Self {
            port,
            read_timeout: settings.read_timeout,
            write_timeout: settings.write_timeout,
            stop: None,
            seconds_per_byte: bits_per_byte / f64::from(settings.baud_rate),
            usable: true,
        })
    }

    /// Opens the port and, when the settings allow it, asks the OS for access
    /// to a device the user lacks permission for. Stopping cancels the request.
    pub(crate) fn open_with_stop(
        settings: &SerialSettings,
        stop: Arc<AtomicBool>,
    ) -> Result<Self, SerialError> {
        let connection = match Self::open(settings) {
            #[cfg(target_os = "linux")]
            Err(SerialError::Configuration(error))
                if error.kind() == serialport::ErrorKind::Io(io::ErrorKind::PermissionDenied) =>
            {
                if super::access::request(&settings.path, settings.access_prompt, &stop)? {
                    Self::open(settings)
                } else {
                    Err(SerialError::Configuration(error))
                }
            }
            result => result,
        }?;
        Ok(connection.with_stop(stop))
    }

    pub(crate) fn with_stop(mut self, stop: Arc<AtomicBool>) -> Self {
        self.stop = Some(stop);
        self
    }

    fn stopped(&self) -> bool {
        self.stop
            .as_ref()
            .is_some_and(|stop| stop.load(Ordering::Acquire))
    }

    fn wait_slice(&self, deadline: Option<Instant>) -> Result<Duration, SerialError> {
        let limit = if self.stop.is_some() {
            STOP_POLL_INTERVAL
        } else {
            Duration::from_millis(i32::MAX as u64)
        };
        match deadline {
            Some(deadline) => remaining(deadline).map(|duration| duration.min(limit)),
            None => Ok(limit),
        }
    }

    /// The Unix original exposes its native negative query result. The fixed
    /// loop tests >0 before ReadExisting; it must not turn that result into an
    /// eager input read or an invented disconnect. Windows query errors escape.
    pub fn bytes_to_read(&self) -> Result<i32, SerialError> {
        if !self.usable {
            return Err(SerialError::Disconnected);
        }
        match self.port.bytes_to_read() {
            Ok(count) => Ok(count as i32),
            #[cfg(unix)]
            Err(_) => Ok(-1),
            #[cfg(not(unix))]
            Err(error) => Err(error.into()),
        }
    }

    /// The target must report an unplug even while dirty-only output is silent.
    /// Keep this health check distinct from the historical ReadExisting count
    /// contract, whose negative Unix result is retained by component fixtures.
    pub fn check_connected(&self) -> Result<(), SerialError> {
        self.port.bytes_to_read()?;
        #[cfg(unix)]
        check_hangup(&self.port)?;
        Ok(())
    }

    pub(crate) fn estimated_wire_delay(&self, bytes: u32) -> f64 {
        let pending = self.port.bytes_to_write().unwrap_or_default();
        0.001 + (f64::from(pending) + f64::from(bytes)) * self.seconds_per_byte
    }

    /// Re-query the available count even if the caller just checked it. Read
    /// exactly that bounded snapshot, then decode once. Later arrivals stay in
    /// the driver for the next iteration. This fixed-mode API has no other
    /// character reader, hence no internal multibyte decoder residue.
    pub fn read_existing_ascii(
        &mut self,
        buffer: &mut Vec<u8>,
        text: &mut String,
    ) -> Result<usize, SerialError> {
        text.clear();
        buffer.clear();
        let count =
            usize::try_from(self.bytes_to_read()?).map_err(|_| SerialError::InputCountOverflow)?;
        if count == 0 {
            return Ok(0);
        }
        buffer.resize(count, 0);
        let mut offset = 0;
        while offset < count {
            // ReadExactly in the original starts a fresh Read timeout after
            // each positive partial read, rather than timing the whole batch.
            offset += self.read_part(&mut buffer[offset..])?;
        }
        append_ascii(buffer, text);
        Ok(count)
    }

    fn read_part(&mut self, buffer: &mut [u8]) -> Result<usize, SerialError> {
        if self.stopped() {
            return Err(SerialError::Stopped);
        }
        #[cfg(not(unix))]
        if self.read_timeout == Some(Duration::ZERO) {
            self.port.set_timeout(Duration::ZERO)?;
            return match self.port.read(buffer) {
                Ok(count) if count > 0 => Ok(count),
                Ok(_) => Err(SerialError::Timeout),
                Err(error) if error.kind() == io::ErrorKind::TimedOut => Err(SerialError::Timeout),
                Err(error) => Err(error.into()),
            };
        }
        let deadline = deadline(driver_timeout(self.read_timeout))?;
        loop {
            if self.stopped() {
                return Err(SerialError::Stopped);
            }
            self.port.set_timeout(self.wait_slice(deadline)?)?;
            match self.port.read(buffer) {
                Ok(count) if count > 0 => return Ok(count),
                #[cfg(not(unix))]
                Ok(_) => {}
                #[cfg(unix)]
                Ok(_) if deadline.is_none() => return Err(SerialError::Disconnected),
                #[cfg(unix)]
                Ok(_) => {
                    // A Unix zero read signals EOF without completing the
                    // original pending read. Keep its existing deadline.
                    std::thread::yield_now();
                }
                Err(error)
                    if matches!(
                        error.kind(),
                        io::ErrorKind::TimedOut
                            | io::ErrorKind::WouldBlock
                            | io::ErrorKind::Interrupted
                    ) => {}
                Err(error) => return Err(error.into()),
            }
        }
    }

    /// A single deadline covers every partial write. Any failed frame poisons
    /// the connection; reconnect creates fresh transport/cache state.
    pub fn write(&mut self, frame: &[u8]) -> Result<(), SerialError> {
        self.write_frame(frame, None).map(|_| ())
    }

    /// Writes one last line, such as `DSTOP`, after a stop was requested,
    /// within the grace period that finishes a started frame.
    pub(crate) fn write_after_stop(&mut self, frame: &[u8]) -> Result<(), SerialError> {
        let stop = self.stop.take();
        let timeout = self.write_timeout;
        self.write_timeout = Some(timeout.map_or(FINISH_FRAME_ON_STOP, |timeout| {
            timeout.min(FINISH_FRAME_ON_STOP)
        }));
        let result = self.write(frame);
        (self.stop, self.write_timeout) = (stop, timeout);
        result
    }

    pub(crate) fn write_current(
        &mut self,
        frame: &[u8],
        is_current: impl Fn() -> bool,
    ) -> Result<bool, SerialError> {
        self.write_frame(frame, Some(&is_current))
    }

    pub(crate) fn frame_timeout(&self) -> Option<Duration> {
        driver_timeout(self.write_timeout)
    }

    fn write_frame(
        &mut self,
        frame: &[u8],
        is_current: Option<&dyn Fn() -> bool>,
    ) -> Result<bool, SerialError> {
        if !self.usable {
            return Err(SerialError::Disconnected);
        }
        self.usable = false;
        if !frame.is_empty() {
            let mut deadline = deadline(self.frame_timeout())?;
            let mut stopping = false;
            let mut remaining_bytes = frame;
            while !remaining_bytes.is_empty() {
                let unstarted = remaining_bytes.len() == frame.len();
                let waiting_to_start = is_current.filter(|_| unstarted);
                if waiting_to_start.is_some_and(|current| !current()) {
                    self.usable = true;
                    return Ok(false);
                }
                if self.stopped() && !stopping {
                    if unstarted {
                        self.usable = true;
                        return Err(SerialError::Stopped);
                    }
                    // Complete an accepted partial line if the peer still
                    // drains it, then retire the connection without another write.
                    stopping = true;
                    let grace_end = Instant::now() + FINISH_FRAME_ON_STOP;
                    deadline = Some(deadline.map_or(grace_end, |limit| limit.min(grace_end)));
                }
                let timed_out = || {
                    if stopping {
                        SerialError::IncompleteFrame
                    } else {
                        SerialError::Timeout
                    }
                };
                let timeout = self.wait_slice(deadline).map_err(|_| timed_out())?;
                // Recheck queued motion during backpressure until the first
                // byte is accepted. Then complete the line or close the port.
                let timeout = if waiting_to_start.is_some() {
                    timeout.min(Duration::from_millis(1))
                } else {
                    timeout
                };
                // A sub-millisecond COM timeout rounds down to an infinite
                // write. End the finite deadline before enabling that mode.
                #[cfg(windows)]
                if timeout < Duration::from_millis(1) {
                    return Err(timed_out());
                }
                self.port.set_timeout(timeout)?;
                match self.port.write(remaining_bytes) {
                    Ok(count) if count > 0 => remaining_bytes = &remaining_bytes[count..],
                    #[cfg(not(unix))]
                    Ok(_) if waiting_to_start.is_some() || self.stop.is_some() => {
                        std::thread::yield_now()
                    }
                    #[cfg(not(unix))]
                    Ok(_) => return Err(SerialError::Timeout),
                    #[cfg(unix)]
                    Ok(_) => std::thread::yield_now(),
                    Err(error)
                        if matches!(
                            error.kind(),
                            io::ErrorKind::TimedOut
                                | io::ErrorKind::WouldBlock
                                | io::ErrorKind::Interrupted
                        ) => {}
                    Err(error) => return Err(error.into()),
                }
            }
        }
        self.usable = true;
        Ok(true)
    }
}

/// Linux fails the count query on a hung-up tty. macOS still answers it, for
/// example after a pseudo-terminal's master closes, and reports the hangup
/// only through a poll that requests a filter. OUT also flags HUP on Linux.
#[cfg(unix)]
#[allow(
    unsafe_code,
    reason = "the serial port exposes only its raw descriptor"
)]
fn check_hangup(port: &NativePort) -> Result<(), SerialError> {
    use rustix::event::{PollFd, PollFlags, Timespec, poll};
    use std::os::fd::{AsRawFd, BorrowedFd};

    // SAFETY: the port owns this descriptor and outlives the borrow, which
    // ends with this synchronous poll.
    let fd = unsafe { BorrowedFd::borrow_raw(port.as_raw_fd()) };
    let mut fds = [PollFd::from_borrowed_fd(fd, PollFlags::OUT)];
    let timeout = Timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    match poll(&mut fds, Some(&timeout)) {
        Ok(_) if fds[0].revents().intersects(PollFlags::HUP | PollFlags::ERR) => {
            Err(SerialError::Io(io::Error::new(
                io::ErrorKind::BrokenPipe,
                "the serial device hung up",
            )))
        }
        Ok(_) | Err(rustix::io::Errno::INTR) => Ok(()),
        Err(error) => Err(SerialError::Io(error.into())),
    }
}

#[cfg(unix)]
fn initialize_pins(port: &mut NativePort, settings: &SerialSettings) -> Result<(), SerialError> {
    if let Some(dtr) = settings.dtr {
        let result = port.write_data_terminal_ready(dtr);
        // System.IO.Ports ignores native I/O errors only for false in the
        // Unix constructor, allowing virtual ports without modem controls.
        if dtr {
            result?;
        }
    }
    if let Some(rts) = settings.manual_rts() {
        let result = port
            .read_request_to_send()
            .and_then(|_| port.write_request_to_send(rts));
        if rts {
            result?;
        }
    }
    Ok(())
}

#[cfg(windows)]
fn initialize_pins(port: &mut NativePort, settings: &SerialSettings) -> Result<(), SerialError> {
    if let Some(rts) = settings.manual_rts() {
        port.write_request_to_send(rts)?;
    }
    Ok(())
}

fn driver_timeout(timeout: Option<Duration>) -> Option<Duration> {
    #[cfg(unix)]
    let timeout = timeout.map(|duration| duration.max(Duration::from_millis(30)));
    timeout
}

fn deadline(timeout: Option<Duration>) -> Result<Option<Instant>, SerialError> {
    timeout
        .map(|duration| {
            Instant::now()
                .checked_add(duration)
                .ok_or(SerialError::InvalidTimeout)
        })
        .transpose()
}

fn remaining(deadline: Instant) -> Result<Duration, SerialError> {
    let remaining = deadline.saturating_duration_since(Instant::now());
    if remaining.is_zero() {
        Err(SerialError::Timeout)
    } else {
        Ok(remaining)
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    #[test]
    fn stop_bounds_a_partial_frame_with_any_configured_timeout()
    -> Result<(), Box<dyn std::error::Error>> {
        for timeout in [None, Some(Duration::from_millis(i32::MAX as u64))] {
            let (peer, slave) = NativePort::pair()?;
            let path = slave.name().ok_or("missing PTY path")?;
            drop(slave);
            let mut settings = SerialSettings::new(path.into());
            settings.dtr = None;
            settings.rts = None;
            settings.write_timeout = timeout;
            let stop = Arc::new(AtomicBool::new(false));
            let mut connection = BlockingSerialConnection::open(&settings)?.with_stop(stop.clone());
            let writer = std::thread::spawn(move || connection.write(&vec![b'L'; 256 * 1024]));
            let started = Instant::now();
            let queued = loop {
                let ready = peer.bytes_to_read().is_ok_and(|bytes| bytes > 0);
                if ready || started.elapsed() > Duration::from_secs(1) {
                    break ready;
                }
                std::thread::sleep(Duration::from_millis(1));
            };
            let stopping = Instant::now();
            stop.store(true, Ordering::Release);
            // Hold the peer without reading. A ready peer would let the worker
            // finish this frame and should not produce an incomplete-line error.
            let result = writer.join().map_err(|_| "serial stress writer panicked")?;
            assert!(queued, "the stress frame never reached the peer");
            assert!(
                matches!(result, Err(SerialError::IncompleteFrame)),
                "{result:?}"
            );
            assert!(stopping.elapsed() < Duration::from_secs(1));
        }
        Ok(())
    }

    #[test]
    fn stop_interrupts_an_infinite_read_without_waiting_for_peer_input()
    -> Result<(), Box<dyn std::error::Error>> {
        let (_peer, slave) = NativePort::pair()?;
        let path = slave.name().ok_or("missing PTY path")?;
        drop(slave);
        let mut settings = SerialSettings::new(path.into());
        settings.dtr = None;
        settings.rts = None;
        settings.read_timeout = None;
        let stop = Arc::new(AtomicBool::new(false));
        let mut connection = BlockingSerialConnection::open(&settings)?.with_stop(stop.clone());
        let (started, entered) = std::sync::mpsc::channel();
        let reader = std::thread::spawn(move || {
            let _ = started.send(());
            connection.read_part(&mut [0])
        });
        let start_result = entered.recv_timeout(Duration::from_secs(1));
        std::thread::sleep(Duration::from_millis(40));
        let closing = Instant::now();
        stop.store(true, Ordering::Release);
        let result = reader.join().map_err(|_| "serial stress reader panicked")?;
        start_result?;
        assert!(matches!(result, Err(SerialError::Stopped)), "{result:?}");
        assert!(closing.elapsed() < Duration::from_secs(1));
        Ok(())
    }
}
