//! Shared hyper client exchange: one request, a bounded body and a deadline.
//!
//! Each adapter keeps its own limits, deadlines and user-facing error text by
//! converting [`HttpError`] into its error type.

use std::{error::Error, fmt, io, time::Duration};

use http_body_util::{BodyExt, Limited};
use hyper::{Request, StatusCode, body::Bytes};
use hyper_rustls::HttpsConnector;
use hyper_util::{
    client::legacy::{
        Client,
        connect::{Connect, HttpConnector},
    },
    rt::TokioExecutor,
};
use serde::de::DeserializeOwned;
use tokio::time::timeout;

pub(crate) type BoxError = Box<dyn Error + Send + Sync>;

/// A failed exchange, in the order the steps run.
#[derive(Debug)]
pub(crate) enum HttpError {
    /// The request could not be sent or the response head was not received.
    Transport(hyper_util::client::legacy::Error),
    /// The response status was not successful; the body was not read.
    Status(StatusCode),
    /// The body failed or exceeded its limit.
    Body(BoxError),
    /// The whole exchange exceeded its deadline.
    Timeout,
}

/// A pooled hyper client; HTTPS clients share [`crate::tls`]'s root store.
pub(crate) struct HttpClient<B, C = HttpsConnector<HttpConnector>> {
    client: Client<C, B>,
}

impl<B, C: Clone> Clone for HttpClient<B, C> {
    fn clone(&self) -> Self {
        Self {
            client: self.client.clone(),
        }
    }
}

impl<B, C: fmt::Debug> fmt::Debug for HttpClient<B, C> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.client.fmt(formatter)
    }
}

impl<B> HttpClient<B>
where
    B: hyper::body::Body + Send,
    B::Data: Send,
{
    /// HTTPS-or-HTTP client; fails when the system certificates cannot load.
    pub(crate) fn https() -> io::Result<Self> {
        Ok(Self {
            client: Client::builder(TokioExecutor::new()).build(crate::tls::https_connector()?),
        })
    }
}

impl<B> HttpClient<B, HttpConnector>
where
    B: hyper::body::Body + Send,
    B::Data: Send,
{
    /// Plain HTTP client that never loads certificates.
    pub(crate) fn http() -> Self {
        Self {
            client: Client::builder(TokioExecutor::new()).build_http(),
        }
    }
}

impl<B, C> HttpClient<B, C>
where
    C: Connect + Clone + Send + Sync + 'static,
    B: hyper::body::Body + Send + Unpin + 'static,
    B::Data: Send,
    B::Error: Into<BoxError>,
{
    /// Sends `request` and collects at most `max_body` bytes of a successful
    /// response, all within `deadline`.
    pub(crate) async fn send(
        &self,
        request: Request<B>,
        max_body: usize,
        deadline: Duration,
    ) -> Result<Bytes, HttpError> {
        timeout(deadline, async {
            let response = self
                .client
                .request(request)
                .await
                .map_err(HttpError::Transport)?;
            if !response.status().is_success() {
                return Err(HttpError::Status(response.status()));
            }
            Ok(Limited::new(response.into_body(), max_body)
                .collect()
                .await
                .map_err(HttpError::Body)?
                .to_bytes())
        })
        .await
        .map_err(|_| HttpError::Timeout)?
    }

    /// Sends `request` and returns the response head within `deadline`,
    /// whatever its status. The caller reads and bounds the body.
    pub(crate) async fn open(
        &self,
        request: Request<B>,
        deadline: Duration,
    ) -> Result<hyper::Response<hyper::body::Incoming>, HttpError> {
        timeout(deadline, self.client.request(request))
            .await
            .map_err(|_| HttpError::Timeout)?
            .map_err(HttpError::Transport)
    }

    /// [`Self::send`], then decodes the body as JSON. Each step's error
    /// converts into the adapter's error type.
    pub(crate) async fn send_json<T, E>(
        &self,
        request: Request<B>,
        max_body: usize,
        deadline: Duration,
    ) -> Result<T, E>
    where
        T: DeserializeOwned,
        E: From<HttpError> + From<serde_json::Error>,
    {
        let body = self.send(request, max_body, deadline).await?;
        Ok(serde_json::from_slice(&body)?)
    }
}

#[cfg(test)]
mod tests {
    use http_body_util::Empty;
    use tokio::{
        io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
        net::TcpListener,
    };

    use super::*;
    use crate::{
        sources::{media_server::ServerError, mpc::MpcError, vlc::VlcError},
        test_support::HttpRequest,
    };

    type TestResult = Result<(), Box<dyn Error + Send + Sync>>;

    async fn listener() -> io::Result<(TcpListener, String)> {
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let uri = format!("http://{}/", listener.local_addr()?);
        Ok((listener, uri))
    }

    fn get(uri: &str) -> Result<Request<Empty<Bytes>>, hyper::http::Error> {
        Request::get(uri).body(Empty::new())
    }

    #[tokio::test]
    async fn the_body_limit_admits_exactly_the_limit() -> TestResult {
        let client = HttpClient::http();
        for (limit, admitted) in [(5, true), (4, false)] {
            let (listener, uri) = listener().await?;
            let server = tokio::spawn(async move {
                HttpRequest::accept(&listener)
                    .await?
                    .reply("200 OK", "12345")
                    .await
            });
            let result = client.send(get(&uri)?, limit, Duration::from_secs(5)).await;
            match result {
                Ok(body) => {
                    assert!(admitted, "{limit} admitted {body:?}");
                    assert_eq!(&body[..], b"12345");
                }
                Err(HttpError::Body(_)) => assert!(!admitted, "{limit} rejected the body"),
                Err(error) => return Err(format!("{error:?}").into()),
            }
            server.await??;
        }
        Ok(())
    }

    #[tokio::test]
    async fn the_deadline_covers_a_stalled_body() -> TestResult {
        let (listener, uri) = listener().await?;
        let (release, released) = tokio::sync::oneshot::channel::<()>();
        let server = tokio::spawn(async move {
            let (stream, _) = listener.accept().await?;
            let mut stream = BufReader::new(stream);
            let mut line = String::new();
            while stream.read_line(&mut line).await? > 2 {
                line.clear();
            }
            // The head and part of the body arrive at once; the rest never does.
            stream
                .get_mut()
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 10\r\n\r\n12345")
                .await?;
            let _ = released.await;
            io::Result::Ok(())
        });
        let result = HttpClient::http()
            .send(get(&uri)?, 1024, Duration::from_millis(200))
            .await;
        assert!(matches!(result, Err(HttpError::Timeout)), "{result:?}");
        drop(release);
        server.await??;
        Ok(())
    }

    #[tokio::test]
    async fn an_unsuccessful_status_is_reported_without_reading_its_body() -> TestResult {
        for status in [StatusCode::UNAUTHORIZED, StatusCode::FORBIDDEN] {
            let (listener, uri) = listener().await?;
            let server = tokio::spawn(async move {
                let line = format!(
                    "{} {}",
                    status.as_str(),
                    status.canonical_reason().unwrap_or("")
                );
                // A body beyond the limit does not matter: it is never read.
                HttpRequest::accept(&listener)
                    .await?
                    .reply(&line, &"x".repeat(64))
                    .await
            });
            let result = HttpClient::http()
                .send(get(&uri)?, 1, Duration::from_secs(5))
                .await;
            assert!(
                matches!(result, Err(HttpError::Status(code)) if code == status),
                "{result:?}"
            );
            server.await??;
            // Authenticated adapters name the credential; MPC keeps the status.
            assert!(matches!(
                VlcError::from(HttpError::Status(status)),
                VlcError::Authentication
            ));
            assert!(matches!(
                ServerError::from(HttpError::Status(status)),
                ServerError::Authentication
            ));
            assert!(matches!(
                MpcError::from(HttpError::Status(status)),
                MpcError::Http(code) if code == status
            ));
        }
        assert!(matches!(
            VlcError::from(HttpError::Status(StatusCode::NOT_FOUND)),
            VlcError::Http(StatusCode::NOT_FOUND)
        ));
        Ok(())
    }

    #[tokio::test]
    async fn json_decoding_errors_convert_into_the_adapter_error() -> TestResult {
        let (listener, uri) = listener().await?;
        let server = tokio::spawn(async move {
            HttpRequest::accept(&listener)
                .await?
                .reply("200 OK", "{not json")
                .await
        });
        let result: Result<serde_json::Value, VlcError> = HttpClient::http()
            .send_json(get(&uri)?, 1024, Duration::from_secs(5))
            .await;
        assert!(matches!(result, Err(VlcError::Json(_))), "{result:?}");
        server.await??;
        Ok(())
    }
}
