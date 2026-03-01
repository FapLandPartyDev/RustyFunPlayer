use http_body_util::Full;
use hyper::{Request, body::Bytes, header};
use serde::Deserialize;
use tokio_util::sync::CancellationToken;
use url::Url;

use super::{DEADLINE, Library, LibraryError, parse_id};

pub const ENDPOINT: &str = "https://faptap.net";

#[derive(Debug)]
pub struct FapTapVideo {
    pub id: u64,
    pub name: String,
    pub script: Option<Url>,
}

impl Library {
    pub async fn faptap_video(
        &self,
        media: &Url,
        cancel: &CancellationToken,
    ) -> Result<Option<FapTapVideo>, LibraryError> {
        #[derive(Deserialize)]
        struct Response {
            data: Option<Video>,
        }
        #[derive(Deserialize)]
        struct Video {
            id: String,
            #[serde(default)]
            name: Option<String>,
            #[serde(default)]
            script: Option<Script>,
        }
        #[derive(Deserialize)]
        struct Script {
            #[serde(default)]
            url: Option<String>,
        }

        let Some(id) = video_id(media) else {
            return Ok(None);
        };
        let response: Response = self
            .get_json(&["api", "videos", &id.to_string()], cancel)
            .await?;
        let Some(video) = response.data else {
            return Ok(None);
        };
        if parse_id(&video.id) != Some(id) {
            return Err(LibraryError::Response);
        }
        // The site resolves a relative script against its asset route.
        let assets = self.route(&["api", "assets", ""]);
        let script = video
            .script
            .and_then(|script| script.url)
            .filter(|url| !url.is_empty())
            .map(|url| assets.join(&url).map_err(|_| LibraryError::Response))
            .transpose()?;
        Ok(Some(FapTapVideo {
            id,
            name: video.name.unwrap_or_default(),
            script,
        }))
    }

    /// Visits the watch page of `video` the way a browser does. FapTap
    /// serves scripts only with the `track_token` cookie its pages hand out,
    /// and answers HTTP 401 without it.
    pub async fn faptap_visit(
        &mut self,
        video: u64,
        cancel: &CancellationToken,
    ) -> Result<(), LibraryError> {
        let page = self.route(&["v", &video.to_string()]);
        let request = Request::head(page.as_str())
            .body(Full::new(Bytes::new()))
            .map_err(|_| LibraryError::Endpoint)?;
        let response = tokio::select! {
            biased;
            () = cancel.cancelled() => return Err(LibraryError::Cancelled),
            result = self.client.open(request, DEADLINE) => result?,
        };
        if !response.status().is_success() {
            return Err(LibraryError::Status(response.status()));
        }
        if let Some(cookie) = track_token(response.headers()) {
            self.cookie = Some(cookie);
        }
        Ok(())
    }
}

/// The `track_token=…` pair of a FapTap response's cookies.
fn track_token(headers: &header::HeaderMap) -> Option<header::HeaderValue> {
    headers
        .get_all(header::SET_COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .filter_map(|value| value.split(';').next())
        .map(str::trim)
        .find(|pair| {
            pair.strip_prefix("track_token=")
                .is_some_and(|token| !token.is_empty())
        })
        .and_then(|pair| {
            let mut value = header::HeaderValue::from_str(pair).ok()?;
            value.set_sensitive(true);
            Some(value)
        })
}

/// The video a FapTap watch page plays, also inside a playlist.
pub(super) fn video_id(media: &Url) -> Option<u64> {
    let host = media.host_str()?;
    if !matches!(media.scheme(), "http" | "https")
        || !(host.eq_ignore_ascii_case("faptap.net") || host.eq_ignore_ascii_case("www.faptap.net"))
    {
        return None;
    }
    let mut path = media.path().strip_prefix('/')?.split('/');
    if !matches!(path.next(), Some("v" | "watch")) {
        return None;
    }
    let id = parse_id(path.next()?)?;
    match (path.next(), path.next()) {
        (None | Some(""), None) => Some(id),
        _ => None,
    }
}

/// FapTap serves most scripts as `at,pos` lines in milliseconds and percent.
/// Rewrite them as a funscript so they pass the same reader and validation.
pub(super) fn csv_funscript(text: &str) -> String {
    let actions: Vec<_> = text
        .lines()
        .filter_map(|line| {
            let (at, pos) = line.trim().split_once(',')?;
            let at: f64 = at.trim().parse().ok()?;
            let pos: f64 = pos.trim().parse().ok()?;
            (at.is_finite() && pos.is_finite()).then(|| serde_json::json!({"at": at, "pos": pos}))
        })
        .collect();
    serde_json::json!({ "actions": actions }).to_string()
}
