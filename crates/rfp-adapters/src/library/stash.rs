use hyper::{Method, body::Bytes};
use serde::Deserialize;
use tokio_util::sync::CancellationToken;
use url::Url;

use super::{Library, LibraryError, parse_id, query_id};

#[derive(Debug)]
pub struct StashScene {
    pub id: u64,
    pub title: String,
    pub primary_path: Option<String>,
    pub funscript: Option<Url>,
}

impl Library {
    pub async fn stash_scene(
        &self,
        media: &Url,
        cancel: &CancellationToken,
    ) -> Result<Option<StashScene>, LibraryError> {
        const QUERY: &str = "query RfpScene($id: ID!) { findScene(id: $id) { id title files { path } paths { funscript } } }";
        #[derive(Deserialize)]
        struct QueryResponse {
            data: Option<QueryData>,
        }
        #[derive(Deserialize)]
        struct QueryData {
            #[serde(rename = "findScene")]
            scene: Option<Scene>,
        }
        #[derive(Deserialize)]
        struct Scene {
            id: String,
            title: Option<String>,
            files: Vec<File>,
            paths: Paths,
        }
        #[derive(Deserialize)]
        struct File {
            path: String,
        }
        #[derive(Deserialize)]
        struct Paths {
            funscript: Option<String>,
        }

        let Some(id) = scene_id(media, self.base.path()) else {
            return Ok(None);
        };
        if !self.matches(media, cancel).await {
            return Ok(None);
        }
        let variables = serde_json::json!({"query": QUERY, "variables": {"id": id.to_string()}});
        let body = Bytes::from(variables.to_string());
        let response: QueryResponse = self
            .json(Method::POST, self.route(&["graphql"]), body, cancel)
            .await?;
        let Some(scene) = response.data.ok_or(LibraryError::Response)?.scene else {
            return Ok(None);
        };
        if parse_id(&scene.id) != Some(id) {
            return Err(LibraryError::Response);
        }
        let funscript = scene
            .paths
            .funscript
            .filter(|path| !path.is_empty())
            .map(|path| self.base.join(&path).map_err(|_| LibraryError::Response))
            .transpose()?;
        Ok(Some(StashScene {
            id,
            title: scene.title.unwrap_or_default(),
            primary_path: scene.files.into_iter().next().map(|primary| primary.path),
            funscript,
        }))
    }
}

pub(super) fn scene_id(media: &Url, mount: &str) -> Option<u64> {
    let relative = media.path().strip_prefix(mount)?;
    // Chromium reports the enclosing page for blob-backed video sources.
    if let Some(id) = relative.strip_prefix("scenes/") {
        return parse_id(id.strip_suffix('/').unwrap_or(id));
    }
    let mut path = relative.split('/');
    while let Some(segment) = path.next() {
        if segment == "res" && path.next().is_none() {
            return query_id(media, "scene");
        }
        if segment == "scene" {
            let id = parse_id(path.next()?)?;
            if matches!(
                path.next(),
                Some(
                    "stream"
                        | "stream.mp4"
                        | "stream.webm"
                        | "stream.mkv"
                        | "stream.m3u8"
                        | "stream.mpd"
                )
            ) {
                return Some(id);
            }
        }
    }
    None
}
