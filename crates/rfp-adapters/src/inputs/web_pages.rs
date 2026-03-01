//! Web pages that open a WebSocket to an input. A browser lets any page
//! connect to a loopback port, so a page waits for a [`PageGate`] to let it
//! in, which may ask the user. Programs send no `Origin` and connect as
//! before, and so do pages on this computer and browser extensions.

use std::{future::Future, pin::Pin, time::Duration};

use tokio::{io::AsyncWriteExt, net::TcpStream};
use tokio_tungstenite::{WebSocketStream, accept_async};

use crate::loopback::{local_origin, loopback_host};

/// The longest handshake read.
const MAX_REQUEST: usize = 8 * 1024;
/// How long a program may take to send its handshake.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);
/// How long to wait for more of the handshake once part has arrived.
const REQUEST_WAIT: Duration = Duration::from_millis(10);
/// How long a page waits for an answer before it is refused.
const ANSWER_TIMEOUT: Duration = Duration::from_secs(120);
/// Where the app keeps the pages answered in it, beside the profile, over
/// the profile's `inputs.web_pages` lists, as [`NeverAskChanges`].
///
/// [`NeverAskChanges`]: crate::sources::funlink::NeverAskChanges
pub const ALLOWED_FILE: &str = "allowed-web-pages.json";
pub const BLOCKED_FILE: &str = "blocked-web-pages.json";
const REFUSAL: &[u8] = b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";

/// Decides whether a web page may use the inputs.
pub trait PageGate: Send + Sync + std::fmt::Debug {
    /// Whether the page at `origin`, such as `https://example.com`, may
    /// connect. The answer may wait for the user.
    fn admit(&self, origin: &str) -> Pin<Box<dyn Future<Output = bool> + Send>>;
}

/// Refuses every page.
#[derive(Debug)]
pub struct RefusePages;

impl PageGate for RefusePages {
    fn admit(&self, _origin: &str) -> Pin<Box<dyn Future<Output = bool> + Send>> {
        Box::pin(async { false })
    }
}

/// Who opens a WebSocket, by its handshake.
#[derive(Debug, PartialEq, Eq)]
enum Visitor {
    /// A program, or a page the server knows, such as one on this computer.
    Local,
    /// A web page elsewhere, by its origin.
    Page(String),
    /// A page that names another host, as DNS rebinding does, or hides its
    /// origin as a sandboxed frame does.
    Refused,
}

/// Completes the WebSocket handshake for programs, pages on this computer,
/// browser extensions and the pages `gate` admits, and answers others with
/// 403.
pub(crate) async fn accept(
    stream: TcpStream,
    gate: &dyn PageGate,
) -> Option<WebSocketStream<TcpStream>> {
    accept_with(stream, local_origin, gate).await
}

/// Completes the WebSocket handshake for programs, which send no `Origin`,
/// pages whose origin is `known` and the pages `gate` admits, and answers
/// others with 403.
pub(crate) async fn accept_with(
    stream: TcpStream,
    known: impl Fn(&str) -> bool,
    gate: &dyn PageGate,
) -> Option<WebSocketStream<TcpStream>> {
    let head = read_head(&stream).await?;
    let admitted = match visitor(&head, known) {
        Visitor::Local => true,
        Visitor::Page(origin) => {
            let admitted = tokio::time::timeout(ANSWER_TIMEOUT, gate.admit(&origin))
                .await
                .unwrap_or(false);
            if !admitted {
                log::info!("Refused the web page {origin}");
            }
            admitted
        }
        Visitor::Refused => false,
    };
    finish(stream, admitted).await
}

async fn read_head(stream: &TcpStream) -> Option<String> {
    tokio::time::timeout(REQUEST_TIMEOUT, peek_head(stream))
        .await
        .ok()?
}

async fn finish(mut stream: TcpStream, admitted: bool) -> Option<WebSocketStream<TcpStream>> {
    if !admitted {
        let _ = stream.write_all(REFUSAL).await;
        return None;
    }
    accept_async(stream).await.ok()
}

/// The request line and headers, left in the stream for the handshake.
async fn peek_head(stream: &TcpStream) -> Option<String> {
    let mut buffer = vec![0; MAX_REQUEST];
    loop {
        let count = stream.peek(&mut buffer).await.ok()?;
        let read = buffer.get(..count)?;
        if let Some(end) = read.windows(4).position(|window| window == b"\r\n\r\n") {
            return Some(String::from_utf8_lossy(&read[..end]).into_owned());
        }
        if count == 0 || count == buffer.len() {
            return None;
        }
        // Peeking returns what has arrived at once, so wait for the rest.
        tokio::time::sleep(REQUEST_WAIT).await;
    }
}

/// The page's `Origin`, if it sent one, or `None` when its `Host` names
/// another computer, as DNS rebinding does.
fn origin(head: &str) -> Option<Option<&str>> {
    let mut origin = None;
    for line in head.split("\r\n").skip(1) {
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        let (name, value) = (name.trim(), value.trim());
        if name.eq_ignore_ascii_case("host") && !loopback_host(value) {
            return None;
        }
        if name.eq_ignore_ascii_case("origin") {
            origin = Some(value);
        }
    }
    Some(origin)
}

fn visitor(head: &str, known: impl Fn(&str) -> bool) -> Visitor {
    let Some(origin) = origin(head) else {
        return Visitor::Refused;
    };
    match origin {
        None => Visitor::Local,
        Some(origin) if known(origin) => Visitor::Local,
        Some(origin) if origin.eq_ignore_ascii_case("null") => Visitor::Refused,
        Some(origin) => Visitor::Page(origin.to_owned()),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;

    /// Admits the pages whose origin it holds, and records every question.
    #[derive(Debug, Default)]
    pub(crate) struct Answers {
        pub admitted: Vec<String>,
        pub asked: Mutex<Vec<String>>,
    }

    impl PageGate for Answers {
        fn admit(&self, origin: &str) -> Pin<Box<dyn Future<Output = bool> + Send>> {
            if let Ok(mut asked) = self.asked.lock() {
                asked.push(origin.to_owned());
            }
            let admitted = self.admitted.iter().any(|page| page == origin);
            Box::pin(async move { admitted })
        }
    }

    impl Answers {
        pub fn admitting(origin: &str) -> Arc<Self> {
            Arc::new(Self {
                admitted: vec![origin.to_owned()],
                ..Self::default()
            })
        }

        pub fn asked(&self) -> Vec<String> {
            self.asked
                .lock()
                .map(|asked| asked.clone())
                .unwrap_or_default()
        }
    }

    fn head(headers: &str) -> String {
        format!("GET / HTTP/1.1\r\n{headers}")
    }

    #[test]
    fn programs_local_pages_and_extensions_connect_without_asking() {
        for headers in [
            "Host: 127.0.0.1:8000",
            "Host: localhost:8000\r\nOrigin: http://localhost:3000",
            "Host: [::1]:8000\r\nOrigin: chrome-extension://abcdef",
            "Host: 127.0.0.1\r\nOrigin: moz-extension://1234",
        ] {
            assert_eq!(
                visitor(&head(headers), local_origin),
                Visitor::Local,
                "{headers}"
            );
        }
    }

    #[test]
    fn web_pages_ask_and_rebinding_or_hidden_pages_are_refused() {
        assert_eq!(
            visitor(
                &head("Host: 127.0.0.1:8000\r\norigin: https://example.com"),
                local_origin
            ),
            Visitor::Page("https://example.com".into())
        );
        for headers in [
            "Host: evil.example:8000\r\nOrigin: http://evil.example:8000",
            "Host: evil.example:8000",
            "Host: 127.0.0.1:8000\r\nOrigin: null",
        ] {
            assert_eq!(
                visitor(&head(headers), local_origin),
                Visitor::Refused,
                "{headers}"
            );
        }
    }
}
