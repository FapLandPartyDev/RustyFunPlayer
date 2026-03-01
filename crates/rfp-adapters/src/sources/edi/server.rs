//! The HTTP interface EDI games call on `localhost:5000`. Games under Proton
//! reach it through Wine's host sockets like native ones.

use std::{
    convert::Infallible,
    net::{Ipv4Addr, Ipv6Addr, SocketAddr},
    path::Path,
    sync::Arc,
};

use http_body_util::{BodyExt, Full};
use hyper::{
    Method, Request, Response, StatusCode,
    body::{Bytes, Incoming},
    header,
    service::service_fn,
};
use hyper_util::rt::TokioIo;
use percent_encoding::percent_decode_str;
use serde::Serialize;
use tokio::{
    net::TcpListener,
    sync::{mpsc, oneshot},
};
use tokio_util::sync::CancellationToken;

use super::gallery::{Gallery, MUTED_VARIANT};
use crate::loopback::{local_origin, loopback_host, same_user};

/// A request a game made, after routing.
#[derive(Clone, Debug, PartialEq)]
pub enum EdiRequest {
    Play { name: String, seek: i64 },
    Stop,
    Pause { until_resume: bool },
    Resume { at_current_time: bool },
    Intensity(u8),
}

impl std::fmt::Display for EdiRequest {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Play { name, seek: 0 } => write!(formatter, "Play {name}"),
            Self::Play { name, seek } => write!(formatter, "Play {name} at {seek} ms"),
            Self::Stop => formatter.write_str("Stop"),
            Self::Pause { until_resume: true } => formatter.write_str("Pause until resume"),
            Self::Pause { .. } => formatter.write_str("Pause"),
            Self::Resume {
                at_current_time: true,
            } => formatter.write_str("Resume at current time"),
            Self::Resume { .. } => formatter.write_str("Resume"),
            Self::Intensity(intensity) => write!(formatter, "Intensity {intensity}%"),
        }
    }
}

/// Requests reach the player in order; each is answered once applied.
pub(super) type Requests = mpsc::Sender<(EdiRequest, oneshot::Sender<()>)>;

/// Asks the player to read the gallery again if it changed on disk; each is
/// answered once the gallery is current.
pub(super) type Refreshes = mpsc::Sender<oneshot::Sender<()>>;

/// What the routes read besides the player.
pub(super) struct Shared {
    pub requests: Requests,
    pub refreshes: Refreshes,
    pub gallery: tokio::sync::watch::Receiver<(Arc<Gallery>, String)>,
}

pub(super) async fn bind(port: u16) -> std::io::Result<Vec<TcpListener>> {
    let ipv4 = TcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, port))).await?;
    let port = ipv4.local_addr()?.port();
    let mut listeners = vec![ipv4];
    // Windows and Wine try ::1 first for localhost. Hosts without IPv6
    // still serve games on 127.0.0.1.
    if let Ok(ipv6) = TcpListener::bind(SocketAddr::from((Ipv6Addr::LOCALHOST, port))).await {
        listeners.push(ipv6);
    }
    Ok(listeners)
}

pub(super) async fn serve(listener: TcpListener, shared: Arc<Shared>, stop: CancellationToken) {
    loop {
        let (stream, peer) = tokio::select! {
            () = stop.cancelled() => return,
            accepted = listener.accept() => match accepted {
                Ok(accepted) => accepted,
                Err(_) => continue,
            },
        };
        // Games under Wine and Proton run as this user like native ones.
        if stream
            .local_addr()
            .is_ok_and(|local| !same_user(peer, local))
        {
            continue;
        }
        let _ = stream.set_nodelay(true);
        let shared = shared.clone();
        let stop = stop.clone();
        tokio::spawn(async move {
            let service = service_fn(move |request| {
                let shared = shared.clone();
                async move { Ok::<_, Infallible>(respond(request, &shared).await) }
            });
            let connection = hyper::server::conn::http1::Builder::new()
                .keep_alive(true)
                .serve_connection(TokioIo::new(stream), service);
            tokio::pin!(connection);
            tokio::select! {
                () = stop.cancelled() => connection.as_mut().graceful_shutdown(),
                _ = connection.as_mut() => return,
            }
            let _ = connection.await;
        });
    }
}

type Reply = Response<Full<Bytes>>;

fn reply(status: StatusCode, content_type: Option<&str>, body: impl Into<Bytes>) -> Reply {
    let mut response = Response::new(Full::new(body.into()));
    *response.status_mut() = status;
    let headers = response.headers_mut();
    if let Some(content_type) =
        content_type.and_then(|value| header::HeaderValue::from_str(value).ok())
    {
        headers.insert(header::CONTENT_TYPE, content_type);
    }
    response
}

/// JSON in the field order EDI writes.
fn json(value: &impl Serialize) -> Reply {
    reply(
        StatusCode::OK,
        Some("application/json; charset=utf-8"),
        serde_json::to_vec(value).unwrap_or_default(),
    )
}

/// ASP.NET's message for a parameter value that does not bind.
fn unbound(value: &str) -> String {
    if value.is_empty() {
        "The value '' is invalid.".into()
    } else {
        format!("The value '{value}' is not valid.")
    }
}

#[derive(Serialize)]
struct Problem<'a> {
    r#type: &'static str,
    title: &'static str,
    status: u16,
    errors: std::collections::BTreeMap<&'a str, [String; 1]>,
    #[serde(rename = "traceId")]
    trace_id: String,
}

/// ASP.NET's response to a parameter that fails binding or validation.
fn invalid(parameter: &str, message: String) -> Reply {
    let mut trace = [0_u8; 24];
    let _ = getrandom::fill(&mut trace);
    let hex: String = trace.iter().map(|byte| format!("{byte:02x}")).collect();
    let problem = Problem {
        r#type: "https://tools.ietf.org/html/rfc9110#section-15.5.1",
        title: "One or more validation errors occurred.",
        status: 400,
        errors: [(parameter, [message])].into_iter().collect(),
        trace_id: format!("00-{}-{}-00", &hex[..32], &hex[32..]),
    };
    reply(
        StatusCode::BAD_REQUEST,
        Some("application/problem+json; charset=utf-8"),
        serde_json::to_vec(&problem).unwrap_or_default(),
    )
}

/// The first query value of `name`, compared without case like ASP.NET.
fn query(query: Option<&str>, name: &str) -> Option<String> {
    query?.split('&').find_map(|pair| {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        let key = decode(key);
        key.eq_ignore_ascii_case(name).then(|| decode(value))
    })
}

fn decode(text: &str) -> String {
    percent_decode_str(&text.replace('+', " "))
        .decode_utf8_lossy()
        .into_owned()
}

enum Bound<T> {
    Value(T),
    Invalid(Reply),
}

fn bool_parameter(request_query: Option<&str>, name: &str) -> Bound<bool> {
    match query(request_query, name) {
        None => Bound::Value(false),
        Some(value) => match value.trim().to_ascii_lowercase().as_str() {
            "true" => Bound::Value(true),
            "false" => Bound::Value(false),
            _ => Bound::Invalid(invalid(name, unbound(&value))),
        },
    }
}

/// Why a request was refused before routing.
#[derive(Debug, PartialEq)]
enum Refusal {
    /// DNS rebinding: a page reached loopback through its own domain.
    Host,
    /// A web page on another site, which could otherwise move the device and
    /// read the gallery.
    Origin,
}

/// Games send no browser headers. Browsers name the calling page in
/// `Origin`, or mark its requests `Sec-Fetch-Site: cross-site`. Pages served
/// from this computer or from a game's own package may call; other pages may
/// not. Returns the origin to allow in the reply.
fn admit(headers: &header::HeaderMap) -> Result<Option<header::HeaderValue>, Refusal> {
    if let Some(host) = headers.get(header::HOST)
        && !host.to_str().is_ok_and(loopback_host)
    {
        return Err(Refusal::Host);
    }
    if let Some(origin) = headers.get(header::ORIGIN) {
        return if origin.to_str().is_ok_and(local_origin) {
            Ok(Some(origin.clone()))
        } else {
            Err(Refusal::Origin)
        };
    }
    if headers
        .get("sec-fetch-site")
        .is_some_and(|site| site.as_bytes().eq_ignore_ascii_case(b"cross-site"))
    {
        return Err(Refusal::Origin);
    }
    Ok(None)
}

async fn respond(request: Request<Incoming>, shared: &Shared) -> Reply {
    match admit(request.headers()) {
        Ok(origin) => {
            let mut response = route(request, shared).await;
            if let Some(origin) = origin {
                let headers = response.headers_mut();
                headers.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, origin);
                headers.insert(header::VARY, header::HeaderValue::from_static("Origin"));
            }
            response
        }
        Err(refusal) => {
            log::warn!(
                "EDI refused {} {} from {}",
                request.method(),
                request.uri().path(),
                match refusal {
                    Refusal::Host => "a page reached through another host name",
                    Refusal::Origin => "a web page on another site",
                }
            );
            reply(StatusCode::FORBIDDEN, None, Bytes::new())
        }
    }
}

async fn route(request: Request<Incoming>, shared: &Shared) -> Reply {
    let method = request.method().clone();
    let path = request.uri().path().to_owned();
    let request_query = request.uri().query().map(str::to_owned);
    // Read and drop the body so the connection can serve the next request.
    let _ = request.into_body().collect().await;
    if method == Method::OPTIONS {
        let mut response = reply(StatusCode::NO_CONTENT, None, Bytes::new());
        let headers = response.headers_mut();
        headers.insert(
            header::ACCESS_CONTROL_ALLOW_METHODS,
            header::HeaderValue::from_static("GET, POST, PUT, DELETE, OPTIONS"),
        );
        headers.insert(
            header::ACCESS_CONTROL_ALLOW_HEADERS,
            header::HeaderValue::from_static("*"),
        );
        return response;
    }
    let segments: Vec<String> = path
        .trim_matches('/')
        .split('/')
        .filter(|segment| !segment.is_empty())
        .map(|segment| percent_decode_str(segment).decode_utf8_lossy().into_owned())
        .collect();
    let lower: Vec<String> = segments
        .iter()
        .map(|segment| segment.to_ascii_lowercase())
        .collect();
    let lower: Vec<&str> = lower.iter().map(String::as_str).collect();
    let query_text = request_query.as_deref();
    let playback = method == Method::GET || method == Method::POST;
    let request = match lower.as_slice() {
        ["edi", "play", _] if playback => {
            let seek = match query(query_text, "seek") {
                None => 0,
                Some(value) => match value.trim().parse::<i64>() {
                    Ok(seek) => seek,
                    Err(_) => return invalid("seek", unbound(&value)),
                },
            };
            EdiRequest::Play {
                name: segments[2].clone(),
                seek,
            }
        }
        ["edi", "stop"] if playback => EdiRequest::Stop,
        ["edi", "pause"] if playback => match bool_parameter(query_text, "untilResume") {
            Bound::Value(until_resume) => EdiRequest::Pause { until_resume },
            Bound::Invalid(reply) => return reply,
        },
        ["edi", "resume"] if playback => match bool_parameter(query_text, "AtCurrentTime") {
            Bound::Value(at_current_time) => EdiRequest::Resume { at_current_time },
            Bound::Invalid(reply) => return reply,
        },
        ["edi", "intensity", _] if playback => match segments[2].trim().parse::<i32>() {
            Ok(intensity @ 0..=100) => EdiRequest::Intensity(intensity as u8),
            Ok(_) => {
                return invalid("max", "The field max must be between 0 and 100.".into());
            }
            Err(_) => return invalid("max", unbound(&segments[2])),
        },
        ["edi", "definitions"] if method == Method::GET => {
            // Games read the definitions when they connect. CubiLink reads
            // them again after syncing its scripts, which EDI only picks up
            // when it restarts.
            let (refreshed, done) = oneshot::channel();
            if shared.refreshes.send(refreshed).await.is_ok() {
                let _ = done.await;
            }
            return json(&definitions(&shared.gallery.borrow().0));
        }
        ["edi", "channels"] if method == Method::GET => return json(&["main"]),
        ["edi", "assets"] if method == Method::GET => {
            return json(&assets(&shared.gallery.borrow().0));
        }
        ["edi", "assets", ..] if method == Method::GET => {
            let root = shared.gallery.borrow().0.directory.clone();
            let parts = segments[2..].to_vec();
            return tokio::task::spawn_blocking(move || asset(&root, &parts))
                .await
                .unwrap_or_else(|_| reply(StatusCode::INTERNAL_SERVER_ERROR, None, Bytes::new()));
        }
        ["devices"] if method == Method::GET => {
            let (gallery, variant) = &*shared.gallery.borrow();
            return json(&devices(gallery, variant));
        }
        [
            "edi",
            "play" | "stop" | "pause" | "resume" | "intensity" | "definitions" | "channels",
            ..,
        ]
        | ["devices"] => {
            return reply(StatusCode::METHOD_NOT_ALLOWED, None, Bytes::new());
        }
        _ => return reply(StatusCode::NOT_FOUND, None, Bytes::new()),
    };
    let (applied, done) = oneshot::channel();
    if shared.requests.send((request, applied)).await.is_ok() {
        let _ = done.await;
    }
    reply(StatusCode::OK, None, Bytes::new())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DefinitionReply<'a> {
    name: &'a str,
    r#type: &'static str,
    file_name: &'a str,
    start_time: i64,
    end_time: i64,
    duration: i64,
    r#loop: bool,
    description: Option<&'a str>,
}

fn definitions(gallery: &Gallery) -> Vec<DefinitionReply<'_>> {
    gallery
        .definitions
        .iter()
        .map(|definition| DefinitionReply {
            name: &definition.name,
            r#type: definition.kind.name(),
            file_name: &definition.file_name,
            start_time: definition.start,
            end_time: definition.end,
            duration: definition.duration(),
            r#loop: definition.looped,
            description: definition.description.as_deref(),
        })
        .collect()
}

fn assets(gallery: &Gallery) -> Vec<String> {
    let directory = &gallery.directory;
    let mut files = Vec::new();
    let mut folders = vec![directory.clone()];
    while let Some(folder) = folders.pop() {
        let Ok(entries) = std::fs::read_dir(&folder) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                folders.push(path);
            } else if let Ok(relative) = path.strip_prefix(directory) {
                files.push(format!(
                    "/Edi/Assets/{}",
                    relative.to_string_lossy().replace('\\', "/")
                ));
            }
        }
    }
    files.sort();
    files
}

/// One file listed by `/Edi/Assets`. The decoded path must name a regular
/// file that stays inside the gallery folder once links are resolved.
fn asset(root: &Path, parts: &[String]) -> Reply {
    let not_found = || reply(StatusCode::NOT_FOUND, None, Bytes::new());
    if parts
        .iter()
        .any(|part| matches!(part.as_str(), "." | "..") || part.contains(['/', '\\', '\0']))
    {
        return not_found();
    }
    let Ok(root) = root.canonicalize() else {
        return not_found();
    };
    let Ok(path) = parts
        .iter()
        .fold(root.clone(), |path, part| path.join(part))
        .canonicalize()
    else {
        return not_found();
    };
    if !path.starts_with(&root) || !path.is_file() {
        return not_found();
    }
    match std::fs::read(&path) {
        Ok(body) => reply(StatusCode::OK, Some(content_type(&path)), body),
        Err(_) => not_found(),
    }
}

fn content_type(path: &Path) -> &'static str {
    let extension = path
        .extension()
        .map(|extension| extension.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    match extension.as_str() {
        "funscript" | "json" => "application/json",
        "csv" => "text/csv",
        "txt" => "text/plain",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "mp3" => "audio/mpeg",
        "ogg" => "audio/ogg",
        "wav" => "audio/wav",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        _ => "application/octet-stream",
    }
}

/// The shape EDI 1.0.4 reports for each device.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DeviceReply<'a> {
    name: &'static str,
    variants: Vec<&'a str>,
    is_ready: bool,
    selected_variant: &'a str,
    channel: Option<&'a str>,
    min: u8,
    max: u8,
    #[serde(rename = "offsetMS")]
    offset_ms: Option<i64>,
}

fn devices<'a>(gallery: &'a Gallery, variant: &'a str) -> [DeviceReply<'a>; 1] {
    [DeviceReply {
        name: "RustyFunPlayer",
        variants: gallery
            .variants
            .iter()
            .map(String::as_str)
            .chain([MUTED_VARIANT])
            .collect(),
        is_ready: true,
        selected_variant: variant,
        channel: None,
        min: 0,
        max: 100,
        offset_ms: None,
    }]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(pairs: &[(&'static str, &'static str)]) -> header::HeaderMap {
        pairs
            .iter()
            .map(|(name, value)| {
                (
                    header::HeaderName::from_static(name),
                    header::HeaderValue::from_static(value),
                )
            })
            .collect()
    }

    #[test]
    fn games_and_local_pages_are_admitted() {
        for request in [
            // .NET and Unity clients under Wine and Proton.
            headers(&[("host", "localhost:5000")]),
            headers(&[("host", "127.0.0.1:5000")]),
            headers(&[("host", "[::1]:5000")]),
            // HTTP/1.0 clients may send no Host.
            headers(&[]),
            // The address bar.
            headers(&[("host", "localhost:5000"), ("sec-fetch-site", "none")]),
        ] {
            assert_eq!(admit(&request), Ok(None), "{request:?}");
        }
        for (origin, site) in [
            ("http://localhost:8080", "same-site"),
            ("http://127.0.0.1:5000", "same-origin"),
            ("file://", "cross-site"),
            ("chrome-extension://abcdefghijklmnop", "cross-site"),
        ] {
            let request = header::HeaderMap::from_iter([
                (
                    header::HOST,
                    header::HeaderValue::from_static("localhost:5000"),
                ),
                (header::ORIGIN, header::HeaderValue::from_static(origin)),
                (
                    header::HeaderName::from_static("sec-fetch-site"),
                    header::HeaderValue::from_static(site),
                ),
            ]);
            assert_eq!(
                admit(&request),
                Ok(Some(header::HeaderValue::from_static(origin))),
                "{origin}"
            );
        }
    }

    #[test]
    fn other_sites_and_host_names_are_refused() {
        // DNS rebinding.
        assert_eq!(
            admit(&headers(&[("host", "rebind.example:5000")])),
            Err(Refusal::Host)
        );
        for request in [
            headers(&[
                ("host", "localhost:5000"),
                ("origin", "https://evil.example"),
            ]),
            headers(&[
                ("host", "localhost:5000"),
                ("origin", "http://localhost.evil.example"),
            ]),
            // A sandboxed frame on any site.
            headers(&[("host", "localhost:5000"), ("origin", "null")]),
            // An image or a link on another site sends no Origin.
            headers(&[("host", "localhost:5000"), ("sec-fetch-site", "cross-site")]),
        ] {
            assert_eq!(admit(&request), Err(Refusal::Origin), "{request:?}");
        }
    }
}
