//! TCode updates and bounded writes for byte-stream outputs.

use std::{
    io, thread,
    time::{Duration, Instant},
};

use rfp_core::output::PolledMotion;

use crate::outputs::{
    pipe_output::PipeOutputConnection,
    tcode_session::{PolledReadiness, SessionError, TCodeTransport},
    tcode_worker::FixedOutputState,
    tcp_output::TcpOutputConnection,
};

const WRITE_TIMEOUT: Duration = Duration::from_millis(250);
const WRITE_RETRY_INTERVAL: Duration = Duration::from_millis(1);

pub(crate) enum OutputStream {
    Tcp(TcpOutputConnection),
    Pipe(PipeOutputConnection),
}

impl OutputStream {
    fn check_peer(&mut self) -> io::Result<()> {
        match self {
            Self::Tcp(connection) => connection.check_peer(),
            Self::Pipe(connection) => connection.check_peer(),
        }
    }

    fn try_write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        match self {
            Self::Tcp(connection) => connection.try_write(bytes),
            Self::Pipe(connection) => connection.try_write(bytes),
        }
    }

    fn send_frame(&mut self, mut bytes: &[u8], is_current: impl Fn() -> bool) -> io::Result<bool> {
        let deadline = Instant::now() + WRITE_TIMEOUT;
        let mut started = false;
        while !bytes.is_empty() {
            if !started && !is_current() {
                return Ok(false);
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "Output could not finish its frame",
                ));
            }
            match self.try_write(bytes) {
                Ok(0) => return Err(io::ErrorKind::WriteZero.into()),
                Ok(written) => {
                    started = true;
                    bytes = &bytes[written..];
                }
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                    thread::sleep(WRITE_RETRY_INTERVAL.min(remaining));
                }
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(error) => return Err(error),
            }
        }
        Ok(true)
    }
}

#[derive(Debug, thiserror::Error)]
#[error("Output I/O failed: {0}")]
pub(crate) struct StreamError(#[from] io::Error);

/// Ordered bytes give no indication of when the peer applies a move.
impl TCodeTransport for OutputStream {
    type Error = StreamError;

    const SAMPLE_FAILED: &'static str = "Output sampling failed";
    const PREPARE_FAILED: &'static str = "TCode frame preparation failed";

    fn receive<S: FixedOutputState>(
        &mut self,
        _state: &S,
    ) -> Result<(), SessionError<Self, S::Error>> {
        self.check_peer()
            .map_err(|error| SessionError::Transport(error.into()))
    }

    /// Polled peer failures keep the original unprefixed I/O text.
    fn poll_ready<S: FixedOutputState>(&mut self, _state: &S) -> Result<PolledReadiness, String> {
        self.check_peer().map_err(|error| error.to_string())?;
        Ok(PolledReadiness::Ready {
            motion: PolledMotion::Linear,
        })
    }

    fn replies(&self) -> bool {
        matches!(self, Self::Tcp(_))
    }

    fn take_replies(&mut self, text: &mut String) {
        if let Self::Tcp(connection) = self {
            connection.take_replies(text);
        }
    }

    fn send_fixed(&mut self, frame: &str) -> Result<bool, StreamError> {
        self.send_frame(frame.as_bytes(), || true)?;
        Ok(true)
    }

    /// A full stream retries the frame for a while, so `halted` is checked
    /// again before each attempt until the first byte leaves.
    fn send_fixed_unless(
        &mut self,
        frame: &str,
        halted: impl Fn() -> bool,
    ) -> Result<bool, StreamError> {
        Ok(self.send_frame(frame.as_bytes(), || !halted())?)
    }

    fn send_current(
        &mut self,
        frame: &str,
        is_current: impl Fn() -> bool,
    ) -> Result<bool, StreamError> {
        Ok(self.send_frame(frame.as_bytes(), is_current)?)
    }
}

#[cfg(test)]
mod tests {
    use std::{io::Read, net::TcpListener};

    use rfp_core::{axis::AxisId, tcode::TCode};

    use super::*;
    use crate::{
        outputs::{tcode_session::TCodeSession, tcp_output::TcpOutputConnector},
        test_support::FixedState,
    };

    /// A loopback peer and a TCP output stream connected to it.
    async fn stream() -> Result<(std::net::TcpStream, OutputStream), Box<dyn std::error::Error>> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let address = listener.local_addr()?.to_string();
        let connection = TcpOutputConnector::default()
            .connect(address, Some(Duration::from_secs(5)))
            .await?;
        let (peer, _) = listener.accept()?;
        peer.set_read_timeout(Some(Duration::from_secs(5)))?;
        Ok((peer, OutputStream::Tcp(connection)))
    }

    #[tokio::test]
    async fn fixed_frames_arrive_whole_and_a_stale_move_writes_nothing()
    -> Result<(), Box<dyn std::error::Error>> {
        let (mut peer, mut stream) = stream().await?;
        assert!(!stream.send_current("L09999\n", || false)?);
        let mut session = TCodeSession::new(stream, [(AxisId::STROKE, 0.5)], TCode::new(4)?)?;
        let state = FixedState::new(0.8);
        assert_eq!(session.update(0.01, &state)?, 7);
        let mut received = [0; 7];
        peer.read_exact(&mut received)?;
        // Nothing preceded the fixed frame: the stale move wrote no byte.
        assert_eq!(&received, b"L07999\n");
        Ok(())
    }

    #[tokio::test]
    async fn a_closed_peer_ends_the_session_at_the_next_failed_write()
    -> Result<(), Box<dyn std::error::Error>> {
        let (peer, mut stream) = stream().await?;
        drop(peer);
        // A FIN alone looks like a receive-only peer, so readiness stays up.
        assert!(stream.poll_ready(&FixedState::new(0.5)).is_ok());
        let mut session = TCodeSession::new(stream, [(AxisId::STROKE, 0.5)], TCode::new(4)?)?;
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut value = 0.2;
        let error = loop {
            match session.update(0.01, &FixedState::new(value)) {
                Err(error) => break error,
                Ok(_) if Instant::now() < deadline => {
                    value = 1.0 - value;
                    thread::sleep(Duration::from_millis(1));
                }
                Ok(_) => return Err("the closed peer was not reported".into()),
            }
        };
        assert!(error.to_string().starts_with("Output I/O failed: "));
        Ok(())
    }
}
