use serde::Deserialize;
use tokio_util::sync::CancellationToken;
use url::Url;

use super::{Library, LibraryError, parse_id};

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
