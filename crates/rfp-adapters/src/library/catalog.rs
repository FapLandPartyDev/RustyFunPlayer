//! Apply the repository's local-first and hosted-script matching policies.

use std::{collections::BTreeMap, io, path::Path, sync::Arc};

use rfp_core::{
    axis::AxisId,
    media::path::PathFlavor,
    script::{self, Origin, Script, matching::NameMatcher},
    text::ClrString,
};
use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;
use url::Url;

use crate::script_directory::{GroupKey, LocalScriptGroup};

use super::{Library, LibraryError, XbvrFile};

pub const DEFAULT_ENDPOINT: &str = "http://127.0.0.1:9999";

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct StashSettings {
    pub enabled: bool,
    pub endpoint: String,
    pub saved_key: bool,
    pub match_local: bool,
    pub match_hosted: bool,
    pub axis: AxisId,
}

impl Default for StashSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            endpoint: DEFAULT_ENDPOINT.into(),
            saved_key: false,
            match_local: true,
            match_hosted: true,
            axis: AxisId::STROKE,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum XbvrMatch {
    Disabled,
    CurrentFile,
    SelectedOnly,
    #[default]
    AllUseFirst,
}

impl XbvrMatch {
    pub const ALL: [Self; 4] = [
        Self::Disabled,
        Self::CurrentFile,
        Self::SelectedOnly,
        Self::AllUseFirst,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Disabled => "None",
            Self::CurrentFile => "Match to current file",
            Self::SelectedOnly => "Match selected only",
            Self::AllUseFirst => "Match all, use first",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct XbvrSettings {
    pub enabled: bool,
    pub endpoint: String,
    pub match_local: bool,
    pub hosted: XbvrMatch,
}

impl Default for XbvrSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            endpoint: DEFAULT_ENDPOINT.into(),
            match_local: true,
            hosted: XbvrMatch::default(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct FapTapSettings {
    pub enabled: bool,
    /// The axis a single-axis FapTap script plays on.
    pub axis: AxisId,
}

impl Default for FapTapSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            axis: AxisId::STROKE,
        }
    }
}

pub type AxisNames = (AxisId, Vec<Option<ClrString>>);

#[derive(Clone, Copy, Debug)]
pub struct MatchContext<'a> {
    pub axes: &'a [AxisId],
    pub aliases: &'a [AxisNames],
    pub extensions: &'a [ClrString],
    pub cancel: &'a CancellationToken,
}

#[derive(Debug, thiserror::Error)]
pub enum SearchError {
    #[error(transparent)]
    Library(#[from] LibraryError),
    #[error("Local script lookup failed")]
    Local(#[from] io::Error),
    #[error("The library returned an invalid funscript")]
    Script(#[from] script::ReadError),
}

fn split_primary(path: &str) -> Option<(String, String)> {
    let (parent, name) = path.rsplit_once(['/', '\\'])?;
    if name.is_empty() {
        return None;
    }
    let directory = if parent.is_empty() { "/" } else { parent };
    Some((directory.to_owned(), name.to_owned()))
}

pub async fn stash<F>(
    settings: StashSettings,
    key: Option<&str>,
    media: &str,
    context: MatchContext<'_>,
    local: impl FnOnce(String, String) -> F + Send,
) -> Result<Vec<LocalScriptGroup>, SearchError>
where
    F: Future<Output = io::Result<Vec<LocalScriptGroup>>> + Send,
{
    let Some(media) = Url::parse(media).ok().filter(|_| settings.enabled) else {
        return Ok(Vec::new());
    };
    let client = Library::new(&settings.endpoint, key)?;
    let Some(scene) = client.stash_scene(&media, context.cancel).await? else {
        return Ok(Vec::new());
    };
    if settings.match_local
        && let Some((directory, name)) = scene.primary_path.as_deref().and_then(split_primary)
    {
        let groups = local(directory, name).await?;
        if !groups.is_empty() {
            return Ok(groups);
        }
    }
    let Some(url) = scene.funscript.filter(|_| settings.match_hosted) else {
        return Ok(Vec::new());
    };
    let name = if scene.title.trim().is_empty() {
        format!("{}.funscript", scene.id)
    } else {
        format!("{} - {}.funscript", scene.id, scene.title)
    };
    let script = read(&client, &url, &settings.endpoint, &name, context).await?;
    let axes = context
        .axes
        .contains(&settings.axis)
        .then_some(settings.axis);
    let identity = stable_url(&url);
    let key = if script.is_multi_axis() {
        GroupKey::MultiAxis(identity)
    } else {
        GroupKey::Hosted(identity)
    };
    Ok(make_group(key, scripts_for(script, axes)))
}

pub async fn xbvr<F>(
    settings: XbvrSettings,
    media: &str,
    context: MatchContext<'_>,
    local: impl FnOnce(String, String) -> F + Send,
) -> Result<Vec<LocalScriptGroup>, SearchError>
where
    F: Future<Output = io::Result<Vec<LocalScriptGroup>>> + Send,
{
    let Some(media) = Url::parse(media).ok().filter(|_| settings.enabled) else {
        return Ok(Vec::new());
    };
    let client = Library::new(&settings.endpoint, None)?;
    let Some(scene) = client.xbvr_scene(&media, context.cancel).await? else {
        return Ok(Vec::new());
    };
    if settings.match_local {
        let groups = local(scene.video.path, scene.video.filename.clone()).await?;
        if !groups.is_empty() {
            return Ok(groups);
        }
    }
    let identity = stable_url(&client.xbvr_script_url(scene.video.id));
    let matches = xbvr_matches(
        settings.hosted,
        &scene.video.filename,
        &scene.scripts,
        context,
    );
    let mut scripts = BTreeMap::new();
    for (index, axes) in matches {
        let candidate = &scene.scripts[index];
        let url = client.xbvr_script_url(candidate.id);
        match read(&client, &url, url.as_str(), &candidate.filename, context).await {
            Ok(script) => scripts.extend(scripts_for(script, axes)),
            Err(SearchError::Script(_)) => continue,
            Err(error) => return Err(error),
        }
    }
    Ok(make_group(GroupKey::Hosted(identity), scripts))
}

/// Matches the script of the FapTap video a Web source plays.
pub async fn faptap(
    settings: FapTapSettings,
    media: &str,
    context: MatchContext<'_>,
) -> Result<Vec<LocalScriptGroup>, SearchError> {
    let Some(media) = Url::parse(media).ok().filter(|_| settings.enabled) else {
        return Ok(Vec::new());
    };
    if super::faptap::video_id(&media).is_none() {
        return Ok(Vec::new());
    }
    let mut client = Library::new(super::faptap::ENDPOINT, None)?;
    let Some(video) = client.faptap_video(&media, context.cancel).await? else {
        return Ok(Vec::new());
    };
    let Some(url) = video.script else {
        return Ok(Vec::new());
    };
    client.faptap_visit(video.id, context.cancel).await?;
    let name = if video.name.trim().is_empty() {
        format!("{}.funscript", video.id)
    } else {
        format!("{} - {}.funscript", video.id, video.name)
    };
    let bytes = client.fetch_script(url.clone(), context.cancel).await?;
    let text = script::decode_text(&bytes);
    let text = text.trim_start_matches('\u{feff}');
    let script = if text.trim_start().starts_with('{') {
        script::read_funscript(text, context.axes)?
    } else {
        script::read_funscript(&super::faptap::csv_funscript(text), context.axes)?
    }
    .with_origin(Origin::new(Some(&name), Some(super::faptap::ENDPOINT)));
    let axes = context
        .axes
        .contains(&settings.axis)
        .then_some(settings.axis);
    let identity = stable_url(&url);
    let key = if script.is_multi_axis() {
        GroupKey::MultiAxis(identity)
    } else {
        GroupKey::Hosted(identity)
    };
    Ok(make_group(key, scripts_for(script, axes)))
}

fn xbvr_matches(
    mode: XbvrMatch,
    video: &str,
    files: &[XbvrFile],
    context: MatchContext<'_>,
) -> BTreeMap<usize, Vec<AxisId>> {
    let matcher = NameMatcher::new(context.extensions, PathFlavor::native());
    let aliases = || {
        context
            .aliases
            .iter()
            .map(|(axis, names)| (*axis, names.as_slice()))
    };
    let mut first_for_axis = BTreeMap::new();
    match mode {
        XbvrMatch::Disabled => {}
        XbvrMatch::CurrentFile => {
            let names: Vec<_> = files
                .iter()
                .map(|file| Some(ClrString::from(file.filename.as_str())))
                .collect();
            let media = ClrString::from(video);
            for (axis, alias) in aliases() {
                if let Ok(indices) = matcher.names_for_axis(alias, &names, Some(&media))
                    && let Some(index) = indices.first()
                {
                    first_for_axis.insert(axis, *index);
                }
            }
        }
        XbvrMatch::SelectedOnly | XbvrMatch::AllUseFirst => {
            for (index, file) in files.iter().enumerate() {
                if mode == XbvrMatch::SelectedOnly && !file.selected {
                    continue;
                }
                let name = ClrString::from(file.filename.as_str());
                for axis in matcher
                    .axes_for_script_name(aliases(), Some(&name))
                    .unwrap_or_default()
                {
                    first_for_axis.entry(axis).or_insert(index);
                }
            }
        }
    }
    let mut files = BTreeMap::<_, Vec<_>>::new();
    for (axis, index) in first_for_axis {
        files.entry(index).or_default().push(axis);
    }
    files
}

async fn read(
    client: &Library,
    url: &Url,
    source: &str,
    name: &str,
    context: MatchContext<'_>,
) -> Result<Script, SearchError> {
    let bytes = client.fetch_script(url.clone(), context.cancel).await?;
    let script = script::read_funscript(&script::decode_text(&bytes), context.axes)?;
    Ok(script.with_origin(Origin::new(Some(name), Some(source))))
}

fn scripts_for(
    script: Script,
    axes: impl IntoIterator<Item = AxisId>,
) -> BTreeMap<AxisId, Arc<script::Resource>> {
    match script {
        Script::Single(resource) => {
            let resource = Arc::new(resource);
            axes.into_iter()
                .map(|axis| (axis, Arc::clone(&resource)))
                .collect()
        }
        Script::Multi { resources, .. } => resources
            .into_iter()
            .map(|(axis, script)| (axis, Arc::new(script)))
            .collect(),
    }
}

fn make_group(
    key: GroupKey,
    scripts: BTreeMap<AxisId, Arc<script::Resource>>,
) -> Vec<LocalScriptGroup> {
    if scripts.is_empty() {
        return Vec::new();
    }
    vec![LocalScriptGroup {
        key,
        scripts: scripts
            .into_iter()
            .map(|(axis, script)| (axis, vec![script]))
            .collect(),
    }]
}

fn stable_url(url: &Url) -> ClrString {
    use url::Position;
    ClrString::from(&url[..Position::AfterPath])
}

pub fn local_directory(directory: &str) -> &str {
    if Path::new(directory).is_absolute() {
        directory
    } else {
        ""
    }
}
