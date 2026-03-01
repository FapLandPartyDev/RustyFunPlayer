//! Loopback HTTP/1.1 peers for adapter unit tests.

use std::io;

use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::{TcpListener, TcpStream},
};

/// One accepted request on a connection that closes after its reply.
pub(crate) struct HttpRequest {
    stream: BufReader<TcpStream>,
    /// Request line and headers, including the terminating blank line.
    pub(crate) head: String,
}

impl HttpRequest {
    /// Accepts one connection and reads its complete request head. End of
    /// stream before the blank line is an error.
    pub(crate) async fn accept(listener: &TcpListener) -> io::Result<Self> {
        let (stream, _) = listener.accept().await?;
        let mut stream = BufReader::new(stream);
        let mut head = String::new();
        loop {
            if stream.read_line(&mut head).await? == 0 {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
            if head.ends_with("\r\n\r\n") {
                return Ok(Self { stream, head });
            }
        }
    }

    /// The request line, such as `GET /path HTTP/1.1`.
    pub(crate) fn line(&self) -> &str {
        self.head.lines().next().unwrap_or_default()
    }

    /// Reads a JSON body of the declared `content-length`.
    pub(crate) async fn json_body(&mut self) -> io::Result<serde_json::Value> {
        let length = self
            .head
            .lines()
            .find_map(|line| line.strip_prefix("content-length: "))
            .and_then(|value| value.parse::<usize>().ok())
            .ok_or(io::ErrorKind::InvalidData)?;
        let mut body = vec![0; length];
        self.stream.read_exact(&mut body).await?;
        Ok(serde_json::from_slice(&body)?)
    }

    /// Writes a complete response with `Connection: close`.
    pub(crate) async fn reply(self, status: &str, body: &str) -> io::Result<()> {
        self.reply_with(status, "", body).await
    }

    /// [`Self::reply`] with extra header lines, each ending in `\r\n`.
    pub(crate) async fn reply_with(
        mut self,
        status: &str,
        headers: &str,
        body: &str,
    ) -> io::Result<()> {
        let response = format!(
            "HTTP/1.1 {status}\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len(),
        );
        self.stream.get_mut().write_all(response.as_bytes()).await
    }
}

/// A fixed-output state with one value for every axis, full ranges and the
/// offloaded-time update settings, dirty-only unless changed. It records input
/// gestures.
pub(crate) struct FixedState {
    pub(crate) value: std::cell::Cell<f64>,
    pub(crate) gestures: std::cell::RefCell<Vec<String>>,
    /// Fails every integer conversion of peer input.
    pub(crate) reject_integers: bool,
    pub(crate) playing: std::cell::Cell<bool>,
    pub(crate) stop_on_pause: bool,
    /// Stops the device as the output closes, as Stop all asks.
    pub(crate) halt: std::cell::Cell<bool>,
    /// Stops everything while the values are sampled, as a Stop all that
    /// arrives while a frame is prepared.
    pub(crate) halt_on_sample: bool,
    pub(crate) send_dirty_values_only: bool,
    pub(crate) homing: std::cell::Cell<bool>,
    pub(crate) request: std::cell::RefCell<Option<crate::outputs::tcode_device::DeviceRequest>>,
    pub(crate) device: std::cell::RefCell<crate::outputs::tcode_device::DeviceInfo>,
}

impl FixedState {
    pub(crate) fn new(value: f64) -> Self {
        Self {
            value: std::cell::Cell::new(value),
            gestures: std::cell::RefCell::default(),
            reject_integers: false,
            playing: std::cell::Cell::new(true),
            stop_on_pause: false,
            halt: std::cell::Cell::new(false),
            halt_on_sample: false,
            send_dirty_values_only: true,
            homing: std::cell::Cell::new(false),
            request: std::cell::RefCell::default(),
            device: std::cell::RefCell::default(),
        }
    }
}

impl crate::outputs::tcode_worker::FixedOutputState for FixedState {
    type Error = io::Error;

    fn value(&self, _: rfp_core::axis::AxisId) -> io::Result<f64> {
        if self.halt_on_sample {
            self.halt.set(true);
        }
        Ok(self.value.get())
    }

    fn range(&self, _: rfp_core::axis::AxisId) -> (f64, f64) {
        (0.0, 1.0)
    }

    fn enabled(&self, _: rfp_core::axis::AxisId) -> bool {
        true
    }

    fn publish(&self, gesture: rfp_core::tcode::input::Gesture<'_>) -> io::Result<()> {
        use rfp_core::tcode::input::Gesture;
        self.gestures.borrow_mut().push(match gesture {
            Gesture::Button { name, pressed } => format!("{name}={pressed}"),
            Gesture::Axis { name, value, .. } => format!("{name}={value:.3}"),
        });
        Ok(())
    }

    fn parse_input_integer(&self, text: &str) -> io::Result<i32> {
        if self.reject_integers {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "rejected"));
        }
        text.parse()
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
    }

    fn update_settings(&self) -> rfp_core::output::FixedOutputSettings {
        rfp_core::output::FixedOutputSettings {
            offload_elapsed_time: true,
            send_dirty_values_only: self.send_dirty_values_only,
            additional_elapsed_ms: 0.0,
        }
    }

    fn output_symbols(&self) -> std::sync::Arc<rfp_core::number::culture::NumberSymbols> {
        std::sync::Arc::default()
    }

    fn playing(&self) -> bool {
        self.playing.get()
    }

    fn stop_on_pause(&self) -> bool {
        self.stop_on_pause
    }

    fn halted(&self) -> bool {
        self.halt.get()
    }

    fn homing(&self, _: rfp_core::axis::AxisId) -> Option<f64> {
        self.homing.get().then(|| self.value.get())
    }

    fn take_device_request(&self) -> Option<crate::outputs::tcode_device::DeviceRequest> {
        self.request.take()
    }

    fn publish_device(&self, info: &crate::outputs::tcode_device::DeviceInfo) {
        *self.device.borrow_mut() = info.clone();
    }
}
