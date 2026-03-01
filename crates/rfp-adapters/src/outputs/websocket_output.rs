//! Native WebSocket transport for newline-terminated TCode text messages.

use std::{
    future::poll_fn,
    io,
    pin::Pin,
    task::{Context, Poll, ready},
    time::Duration,
};

use futures_util::{FutureExt, SinkExt, StreamExt};
use tokio::{
    io::{AsyncRead, AsyncWrite, ReadBuf},
    net::TcpStream,
    runtime::Handle,
    time::timeout,
};
use tokio_rustls::{TlsConnector, rustls::pki_types::ServerName};
use tokio_tungstenite::{
    MaybeTlsStream, WebSocketStream, client_async_with_config,
    tungstenite::{
        self, Message, Utf8Bytes,
        protocol::{CloseFrame, WebSocketConfig, frame::coding::CloseCode},
    },
};
use url::{Host, Url};

use crate::outputs::{
    tcode_session::{SessionError, TCodeTransport},
    tcode_worker::FixedOutputState,
    tcp_output::TcpOutputConnector,
};

const IO_TIMEOUT: Duration = Duration::from_millis(250);
const RECEIVE_LIMIT: usize = 64 * 1024;
/// Unread replies beyond this are dropped; a session reads them every tick.
const REPLY_CAPACITY: usize = 4096;

#[derive(Debug, thiserror::Error)]
pub enum WebSocketOutputError {
    #[error("Enter an absolute ws:// or wss:// output endpoint")]
    InvalidUri,
    #[error("WebSocket output I/O failed: {0}")]
    Io(#[from] io::Error),
    #[error("WebSocket output protocol failed: {0}")]
    Protocol(#[from] Box<tungstenite::Error>),
    #[error("WebSocket output TLS failed: {0}")]
    Tls(#[source] io::Error),
    #[error("WebSocket output {0} timed out")]
    Timeout(&'static str),
    #[error("WebSocket output peer closed the connection")]
    Closed,
    #[error("A buffered WebSocket motion expired before the socket could write it")]
    ExpiredMotion,
}

impl From<tungstenite::Error> for WebSocketOutputError {
    fn from(error: tungstenite::Error) -> Self {
        Self::Protocol(Box::new(error))
    }
}

pub fn endpoint_uri(text: &str) -> Result<Url, WebSocketOutputError> {
    let url = Url::parse(text).map_err(|_| WebSocketOutputError::InvalidUri)?;
    if !matches!(url.scheme(), "ws" | "wss")
        || url.host().is_none()
        || url.port_or_known_default() == Some(0)
        || url.fragment().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err(WebSocketOutputError::InvalidUri);
    }
    Ok(url)
}

#[derive(Debug)]
pub struct WebSocketOutputConnection {
    stream: WebSocketStream<MaybeTlsStream<OutputSocket>>,
    close_on_finish: bool,
    /// Device replies, such as a TCode version, kept for the session.
    replies: String,
}

#[derive(Debug)]
struct OutputSocket {
    tcp: TcpStream,
    sent: u64,
    _own: Option<crate::inputs::OutputSocket>,
}

impl AsyncRead for OutputSocket {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        Pin::new(&mut self.tcp).poll_read(cx, buf)
    }
}

impl AsyncWrite for OutputSocket {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        let written = ready!(Pin::new(&mut self.tcp).poll_write(cx, buf))?;
        self.sent = self.sent.wrapping_add(written as u64);
        Poll::Ready(Ok(written))
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.tcp).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.tcp).poll_shutdown(cx)
    }
}

impl WebSocketOutputConnection {
    pub(crate) fn sent_bytes(&self) -> u64 {
        self.stream.get_ref().get_ref().sent
    }

    pub async fn connect(
        endpoint: Url,
        connector: TcpOutputConnector,
        preparation_timeout: Option<Duration>,
    ) -> Result<Self, WebSocketOutputError> {
        let connect = async {
            let port = endpoint
                .port_or_known_default()
                .ok_or(WebSocketOutputError::InvalidUri)?;
            let host = endpoint.host().ok_or(WebSocketOutputError::InvalidUri)?;
            let address = match host {
                Host::Ipv6(ip) => format!("[{ip}]:{port}"),
                _ => format!("{host}:{port}"),
            };
            let tcp = connector.connect_native(address).await?;
            tcp.set_nodelay(true)?;
            let own = crate::inputs::OutputSocket::register(
                crate::inputs::Protocol::Tcp,
                tcp.local_addr(),
            );
            let socket = OutputSocket {
                tcp,
                sent: 0,
                _own: own,
            };
            let socket = if endpoint.scheme() == "wss" {
                // The HTTP authority needs brackets for IPv6. TLS verifies
                // the parsed IP identity without those delimiters.
                let identity = match host {
                    Host::Domain(domain) => {
                        ServerName::try_from(domain.to_owned()).map_err(|error| {
                            WebSocketOutputError::Tls(io::Error::new(
                                io::ErrorKind::InvalidInput,
                                error,
                            ))
                        })?
                    }
                    Host::Ipv4(ip) => ServerName::from(std::net::IpAddr::from(ip)),
                    Host::Ipv6(ip) => ServerName::from(std::net::IpAddr::from(ip)),
                };
                let config = crate::tls::client_config().map_err(WebSocketOutputError::Tls)?;
                let tls = TlsConnector::from(config)
                    .connect(identity, socket)
                    .await
                    .map_err(WebSocketOutputError::Tls)?;
                MaybeTlsStream::Rustls(tls)
            } else {
                MaybeTlsStream::Plain(socket)
            };
            let config = WebSocketConfig::default()
                .max_message_size(Some(RECEIVE_LIMIT))
                .max_frame_size(Some(RECEIVE_LIMIT));
            let (stream, _) =
                client_async_with_config(endpoint.as_str(), socket, Some(config)).await?;
            Ok(Self {
                stream,
                close_on_finish: true,
                replies: String::new(),
            })
        };
        if let Some(deadline) = preparation_timeout {
            timeout(deadline, connect)
                .await
                .map_err(|_| WebSocketOutputError::Timeout("connection"))?
        } else {
            connect.await
        }
    }

    async fn receive(&mut self) -> Result<(), WebSocketOutputError> {
        // Keep quiet peers and pings observable when dirty-only output is silent.
        // Limit work per sample so device diagnostics cannot starve motion.
        let mut flush = false;
        for _ in 0..4 {
            match self.stream.next().now_or_never() {
                None => break,
                Some(Some(Ok(Message::Close(_)))) => {
                    self.close_on_finish = false;
                    self.flush("close acknowledgment").await?;
                    return Err(WebSocketOutputError::Closed);
                }
                Some(None) => {
                    return Err(io::Error::new(
                        io::ErrorKind::UnexpectedEof,
                        "WebSocket closed without a Close frame",
                    )
                    .into());
                }
                Some(Some(Ok(Message::Ping(_)))) => flush = true,
                Some(Some(Ok(Message::Text(text)))) if self.replies.len() < REPLY_CAPACITY => {
                    self.replies.push_str(&text);
                }
                Some(Some(Ok(_))) => {}
                Some(Some(Err(error))) => return Err(error.into()),
            }
        }
        if flush {
            self.flush("pong").await?;
        }
        Ok(())
    }

    async fn flush(&mut self, operation: &'static str) -> Result<(), WebSocketOutputError> {
        let result = timeout(IO_TIMEOUT, self.stream.flush()).await;
        self.close_on_finish &= matches!(result, Ok(Ok(())));
        result.map_err(|_| WebSocketOutputError::Timeout(operation))??;
        Ok(())
    }

    pub(crate) async fn receive_text(
        &mut self,
    ) -> Result<tungstenite::Utf8Bytes, WebSocketOutputError> {
        loop {
            match self.stream.next().await.transpose()? {
                Some(Message::Text(text)) => return Ok(text),
                Some(Message::Ping(_)) => self.flush("pong").await?,
                Some(Message::Close(_)) => {
                    self.close_on_finish = false;
                    self.flush("close acknowledgment").await?;
                    return Err(WebSocketOutputError::Closed);
                }
                None => return Err(WebSocketOutputError::Closed),
                Some(_) => {}
            }
        }
    }

    /// Owned text is sent without another copy; borrowed text is copied once.
    pub(crate) async fn send_frame(
        &mut self,
        frame: impl Into<Utf8Bytes>,
    ) -> Result<(), WebSocketOutputError> {
        if !self.close_on_finish {
            return Err(WebSocketOutputError::Closed);
        }
        let result = timeout(IO_TIMEOUT, self.stream.send(Message::Text(frame.into()))).await;
        self.close_on_finish &= matches!(result, Ok(Ok(())));
        result.map_err(|_| WebSocketOutputError::Timeout("write"))??;
        Ok(())
    }

    pub(crate) async fn send_current_frame(
        &mut self,
        frame: impl Into<Utf8Bytes>,
        is_current: impl Fn() -> bool,
    ) -> Result<bool, WebSocketOutputError> {
        if !self.close_on_finish {
            return Err(WebSocketOutputError::Closed);
        }
        // Sink admission takes the frame once; `queued_at` records that point.
        // A borrowed frame is copied only once the move is still current.
        let mut frame = Some(frame);
        let mut queued_at = None;
        let mut flush_current = |cx: &mut Context<'_>| {
            if queued_at.is_none() {
                if !is_current() {
                    return Poll::Ready(Ok(false));
                }
                ready!(self.stream.poll_ready_unpin(cx))?;
                if !is_current() {
                    return Poll::Ready(Ok(false));
                }
                queued_at = Some(self.stream.get_ref().get_ref().sent);
                if let Some(frame) = frame.take() {
                    self.stream.start_send_unpin(Message::Text(frame.into()))?;
                }
            }
            // Sink admission can buffer a message without committing any TCP
            // bytes. Until the first byte, recheck the move on every I/O poll.
            if queued_at == Some(self.stream.get_ref().get_ref().sent) && !is_current() {
                return Poll::Ready(Err(WebSocketOutputError::ExpiredMotion));
            }
            ready!(self.stream.poll_flush_unpin(cx))?;
            Poll::Ready(Ok(true))
        };
        let result = timeout(IO_TIMEOUT, async {
            loop {
                // Source invalidation does not wake a parked socket task.
                if let Ok(result) =
                    timeout(Duration::from_millis(2), poll_fn(&mut flush_current)).await
                {
                    break result;
                }
            }
        })
        .await;
        self.close_on_finish &= matches!(result, Ok(Ok(_)));
        result.map_err(|_| WebSocketOutputError::Timeout("write"))?
    }

    pub(crate) async fn finish(mut self) -> Result<(), WebSocketOutputError> {
        // A failed send can leave a partially queued frame. Dropping the
        // socket prevents a close handshake from flushing that stale motion.
        if !self.close_on_finish {
            return Ok(());
        }
        let frame = CloseFrame {
            code: CloseCode::Normal,
            reason: "".into(),
        };
        match timeout(IO_TIMEOUT, self.stream.close(Some(frame))).await {
            Ok(
                Ok(())
                | Err(tungstenite::Error::ConnectionClosed | tungstenite::Error::AlreadyClosed),
            ) => Ok(()),
            Ok(Err(error)) => Err(error.into()),
            Err(_) => Err(WebSocketOutputError::Timeout("close")),
        }
    }
}

/// A WebSocket driven from an output thread. Flush does not acknowledge
/// receiver position or timing.
pub(crate) struct BlockingWebSocket {
    connection: WebSocketOutputConnection,
    runtime: Handle,
}

impl BlockingWebSocket {
    pub(crate) fn new(connection: WebSocketOutputConnection, runtime: Handle) -> Self {
        Self {
            connection,
            runtime,
        }
    }
}

impl TCodeTransport for BlockingWebSocket {
    type Error = WebSocketOutputError;

    const SAMPLE_FAILED: &'static str = "WebSocket output sampling failed";
    const PREPARE_FAILED: &'static str = "WebSocket frame preparation failed";
    // An unused connection is closed with a handshake; validate before it.
    const VALIDATE_BEFORE_CONNECTING: bool = true;

    fn receive<S: FixedOutputState>(
        &mut self,
        _state: &S,
    ) -> Result<(), SessionError<Self, S::Error>> {
        self.runtime
            .block_on(self.connection.receive())
            .map_err(SessionError::Transport)
    }

    fn replies(&self) -> bool {
        true
    }

    fn take_replies(&mut self, text: &mut String) {
        text.push_str(&self.connection.replies);
        self.connection.replies.clear();
    }

    fn send_fixed(&mut self, frame: &str) -> Result<bool, WebSocketOutputError> {
        self.runtime.block_on(self.connection.send_frame(frame))?;
        Ok(true)
    }

    /// Backpressure can hold the frame for a while, so `halted` is checked
    /// again on every poll until its first byte leaves. A frame queued but
    /// unsent then retires the connection, as an expired polled move does,
    /// so `DSTOP` cannot carry it out.
    fn send_fixed_unless(
        &mut self,
        frame: &str,
        halted: impl Fn() -> bool,
    ) -> Result<bool, WebSocketOutputError> {
        match self
            .runtime
            .block_on(self.connection.send_current_frame(frame, || !halted()))
        {
            Err(WebSocketOutputError::ExpiredMotion) => Ok(false),
            result => result,
        }
    }

    fn send_current(
        &mut self,
        frame: &str,
        is_current: impl Fn() -> bool,
    ) -> Result<bool, WebSocketOutputError> {
        self.runtime
            .block_on(self.connection.send_current_frame(frame, is_current))
    }

    fn is_closed(error: &WebSocketOutputError) -> bool {
        matches!(error, WebSocketOutputError::Closed)
    }

    fn finish(self) -> Result<(), WebSocketOutputError> {
        self.runtime.block_on(self.connection.finish())
    }
}
