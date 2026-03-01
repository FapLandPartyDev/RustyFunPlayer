//! Resolved media and script files from local-network libraries.

use std::{io, time::Duration};

use http_body_util::Full;
use hyper::{Method, Request, StatusCode, body::Bytes, header};
use serde::de::DeserializeOwned;
use tokio::{net, time::timeout};
use tokio_util::sync::CancellationToken;
use url::{Host, Url};

use crate::http::{HttpClient, HttpError};

pub mod catalog;
mod faptap;
mod stash;
#[cfg(test)]
mod tests;
mod xbvr;

pub use faptap::FapTapVideo;
pub use stash::StashScene;
pub use xbvr::{File as XbvrFile, XbvrScene};

const DEADLINE: Duration = Duration::from_secs(4);
const MAX_METADATA: usize = 4 * 1024 * 1024;
const MAX_SCRIPT: usize = 8 * 1024 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum LibraryError {
    #[error("Enter a valid HTTP or HTTPS library endpoint")]
    Endpoint,
    #[error("Invalid library API key")]
    Key,
    #[error("The system certificate store could not be loaded")]
    Certificates(#[source] io::Error),
    #[error("The library did not respond")]
    Transport(#[from] hyper_util::client::legacy::Error),
    #[error("The library request timed out")]
    Timeout,
    #[error("The library request was superseded")]
    Cancelled,
    #[error("The library returned HTTP {0}")]
    Status(StatusCode),
    #[error("The library response was malformed or too large")]
    Response,
    #[error("The library returned a script outside the configured endpoint")]
    ScriptEndpoint,
}

impl From<HttpError> for LibraryError {
    fn from(error: HttpError) -> Self {
        match error {
            HttpError::Transport(error) => Self::Transport(error),
            HttpError::Status(status) => Self::Status(status),
            HttpError::Timeout => Self::Timeout,
            HttpError::Body(_) => Self::Response,
        }
    }
}

#[derive(Debug)]
pub struct Library {
    base: Url,
    key: Option<header::HeaderValue>,
    /// A session cookie the library gave, sent back with each request.
    cookie: Option<header::HeaderValue>,
    client: HttpClient<Full<Bytes>>,
}

impl Library {
    pub fn new(endpoint: &str, key: Option<&str>) -> Result<Self, LibraryError> {
        let base = crate::sources::media_server::normalize_endpoint(endpoint)
            .map_err(|_| LibraryError::Endpoint)?;
        let key = key
            .map(str::trim)
            .filter(|key| !key.is_empty())
            .map(|key| {
                let mut header =
                    header::HeaderValue::from_str(key).map_err(|_| LibraryError::Key)?;
                header.set_sensitive(true);
                Ok::<_, LibraryError>(header)
            })
            .transpose()?;
        Ok(Self {
            base,
            key,
            cookie: None,
            client: HttpClient::https().map_err(LibraryError::Certificates)?,
        })
    }

    fn route(&self, path: &[&str]) -> Url {
        let mut url = self.base.clone();
        if let Ok(mut segments) = url.path_segments_mut() {
            segments.pop_if_empty().extend(path);
        }
        url
    }

    async fn matches(&self, media: &Url, cancel: &CancellationToken) -> bool {
        if !matches!(media.scheme(), "http" | "https")
            || media.port_or_known_default() != self.base.port_or_known_default()
            || !self.owns_path(media)
        {
            return false;
        }
        if media.host() == self.base.host() {
            return true;
        }
        if !loopback(&self.base) {
            // Distinct virtual hosts can serve unrelated inventories on the
            // same IP. Only a loopback configuration accepts a local alias.
            return false;
        }
        let Some(media_host) = media.host_str() else {
            return false;
        };
        let local_alias = async {
            Ok::<_, io::Error>(
                net::lookup_host((media_host, 0))
                    .await?
                    .filter(|ip| !ip.ip().is_unspecified())
                    .any(|address| {
                        // Binding port zero checks local interfaces without
                        // sending a network request to the media host.
                        std::net::UdpSocket::bind(address).is_ok()
                    }),
            )
        };
        tokio::select! {
            biased;
            () = cancel.cancelled() => false,
            result = timeout(DEADLINE, local_alias) => matches!(result, Ok(Ok(true))),
        }
    }

    fn owns_path(&self, url: &Url) -> bool {
        url.path().starts_with(self.base.path())
    }

    async fn get_json<T: DeserializeOwned>(
        &self,
        segments: &[&str],
        cancel: &CancellationToken,
    ) -> Result<T, LibraryError> {
        self.json(Method::GET, self.route(segments), Bytes::new(), cancel)
            .await
    }

    async fn json<T: DeserializeOwned>(
        &self,
        method: Method,
        url: Url,
        body: Bytes,
        cancel: &CancellationToken,
    ) -> Result<T, LibraryError> {
        let data = self
            .request(method, url, body, MAX_METADATA, cancel)
            .await?;
        serde_json::from_slice(&data).map_err(|_| LibraryError::Response)
    }

    pub async fn fetch_script(
        &self,
        url: Url,
        cancel: &CancellationToken,
    ) -> Result<Bytes, LibraryError> {
        if url.origin() != self.base.origin()
            || !self.owns_path(&url)
            || !url.username().is_empty()
            || url.password().is_some()
        {
            return Err(LibraryError::ScriptEndpoint);
        }
        self.request(Method::GET, url, Bytes::new(), MAX_SCRIPT, cancel)
            .await
    }

    async fn request(
        &self,
        method: Method,
        url: Url,
        body: Bytes,
        max_body: usize,
        cancel: &CancellationToken,
    ) -> Result<Bytes, LibraryError> {
        let mut request = Request::builder().method(method).uri(url.as_str()).header(
            header::ACCEPT,
            "application/json, application/graphql-response+json",
        );
        if let Some(key) = &self.key {
            request = request.header("apikey", key.clone());
        }
        if let Some(cookie) = &self.cookie {
            request = request.header(header::COOKIE, cookie.clone());
        }
        if !body.is_empty() {
            request = request.header(header::CONTENT_TYPE, "application/json");
        }
        let request = request
            .body(Full::new(body))
            .map_err(|_| LibraryError::Endpoint)?;
        tokio::select! {
            biased;
            () = cancel.cancelled() => Err(LibraryError::Cancelled),
            result = self.client.send(request, max_body, DEADLINE) => Ok(result?),
        }
    }
}

/// FapTap's `at,pos` lines rewritten as a funscript, for the `faptap_csv`
/// fuzz target.
#[cfg(feature = "fuzz")]
pub fn fuzz_faptap_csv(text: &str) -> String {
    faptap::csv_funscript(text)
}

fn loopback(url: &Url) -> bool {
    url.host().is_some_and(|host| match host {
        Host::Domain(host) => host.eq_ignore_ascii_case("localhost"),
        Host::Ipv4(address) => address.is_loopback(),
        Host::Ipv6(address) => address.is_loopback(),
    })
}

fn query_id(url: &Url, name: &str) -> Option<u64> {
    url.query_pairs()
        .find(|(key, _)| key == name)
        .and_then(|(_, value)| parse_id(&value))
}

fn parse_id(value: &str) -> Option<u64> {
    if !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    value.parse().ok().filter(|&id| id != 0)
}
