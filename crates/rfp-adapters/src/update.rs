//! Newer application releases published on a GitHub repository.
//!
//! Only published releases count: drafts are never listed to anonymous
//! clients and tags without a release are ignored. A release's tag names its
//! version, with or without a leading `v`; tags that are not semantic
//! versions are skipped.
//!
//! [`install`] replaces a running AppImage with a newer release's.

use std::{io, time::Duration};

use http_body_util::Empty;
use hyper::{Request, StatusCode, body::Bytes, header};
use serde::{Deserialize, Serialize};
use url::Url;

use crate::http::{HttpClient, HttpError};

mod install;
mod zsync;

pub use install::{AppImagePackage, InstallError, InstallProgress, install, public_key};
pub use zsync::ControlError;

const DEADLINE: Duration = Duration::from_secs(10);
const MAX_RESPONSE: usize = 4 * 1024 * 1024;
/// GitHub lists releases newest first; the newest of either channel is
/// expected well within one page.
const PAGE_SIZE: u8 = 50;

/// Which releases are offered.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum UpdateChannel {
    /// Releases not marked as a pre-release.
    #[default]
    Stable,
    /// Every release, including those marked as a pre-release.
    Prerelease,
}

impl UpdateChannel {
    pub const ALL: [Self; 2] = [Self::Stable, Self::Prerelease];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Stable => "Stable",
            Self::Prerelease => "Pre-release",
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum UpdateError {
    #[error("Enter a GitHub repository as owner/name or its github.com URL")]
    Repository,
    #[error("The system certificate store could not be loaded")]
    Certificates(#[source] io::Error),
    #[error("GitHub did not respond")]
    Transport(#[source] hyper_util::client::legacy::Error),
    #[error("The GitHub request timed out")]
    Timeout,
    #[error("GitHub returned HTTP {0}")]
    Status(StatusCode),
    #[error("The GitHub response was malformed or too large")]
    Response,
}

impl From<HttpError> for UpdateError {
    fn from(error: HttpError) -> Self {
        match error {
            HttpError::Transport(error) => Self::Transport(error),
            HttpError::Status(status) => Self::Status(status),
            HttpError::Timeout => Self::Timeout,
            HttpError::Body(_) => Self::Response,
        }
    }
}

impl From<serde_json::Error> for UpdateError {
    fn from(_: serde_json::Error) -> Self {
        Self::Response
    }
}

/// A published release newer than the running version.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Release {
    pub version: semver::Version,
    pub tag: String,
    pub name: Option<String>,
    /// The release page on GitHub.
    pub url: String,
    pub notes: Option<String>,
    pub prerelease: bool,
    /// When the release was published, if GitHub says so.
    pub published_at: Option<jiff::Timestamp>,
    /// The files published with the release.
    pub assets: Vec<ReleaseAsset>,
}

/// A file published with a release.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReleaseAsset {
    pub name: String,
    /// Where the file downloads from.
    pub url: String,
    pub size: Option<u64>,
}

#[derive(Deserialize)]
struct ListedRelease {
    tag_name: String,
    name: Option<String>,
    html_url: String,
    body: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    /// ISO 8601; absent on drafts.
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    assets: Vec<ListedAsset>,
}

#[derive(Deserialize)]
struct ListedAsset {
    name: String,
    browser_download_url: String,
    size: Option<u64>,
}

/// The GitHub repository releases are published on.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct UpdateSource {
    owner: String,
    name: String,
    api: Url,
}

impl UpdateSource {
    /// Parses `owner/name`, `github.com/owner/name` or a github.com URL,
    /// with or without a trailing `.git` or `/releases`.
    pub fn parse(repository: &str) -> Result<Self, UpdateError> {
        let repository = repository.trim();
        let path = match Url::parse(repository) {
            Ok(url) if matches!(url.scheme(), "http" | "https") => {
                if !url
                    .host_str()
                    .is_some_and(|host| host.eq_ignore_ascii_case("github.com"))
                {
                    return Err(UpdateError::Repository);
                }
                url.path().to_owned()
            }
            _ => repository
                .strip_prefix("github.com/")
                .unwrap_or(repository)
                .to_owned(),
        };
        let mut segments = path.split('/').filter(|segment| !segment.is_empty());
        let (Some(owner), Some(name)) = (segments.next(), segments.next()) else {
            return Err(UpdateError::Repository);
        };
        if !matches!(segments.next(), None | Some("releases")) {
            return Err(UpdateError::Repository);
        }
        let name = name.strip_suffix(".git").unwrap_or(name);
        let valid = |part: &str| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"-_.".contains(&byte))
                && part != "."
                && part != ".."
        };
        if !valid(owner) || !valid(name) {
            return Err(UpdateError::Repository);
        }
        Ok(Self {
            owner: owner.to_owned(),
            name: name.to_owned(),
            api: Url::parse("https://api.github.com/").map_err(|_| UpdateError::Repository)?,
        })
    }

    /// `owner/name`.
    pub fn repository(&self) -> String {
        format!("{}/{}", self.owner, self.name)
    }

    #[cfg(test)]
    fn with_api(mut self, api: Url) -> Self {
        self.api = api;
        self
    }

    fn releases(&self) -> Url {
        let mut url = self.api.clone();
        if let Ok(mut segments) = url.path_segments_mut() {
            segments
                .pop_if_empty()
                .extend(["repos", &self.owner, &self.name, "releases"]);
        }
        url.query_pairs_mut()
            .append_pair("per_page", &PAGE_SIZE.to_string());
        url
    }

    /// The newest release of `channel` above `current`, if any.
    pub async fn newer_release(
        &self,
        current: &semver::Version,
        channel: UpdateChannel,
    ) -> Result<Option<Release>, UpdateError> {
        let client = HttpClient::https().map_err(UpdateError::Certificates)?;
        let request = Request::get(self.releases().as_str())
            .header(header::ACCEPT, "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2022-11-28")
            .header(
                header::USER_AGENT,
                concat!("RustyFunPlayer/", env!("CARGO_PKG_VERSION")),
            )
            .body(Empty::<Bytes>::new())
            .map_err(|_| UpdateError::Repository)?;
        let releases = client
            .send_json::<Vec<ListedRelease>, UpdateError>(request, MAX_RESPONSE, DEADLINE)
            .await?;
        Ok(newest(releases, current, channel))
    }
}

/// Parses a release tag such as `v1.2.3` or `1.2.3-beta.1`.
pub fn tag_version(tag: &str) -> Option<semver::Version> {
    let tag = tag.trim();
    let tag = tag
        .strip_prefix('v')
        .or_else(|| tag.strip_prefix('V'))
        .unwrap_or(tag);
    semver::Version::parse(tag).ok()
}

fn newest(
    releases: Vec<ListedRelease>,
    current: &semver::Version,
    channel: UpdateChannel,
) -> Option<Release> {
    releases
        .into_iter()
        .filter(|release| !release.draft)
        .filter(|release| channel == UpdateChannel::Prerelease || !release.prerelease)
        .filter_map(|release| {
            let version = tag_version(&release.tag_name)?;
            // A stable channel never offers a version with a pre-release
            // suffix, even when the release itself is not marked as one.
            if channel == UpdateChannel::Stable && !version.pre.is_empty() {
                return None;
            }
            (version > *current).then(|| Release {
                version,
                tag: release.tag_name,
                name: release.name.filter(|name| !name.trim().is_empty()),
                url: release.html_url,
                notes: release.body.filter(|body| !body.trim().is_empty()),
                prerelease: release.prerelease,
                published_at: release
                    .published_at
                    .and_then(|published| published.parse().ok()),
                assets: release
                    .assets
                    .into_iter()
                    .map(|asset| ReleaseAsset {
                        name: asset.name,
                        url: asset.browser_download_url,
                        size: asset.size,
                    })
                    .collect(),
            })
        })
        .max_by(|left, right| left.version.cmp(&right.version))
}

#[cfg(test)]
mod tests {
    use tokio::net::TcpListener;

    use super::*;
    use crate::test_support::HttpRequest;

    type TestResult = Result<(), Box<dyn std::error::Error + Send + Sync>>;

    fn version(text: &str) -> Result<semver::Version, semver::Error> {
        semver::Version::parse(text)
    }

    fn listed(tag: &str, prerelease: bool) -> ListedRelease {
        ListedRelease {
            tag_name: tag.into(),
            name: None,
            html_url: format!("https://github.com/owner/name/releases/tag/{tag}"),
            body: None,
            draft: false,
            prerelease,
            published_at: None,
            assets: Vec::new(),
        }
    }

    #[test]
    fn repositories_parse_from_names_and_urls() -> TestResult {
        for input in [
            "owner/name",
            " owner/name ",
            "github.com/owner/name",
            "https://github.com/owner/name",
            "https://github.com/owner/name.git",
            "https://GitHub.com/owner/name/releases",
            "https://github.com/owner/name/",
        ] {
            assert_eq!(
                UpdateSource::parse(input)?.repository(),
                "owner/name",
                "{input}"
            );
        }
        for input in [
            "",
            "owner",
            "owner/name/tree/main",
            "https://gitlab.com/owner/name",
            "ftp://github.com/owner/name",
            "owner/../name",
            "owner/na me",
        ] {
            assert!(UpdateSource::parse(input).is_err(), "{input}");
        }
        Ok(())
    }

    #[test]
    fn the_releases_url_lists_one_page() -> TestResult {
        assert_eq!(
            UpdateSource::parse("owner/name")?.releases().as_str(),
            "https://api.github.com/repos/owner/name/releases?per_page=50"
        );
        Ok(())
    }

    #[test]
    fn tags_parse_with_or_without_a_prefix() -> TestResult {
        assert_eq!(tag_version("v1.2.3"), Some(version("1.2.3")?));
        assert_eq!(tag_version("1.2.3-beta.1"), Some(version("1.2.3-beta.1")?));
        assert_eq!(tag_version("nightly"), None);
        assert_eq!(tag_version("v1.2"), None);
        Ok(())
    }

    #[test]
    fn the_stable_channel_skips_prereleases() -> TestResult {
        let releases = || {
            vec![
                listed("v0.3.0-rc.1", true),
                listed("v0.2.0", false),
                listed("v0.2.1-beta", false),
                listed("v0.1.0", false),
            ]
        };
        let current = version("0.1.0")?;
        let stable = newest(releases(), &current, UpdateChannel::Stable);
        assert_eq!(
            stable.map(|release| release.version),
            Some(version("0.2.0")?)
        );
        let preview = newest(releases(), &current, UpdateChannel::Prerelease);
        assert_eq!(
            preview.map(|release| (release.version, release.prerelease)),
            Some((version("0.3.0-rc.1")?, true))
        );
        Ok(())
    }

    #[test]
    fn nothing_newer_offers_nothing() -> TestResult {
        let mut draft = listed("v9.0.0", false);
        draft.draft = true;
        let releases = vec![draft, listed("v0.1.0", false), listed("junk", false)];
        assert_eq!(
            newest(releases, &version("0.1.0")?, UpdateChannel::Prerelease),
            None
        );
        Ok(())
    }

    #[test]
    fn a_prerelease_build_is_offered_its_final_release() -> TestResult {
        let releases = vec![listed("v0.2.0", false)];
        let offered = newest(releases, &version("0.2.0-rc.2")?, UpdateChannel::Stable);
        assert_eq!(
            offered.map(|release| release.version),
            Some(version("0.2.0")?)
        );
        Ok(())
    }

    #[tokio::test]
    async fn releases_are_requested_from_the_api() -> TestResult {
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let api = Url::parse(&format!("http://{}/", listener.local_addr()?))?;
        let source = UpdateSource::parse("owner/name")?.with_api(api);
        let server = tokio::spawn(async move {
            let request = HttpRequest::accept(&listener).await?;
            let line = request.line().to_owned();
            let head = request.head.to_ascii_lowercase();
            request
                .reply(
                    "200 OK",
                    r#"[{"tag_name":"v1.0.0","name":"One","html_url":"https://github.com/owner/name/releases/tag/v1.0.0","body":"Notes","draft":false,"prerelease":false,"published_at":"2026-11-20T12:34:56Z","assets":[{"name":"RustyFunPlayer-x86_64.AppImage","browser_download_url":"https://github.com/owner/name/releases/download/v1.0.0/RustyFunPlayer-x86_64.AppImage","size":42}]}]"#,
                )
                .await?;
            io::Result::Ok((line, head))
        });
        let release = source
            .newer_release(&version("0.1.0")?, UpdateChannel::Stable)
            .await?
            .ok_or("no newer release")?;
        let (line, head) = server.await??;
        assert_eq!(line, "GET /repos/owner/name/releases?per_page=50 HTTP/1.1");
        assert!(head.contains("user-agent: rustyfunplayer/"), "{head}");
        assert_eq!(release.version, version("1.0.0")?);
        assert_eq!(release.name.as_deref(), Some("One"));
        assert_eq!(release.notes.as_deref(), Some("Notes"));
        assert_eq!(
            release.published_at,
            Some("2026-11-20T12:34:56Z".parse::<jiff::Timestamp>()?)
        );
        assert_eq!(
            release.assets,
            [ReleaseAsset {
                name: "RustyFunPlayer-x86_64.AppImage".into(),
                url: "https://github.com/owner/name/releases/download/v1.0.0/RustyFunPlayer-x86_64.AppImage".into(),
                size: Some(42),
            }]
        );
        Ok(())
    }
}
