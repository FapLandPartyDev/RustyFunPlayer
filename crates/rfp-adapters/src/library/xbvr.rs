use serde::Deserialize;
use tokio_util::sync::CancellationToken;
use url::Url;

use super::{Library, LibraryError, parse_id, query_id};

#[derive(Debug, Deserialize)]
pub struct File {
    pub id: u64,
    pub scene_id: u64,
    pub path: String,
    pub filename: String,
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default, rename = "is_selected_script")]
    pub selected: bool,
}

#[derive(Debug)]
pub struct XbvrScene {
    pub video: File,
    pub scripts: Vec<File>,
}

impl Library {
    pub async fn xbvr_scene(
        &self,
        media: &Url,
        cancel: &CancellationToken,
    ) -> Result<Option<XbvrScene>, LibraryError> {
        #[derive(Deserialize)]
        struct Scene {
            #[serde(rename = "file")]
            files: Option<Vec<File>>,
        }

        let Some((scene_id, file_id)) = ids(media, self.base.path()) else {
            return Ok(None);
        };
        if !self.matches(media, cancel).await {
            return Ok(None);
        }
        let mut video = None;
        let scene_id = match scene_id {
            Some(id) => id,
            None => {
                let file: File = self
                    .get_json(&["api", "files", "file", &file_id.to_string()], cancel)
                    .await?;
                if file.id != file_id || file.kind != "video" {
                    return Ok(None);
                }
                let id = file.scene_id;
                video = Some(file);
                id
            }
        };
        let mut scripts = Vec::new();
        if scene_id != 0 {
            let scene: Scene = self
                .get_json(&["api", "scene", &scene_id.to_string()], cancel)
                .await?;
            for file in scene.files.into_iter().flatten() {
                if file.kind == "script" {
                    scripts.push(file);
                } else if file.id == file_id && file.kind == "video" {
                    video = Some(file);
                }
            }
        }
        Ok(video.map(|video| XbvrScene { video, scripts }))
    }

    pub fn xbvr_script_url(&self, id: u64) -> Url {
        self.route(&["api", "dms", "file", &id.to_string()])
    }
}

pub(super) fn ids(media: &Url, mount: &str) -> Option<(Option<u64>, u64)> {
    let segments: Vec<_> = media
        .path()
        .strip_prefix(mount)?
        .split('/')
        .filter(|part| !part.is_empty())
        .collect();
    if segments.last() == Some(&"res") {
        return Some((query_id(media, "scene"), query_id(media, "file")?));
    }
    let marker = segments
        .windows(3)
        .position(|window| window == ["api", "dms", "file"])?;
    let file_id = parse_id(segments.get(marker + 3)?)?;
    let scene_id = segments
        .get(marker + 4)
        .and_then(|name| name.split_once("%20-%20"))
        .and_then(|(prefix, _)| parse_id(prefix));
    Some((scene_id, file_id))
}
