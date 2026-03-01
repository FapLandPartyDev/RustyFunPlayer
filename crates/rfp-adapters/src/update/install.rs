//! Replaces the running AppImage with a newer release's.
//!
//! A release offers `RustyFunPlayer-<arch>.AppImage`, its zsync control file
//! (`.zsync`) and a minisign signature (`.minisig`) whose trusted comment
//! names the file and version. The new image is assembled in a hidden file
//! beside the old one: blocks the old image already holds are copied from
//! it and only the rest are downloaded. When that fails, or the release has
//! no control file, the whole image is downloaded instead. The new image
//! replaces the old one in a single rename, and only once its signature is
//! valid for this build's key and names exactly the offered file and
//! version, so an older signed image cannot be passed off as newer.

use std::{
    fs::{self, File},
    io::{self, Read},
    net::IpAddr,
    ops::Range,
    path::{Path, PathBuf},
    time::Duration,
};

use http_body_util::{BodyExt, Empty};
use hyper::{
    Request, StatusCode,
    body::{Bytes, Incoming},
    header,
};
use minisign_verify::{PublicKey, Signature};
use sha1::{Digest, Sha1};
use tokio::{io::AsyncWriteExt, sync::watch, time::timeout};
use url::Url;

use super::{Release, zsync};
use crate::http::{HttpClient, HttpError};

/// Waiting for a response head, or for the next part of a body.
const STALL: Duration = Duration::from_secs(30);
const MAX_SIGNATURE: usize = 4 * 1024;
const MAX_CONTROL: usize = 64 * 1024 * 1024;
const MAX_REDIRECTS: usize = 5;
/// The ELF identification an AppImage starts with, and its type 2 magic.
const ELF_MAGIC: &[u8] = b"\x7fELF";
const APPIMAGE_MAGIC: &[u8] = b"AI\x02";

/// The files of one release that update this architecture's AppImage.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AppImagePackage {
    /// The image's file name, such as `RustyFunPlayer-x86_64.AppImage`.
    pub name: String,
    pub version: semver::Version,
    image: Url,
    size: Option<u64>,
    control: Option<Url>,
    signature: Url,
}

impl AppImagePackage {
    /// The AppImage `release` publishes for `architecture`, if it is signed.
    pub fn for_release(release: &Release, architecture: &str) -> Option<Self> {
        let name = format!("RustyFunPlayer-{architecture}.AppImage");
        let asset = |name: &str| release.assets.iter().find(|asset| asset.name == name);
        let url = |name: &str| asset(name).and_then(|asset| Url::parse(&asset.url).ok());
        let image = asset(&name)?;
        Some(Self {
            image: Url::parse(&image.url).ok()?,
            size: image.size,
            control: url(&format!("{name}.zsync")),
            signature: url(&format!("{name}.minisig"))?,
            version: release.version.clone(),
            name,
        })
    }

    /// The trusted comment this image's signature must carry.
    pub fn signed_comment(&self) -> String {
        format!("{} {}", self.name, self.version)
    }
}

/// What the installation is doing.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum InstallProgress {
    #[default]
    Starting,
    /// Copying the blocks the running image already has.
    Reusing {
        done: u64,
        total: u64,
    },
    Downloading {
        done: u64,
        total: u64,
    },
    Verifying,
}

#[derive(Debug, thiserror::Error)]
pub enum InstallError {
    #[error("This build has no valid update signing key")]
    Key,
    #[error("{0} cannot be replaced: {1}")]
    NotWritable(PathBuf, #[source] io::Error),
    #[error("The system certificate store could not be loaded")]
    Certificates(#[source] io::Error),
    #[error("The download did not respond")]
    Transport(#[source] hyper_util::client::legacy::Error),
    #[error("The download timed out")]
    Timeout,
    #[error("The download returned HTTP {0}")]
    Status(StatusCode),
    #[error("The download was cut off or malformed")]
    Body,
    #[error("The download was redirected to {0}, which is not HTTPS")]
    Insecure(String),
    #[error("The update's signature is malformed")]
    Signature,
    #[error("The update's signature names {0:?}, not {1:?}")]
    SignedFor(String, String),
    #[error("The update's signature does not match this build's key")]
    Forged,
    #[error("The downloaded file is not an AppImage")]
    NotAppImage,
    #[error("The update does not match its block list")]
    Checksum,
    #[error(transparent)]
    Control(#[from] zsync::ControlError),
    #[error("Writing the update failed")]
    Io(#[from] io::Error),
}

impl From<HttpError> for InstallError {
    fn from(error: HttpError) -> Self {
        match error {
            HttpError::Transport(error) => Self::Transport(error),
            HttpError::Status(status) => Self::Status(status),
            HttpError::Timeout => Self::Timeout,
            HttpError::Body(_) => Self::Body,
        }
    }
}

/// Reads a minisign public key, either a whole `.pub` file or its key line.
pub fn public_key(text: &str) -> Option<PublicKey> {
    let line = text
        .lines()
        .map(str::trim)
        .rfind(|line| !line.is_empty() && !line.starts_with("untrusted comment:"))?;
    PublicKey::from_base64(line).ok()
}

/// Replaces `target` with the image of `package`, reporting on `progress`.
///
/// `target` stays untouched unless every check passes. Dropping the future
/// stops the installation and removes the partial image.
pub async fn install(
    package: &AppImagePackage,
    target: &Path,
    key: &PublicKey,
    progress: &watch::Sender<InstallProgress>,
) -> Result<(), InstallError> {
    let target = fs::canonicalize(target)
        .map_err(|error| InstallError::NotWritable(target.to_owned(), error))?;
    let mut staged = Staged::beside(&target)?;
    let client = HttpClient::https().map_err(InstallError::Certificates)?;

    let signature = String::from_utf8(fetch(&client, &package.signature, MAX_SIGNATURE).await?)
        .ok()
        .and_then(|text| Signature::decode(&text).ok())
        .ok_or(InstallError::Signature)?;
    let expected = package.signed_comment();
    if signature.trusted_comment() != expected {
        return Err(InstallError::SignedFor(
            signature.trusted_comment().to_owned(),
            expected,
        ));
    }

    let assembled = match &package.control {
        Some(control) => {
            let result = assemble(&client, package, control, &target, &mut staged, progress).await;
            result
                .inspect_err(|error| {
                    log::warn!("Downloading only the changed blocks failed: {error}");
                })
                .is_ok()
        }
        None => false,
    };
    if !assembled {
        download(&client, package, &mut staged, progress).await?;
    }

    progress.send_replace(InstallProgress::Verifying);
    let file = staged.reopen()?;
    let key = key.clone();
    tokio::task::spawn_blocking(move || verify(file, &key, &signature))
        .await
        .map_err(io::Error::other)??;
    staged.replace(&target)
}

/// Builds the image from the running one's blocks and the missing ranges.
async fn assemble(
    client: &HttpClient<Empty<Bytes>>,
    package: &AppImagePackage,
    control: &Url,
    target: &Path,
    staged: &mut Staged,
    progress: &watch::Sender<InstallProgress>,
) -> Result<(), InstallError> {
    let control = zsync::Control::parse(&fetch(client, control, MAX_CONTROL).await?)?;
    if package.size.is_some_and(|size| size != control.length) {
        return Err(InstallError::Checksum);
    }
    let output = staged.reopen()?;
    output.set_len(0)?;
    output.set_len(control.length)?;
    let seed = target.to_owned();
    let reporter = progress.clone();
    let (control, present, output) = tokio::task::spawn_blocking(move || {
        let mut seed = File::open(seed)?;
        let total = seed.metadata()?.len();
        let mut output = output;
        let present = zsync::reuse(&control, &mut seed, &mut output, &mut |done| {
            reporter.send_replace(InstallProgress::Reusing {
                done: done.min(total),
                total,
            });
        })?;
        io::Result::Ok((control, present, output))
    })
    .await
    .map_err(io::Error::other)??;

    let ranges = control.missing_ranges(&present);
    let total = zsync::Control::bytes_in(&ranges);
    log::info!(
        "Reusing {} of {} blocks; downloading {total} bytes",
        present.iter().filter(|present| **present).count(),
        control.block_count()
    );
    let mut output = tokio::fs::File::from_std(output);
    let mut done = 0;
    progress.send_replace(InstallProgress::Downloading { done, total });
    for range in ranges {
        let response = get(client, &package.image, Some(range.clone())).await?;
        let length = range.end - range.start;
        tokio::io::AsyncSeekExt::seek(&mut output, io::SeekFrom::Start(range.start)).await?;
        let written = copy_body(response, &mut output, length, |chunk| {
            done += chunk;
            progress.send_replace(InstallProgress::Downloading { done, total });
        })
        .await?;
        if written != length {
            return Err(InstallError::Body);
        }
    }
    output.flush().await?;
    let file = output.into_std().await;
    let sha1 = tokio::task::spawn_blocking(move || digest(file))
        .await
        .map_err(io::Error::other)??;
    if sha1 != control.sha1 {
        return Err(InstallError::Checksum);
    }
    Ok(())
}

/// Downloads the whole image.
async fn download(
    client: &HttpClient<Empty<Bytes>>,
    package: &AppImagePackage,
    staged: &mut Staged,
    progress: &watch::Sender<InstallProgress>,
) -> Result<(), InstallError> {
    let output = staged.reopen()?;
    output.set_len(0)?;
    let mut output = tokio::fs::File::from_std(output);
    let response = get(client, &package.image, None).await?;
    let total = package
        .size
        .or_else(|| content_length(&response))
        .unwrap_or(0);
    let mut done = 0;
    progress.send_replace(InstallProgress::Downloading { done, total });
    let written = copy_body(response, &mut output, zsync::MAX_LENGTH, |chunk| {
        done += chunk;
        progress.send_replace(InstallProgress::Downloading { done, total });
    })
    .await?;
    if package.size.is_some_and(|size| size != written) {
        return Err(InstallError::Body);
    }
    output.flush().await?;
    Ok(())
}

fn content_length<B>(response: &hyper::Response<B>) -> Option<u64> {
    response
        .headers()
        .get(header::CONTENT_LENGTH)?
        .to_str()
        .ok()?
        .parse()
        .ok()
}

/// Requests `url`, following redirects to HTTPS. A ranged request must be
/// answered with exactly that range.
async fn get(
    client: &HttpClient<Empty<Bytes>>,
    url: &Url,
    range: Option<Range<u64>>,
) -> Result<hyper::Response<Incoming>, InstallError> {
    let mut url = url.clone();
    for _ in 0..=MAX_REDIRECTS {
        if !secure(&url) {
            return Err(InstallError::Insecure(url.to_string()));
        }
        let mut request = Request::get(url.as_str())
            .header(header::ACCEPT, "application/octet-stream")
            .header(
                header::USER_AGENT,
                concat!("RustyFunPlayer/", env!("CARGO_PKG_VERSION")),
            );
        if let Some(range) = &range {
            request = request.header(
                header::RANGE,
                format!("bytes={}-{}", range.start, range.end - 1),
            );
        }
        let request = request
            .body(Empty::new())
            .map_err(|_| InstallError::Insecure(url.to_string()))?;
        let response = client.open(request, STALL).await?;
        let status = response.status();
        if status.is_redirection() {
            let location = response
                .headers()
                .get(header::LOCATION)
                .and_then(|location| location.to_str().ok())
                .and_then(|location| url.join(location).ok())
                .ok_or(InstallError::Status(status))?;
            url = location;
            continue;
        }
        let expected = match &range {
            Some(range) => {
                let prefix = format!("bytes {}-{}/", range.start, range.end - 1);
                let answered = response
                    .headers()
                    .get(header::CONTENT_RANGE)
                    .and_then(|value| value.to_str().ok())
                    .is_some_and(|value| value.starts_with(&prefix));
                status == StatusCode::PARTIAL_CONTENT && answered
            }
            None => status.is_success(),
        };
        if !expected {
            return Err(InstallError::Status(status));
        }
        return Ok(response);
    }
    Err(InstallError::Body)
}

/// HTTPS, or plain HTTP to this machine.
fn secure(url: &Url) -> bool {
    match url.scheme() {
        "https" => true,
        "http" => match url.host() {
            Some(url::Host::Ipv4(address)) => IpAddr::V4(address).is_loopback(),
            Some(url::Host::Ipv6(address)) => IpAddr::V6(address).is_loopback(),
            Some(url::Host::Domain(name)) => name.eq_ignore_ascii_case("localhost"),
            None => false,
        },
        _ => false,
    }
}

async fn fetch(
    client: &HttpClient<Empty<Bytes>>,
    url: &Url,
    limit: usize,
) -> Result<Vec<u8>, InstallError> {
    let response = get(client, url, None).await?;
    let mut body = Vec::new();
    let mut body_stream = response.into_body();
    while let Some(frame) = timeout(STALL, body_stream.frame())
        .await
        .map_err(|_| InstallError::Timeout)?
    {
        if let Ok(data) = frame.map_err(|_| InstallError::Body)?.into_data() {
            if body.len() + data.len() > limit {
                return Err(InstallError::Body);
            }
            body.extend_from_slice(&data);
        }
    }
    Ok(body)
}

/// Writes at most `limit` bytes of the body to `output`.
async fn copy_body(
    response: hyper::Response<Incoming>,
    output: &mut tokio::fs::File,
    limit: u64,
    mut written: impl FnMut(u64),
) -> Result<u64, InstallError> {
    let mut body = response.into_body();
    let mut total = 0u64;
    while let Some(frame) = timeout(STALL, body.frame())
        .await
        .map_err(|_| InstallError::Timeout)?
    {
        if let Ok(data) = frame.map_err(|_| InstallError::Body)?.into_data() {
            total += data.len() as u64;
            if total > limit {
                return Err(InstallError::Body);
            }
            output.write_all(&data).await?;
            written(data.len() as u64);
        }
    }
    Ok(total)
}

fn digest(mut file: File) -> io::Result<[u8; 20]> {
    use std::io::Seek;
    file.rewind()?;
    let mut hasher = Sha1::new();
    let mut buffer = vec![0; 1 << 20];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    let mut sha1 = [0; 20];
    sha1.copy_from_slice(&hasher.finalize());
    Ok(sha1)
}

/// Checks that `file` is an AppImage signed by `key`.
fn verify(mut file: File, key: &PublicKey, signature: &Signature) -> Result<(), InstallError> {
    use std::io::Seek;
    file.rewind()?;
    let mut verifier = key
        .verify_stream(signature)
        .map_err(|_| InstallError::Forged)?;
    let mut buffer = vec![0; 1 << 20];
    let mut head = Vec::new();
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        if head.len() < 16 {
            head.extend_from_slice(&buffer[..read.min(16)]);
        }
        verifier.update(&buffer[..read]);
    }
    verifier.finalize().map_err(|_| InstallError::Forged)?;
    if !head.starts_with(ELF_MAGIC) || head.get(8..11) != Some(APPIMAGE_MAGIC) {
        return Err(InstallError::NotAppImage);
    }
    Ok(())
}

/// The new image, hidden beside the old one until it replaces it.
struct Staged {
    path: PathBuf,
    kept: bool,
}

impl Staged {
    fn beside(target: &Path) -> Result<Self, InstallError> {
        let not_writable = |error| InstallError::NotWritable(target.to_owned(), error);
        let directory = target
            .parent()
            .ok_or_else(|| not_writable(io::ErrorKind::NotFound.into()))?;
        let name = target
            .file_name()
            .ok_or_else(|| not_writable(io::ErrorKind::NotFound.into()))?
            .to_string_lossy();
        let mut suffix = [0; 6];
        getrandom::fill(&mut suffix)
            .map_err(|error| not_writable(io::Error::other(error.to_string())))?;
        let suffix: String = suffix.iter().map(|byte| format!("{byte:02x}")).collect();
        let path = directory.join(format!(".{name}.update-{suffix}"));
        File::options()
            .write(true)
            .create_new(true)
            .open(&path)
            .map_err(not_writable)?;
        Ok(Self { path, kept: false })
    }

    fn reopen(&self) -> io::Result<File> {
        File::options().read(true).write(true).open(&self.path)
    }

    /// Moves the image over `target`, which keeps its permissions.
    fn replace(mut self, target: &Path) -> Result<(), InstallError> {
        let file = self.reopen()?;
        let mut permissions = fs::metadata(target)?.permissions();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            permissions.set_mode(permissions.mode() | 0o111);
        }
        file.set_permissions(permissions)?;
        file.sync_all()?;
        fs::rename(&self.path, target)?;
        self.kept = true;
        #[cfg(unix)]
        if let Some(directory) = target.parent() {
            File::open(directory)?.sync_all()?;
        }
        Ok(())
    }
}

impl Drop for Staged {
    fn drop(&mut self) {
        if !self.kept {
            let _ = fs::remove_file(&self.path);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use tokio::{
        io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
        net::TcpListener,
    };

    use super::*;
    use crate::update::{ReleaseAsset, zsync::tests::control_for, zsync::tests::noise};

    type TestResult<T = ()> = Result<T, Box<dyn std::error::Error + Send + Sync>>;

    const NAME: &str = "RustyFunPlayer-x86_64.AppImage";

    /// An AppImage-like file: ELF and type 2 magic, then `body`.
    fn image(body: &[u8]) -> Vec<u8> {
        let mut image = b"\x7fELF\x02\x01\x01\0AI\x02\0\0\0\0\0".to_vec();
        image.extend_from_slice(body);
        image
    }

    struct Keys {
        public: PublicKey,
        pair: minisign::KeyPair,
    }

    impl Keys {
        fn new() -> TestResult<Self> {
            let pair = minisign::KeyPair::generate_unencrypted_keypair()?;
            let public = public_key(&pair.pk.to_base64()).ok_or("public key does not parse")?;
            Ok(Self { public, pair })
        }

        fn sign(&self, data: &[u8], comment: &str) -> TestResult<Vec<u8>> {
            let signature = minisign::sign(
                Some(&self.pair.pk),
                &self.pair.sk,
                data,
                Some(comment),
                None,
            )?;
            Ok(signature.into_string().into_bytes())
        }
    }

    /// Serves files over HTTP/1.1 with ranges, recording ranged requests.
    struct Server {
        base: Url,
        ranges: Arc<Mutex<Vec<String>>>,
    }

    impl Server {
        async fn start(files: Vec<(&'static str, Vec<u8>)>) -> io::Result<Self> {
            let listener = TcpListener::bind("127.0.0.1:0").await?;
            let base = Url::parse(&format!("http://{}/", listener.local_addr()?))
                .map_err(io::Error::other)?;
            let ranges = Arc::new(Mutex::new(Vec::new()));
            let recorded = ranges.clone();
            let files = Arc::new(files);
            tokio::spawn(async move {
                while let Ok((stream, _)) = listener.accept().await {
                    let files = files.clone();
                    let recorded = recorded.clone();
                    tokio::spawn(async move {
                        let _ = Self::answer(stream, &files, &recorded).await;
                    });
                }
            });
            Ok(Self { base, ranges })
        }

        async fn answer(
            stream: tokio::net::TcpStream,
            files: &[(&str, Vec<u8>)],
            recorded: &Mutex<Vec<String>>,
        ) -> io::Result<()> {
            let mut stream = BufReader::new(stream);
            loop {
                let mut line = String::new();
                if stream.read_line(&mut line).await? == 0 {
                    return Ok(());
                }
                let path = line.split(' ').nth(1).unwrap_or("/").to_owned();
                let mut range = None;
                loop {
                    let mut header = String::new();
                    stream.read_line(&mut header).await?;
                    if header.trim().is_empty() {
                        break;
                    }
                    if let Some(value) = header.to_ascii_lowercase().strip_prefix("range: bytes=") {
                        range = Some(value.trim().to_owned());
                    }
                }
                let writer = stream.get_mut();
                if let Some(target) = path.strip_prefix("/moved/") {
                    let reply = format!(
                        "HTTP/1.1 302 Found\r\nLocation: /{target}\r\nContent-Length: 0\r\n\r\n"
                    );
                    writer.write_all(reply.as_bytes()).await?;
                    continue;
                }
                let Some((_, data)) = files.iter().find(|(name, _)| path == format!("/{name}"))
                else {
                    writer
                        .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n")
                        .await?;
                    continue;
                };
                match range {
                    Some(range) => {
                        recorded
                            .lock()
                            .map_err(|_| io::Error::other("poisoned"))?
                            .push(range.clone());
                        let bound = |bound: Option<&str>| {
                            bound
                                .and_then(|bound| bound.parse::<usize>().ok())
                                .ok_or(io::ErrorKind::InvalidData)
                        };
                        let mut bounds = range.split('-');
                        let (start, end) = (bound(bounds.next())?, bound(bounds.next())?);
                        let head = format!(
                            "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {start}-{end}/{}\r\nContent-Length: {}\r\n\r\n",
                            data.len(),
                            end + 1 - start
                        );
                        writer.write_all(head.as_bytes()).await?;
                        writer.write_all(&data[start..=end]).await?;
                    }
                    None => {
                        let head =
                            format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", data.len());
                        writer.write_all(head.as_bytes()).await?;
                        writer.write_all(data).await?;
                    }
                }
            }
        }

        /// The x86_64 package of a release publishing `assets` at their paths.
        fn package(&self, assets: &[(&str, &str)]) -> TestResult<AppImagePackage> {
            let assets = assets
                .iter()
                .map(|(name, path)| {
                    Ok(ReleaseAsset {
                        name: (*name).to_owned(),
                        url: self.base.join(path)?.to_string(),
                        size: None,
                    })
                })
                .collect::<Result<_, url::ParseError>>()?;
            let release = Release {
                version: semver::Version::new(2, 0, 0),
                tag: "v2.0.0".into(),
                name: None,
                url: self.base.to_string(),
                notes: None,
                prerelease: false,
                published_at: None,
                assets,
            };
            Ok(AppImagePackage::for_release(&release, "x86_64").ok_or("no package")?)
        }
    }

    fn standard_assets() -> Vec<(&'static str, &'static str)> {
        vec![
            (NAME, "moved/image"),
            ("RustyFunPlayer-x86_64.AppImage.zsync", "control"),
            ("RustyFunPlayer-x86_64.AppImage.minisig", "signature"),
        ]
    }

    struct Installed {
        directory: tempfile::TempDir,
        target: PathBuf,
    }

    impl Installed {
        fn with(contents: &[u8]) -> io::Result<Self> {
            let directory = tempfile::tempdir()?;
            let target = directory.path().join(NAME);
            fs::write(&target, contents)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(&target, fs::Permissions::from_mode(0o700))?;
            }
            Ok(Self { directory, target })
        }

        /// Files left beside the image, which must be only the image.
        fn leftovers(&self) -> io::Result<Vec<String>> {
            let mut names: Vec<_> = fs::read_dir(self.directory.path())?
                .map(|entry| entry.map(|entry| entry.file_name().to_string_lossy().into_owned()))
                .collect::<Result<_, _>>()?;
            names.retain(|name| name != NAME);
            Ok(names)
        }
    }

    #[test]
    fn a_release_offers_the_signed_image_of_this_architecture() -> TestResult {
        let release = Release {
            version: semver::Version::new(1, 2, 3),
            tag: "v1.2.3".into(),
            name: None,
            url: String::new(),
            notes: None,
            prerelease: false,
            published_at: None,
            assets: [
                "RustyFunPlayer-aarch64.AppImage",
                NAME,
                "RustyFunPlayer-x86_64.AppImage.minisig",
            ]
            .into_iter()
            .map(|name| ReleaseAsset {
                name: name.into(),
                url: format!("https://example.com/{name}"),
                size: Some(5),
            })
            .collect(),
        };
        let package = AppImagePackage::for_release(&release, "x86_64").ok_or("no package")?;
        assert_eq!(package.name, NAME);
        assert_eq!(package.control, None);
        assert_eq!(package.signed_comment(), format!("{NAME} 1.2.3"));
        // The aarch64 image has no signature, so it is not offered.
        assert_eq!(AppImagePackage::for_release(&release, "aarch64"), None);
        Ok(())
    }

    #[test]
    fn public_keys_parse_from_files_and_lines() -> TestResult {
        let keys = Keys::new()?;
        let line = keys.pair.pk.to_base64();
        let file = format!("untrusted comment: minisign public key\n{line}\n");
        assert!(public_key(&line).is_some());
        assert!(public_key(&file).is_some());
        assert!(public_key("untrusted comment: nothing\n").is_none());
        assert!(public_key("not base64").is_none());
        Ok(())
    }

    #[tokio::test]
    async fn changed_blocks_are_downloaded_and_the_image_replaced() -> TestResult {
        let keys = Keys::new()?;
        let old = image(&noise(1, 1024 * 1024));
        let mut new = old.clone();
        new[150 * 1024..151 * 1024].copy_from_slice(&noise(2, 1024));
        new.extend_from_slice(&noise(3, 5000));
        let server = Server::start(vec![
            ("image", new.clone()),
            ("control", control_for(&new, 2048, [2, 2, 5])),
            ("signature", keys.sign(&new, &format!("{NAME} 2.0.0"))?),
        ])
        .await?;
        let installed = Installed::with(&old)?;
        let package = server.package(&standard_assets())?;
        let (progress, watched) = watch::channel(InstallProgress::default());
        install(&package, &installed.target, &keys.public, &progress).await?;

        assert_eq!(fs::read(&installed.target)?, new);
        assert_eq!(*watched.borrow(), InstallProgress::Verifying);
        assert!(
            installed.leftovers()?.is_empty(),
            "{:?}",
            installed.leftovers()?
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(&installed.target)?.permissions().mode() & 0o777,
                0o711
            );
        }
        // Only the changed block and the appended tail were requested.
        let ranges = server.ranges.lock().map_err(|_| "ranges")?.clone();
        let downloaded: u64 = ranges
            .iter()
            .map(|range| {
                let (start, end) = range.split_once('-').unwrap_or(("0", "0"));
                end.parse::<u64>().unwrap_or(0) + 1 - start.parse::<u64>().unwrap_or(0)
            })
            .sum();
        assert!(downloaded <= 16 * 1024, "{ranges:?}");
        assert!(!ranges.is_empty());
        Ok(())
    }

    #[tokio::test]
    async fn a_release_without_a_block_list_is_downloaded_whole() -> TestResult {
        let keys = Keys::new()?;
        let new = image(&noise(4, 64 * 1024));
        let server = Server::start(vec![
            ("image", new.clone()),
            ("signature", keys.sign(&new, &format!("{NAME} 2.0.0"))?),
        ])
        .await?;
        let installed = Installed::with(&image(b"old"))?;
        let mut assets = standard_assets();
        assets.remove(1);
        let package = server.package(&assets)?;
        let (progress, _) = watch::channel(InstallProgress::default());
        install(&package, &installed.target, &keys.public, &progress).await?;
        assert_eq!(fs::read(&installed.target)?, new);
        assert!(server.ranges.lock().map_err(|_| "ranges")?.is_empty());
        Ok(())
    }

    #[tokio::test]
    async fn a_wrong_block_list_falls_back_to_the_whole_image() -> TestResult {
        let keys = Keys::new()?;
        let old = image(&noise(5, 64 * 1024));
        let mut new = old.clone();
        new.extend_from_slice(b"tail");
        // The block list describes some other file.
        let server = Server::start(vec![
            ("image", new.clone()),
            (
                "control",
                control_for(&image(&noise(6, 9000)), 2048, [2, 2, 5]),
            ),
            ("signature", keys.sign(&new, &format!("{NAME} 2.0.0"))?),
        ])
        .await?;
        let installed = Installed::with(&old)?;
        let package = server.package(&standard_assets())?;
        let (progress, _) = watch::channel(InstallProgress::default());
        install(&package, &installed.target, &keys.public, &progress).await?;
        assert_eq!(fs::read(&installed.target)?, new);
        Ok(())
    }

    #[tokio::test]
    async fn untrusted_images_leave_the_old_one_in_place() -> TestResult {
        let keys = Keys::new()?;
        let other = Keys::new()?;
        let old = image(b"old image");
        let new = image(&noise(7, 10_000));
        let comment = format!("{NAME} 2.0.0");
        let cases: Vec<(&str, Vec<u8>, Vec<u8>)> = vec![
            ("another key", new.clone(), other.sign(&new, &comment)?),
            (
                "an older release's signature",
                new.clone(),
                keys.sign(&new, &format!("{NAME} 1.0.0"))?,
            ),
            (
                "another file's signature",
                new.clone(),
                keys.sign(&new, "RustyFunPlayer-aarch64.AppImage 2.0.0")?,
            ),
            ("changed contents", new.clone(), keys.sign(&old, &comment)?),
            (
                "no AppImage",
                b"plain".to_vec(),
                keys.sign(b"plain", &comment)?,
            ),
            ("a malformed signature", new.clone(), b"garbage".to_vec()),
        ];
        for (case, served, signature) in cases {
            let server = Server::start(vec![("image", served), ("signature", signature)]).await?;
            let installed = Installed::with(&old)?;
            let mut assets = standard_assets();
            assets.remove(1);
            let package = server.package(&assets)?;
            let (progress, _) = watch::channel(InstallProgress::default());
            let result = install(&package, &installed.target, &keys.public, &progress).await;
            assert!(result.is_err(), "{case} was installed");
            assert_eq!(fs::read(&installed.target)?, old, "{case}");
            assert!(installed.leftovers()?.is_empty(), "{case}");
        }
        Ok(())
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_read_only_folder_is_reported_before_downloading() -> TestResult {
        use std::os::unix::fs::PermissionsExt;
        let installed = Installed::with(&image(b"old"))?;
        let package = AppImagePackage {
            name: NAME.into(),
            version: semver::Version::new(2, 0, 0),
            image: Url::parse("http://127.0.0.1:9/image")?,
            size: None,
            control: None,
            signature: Url::parse("http://127.0.0.1:9/signature")?,
        };
        let key = Keys::new()?.public;
        fs::set_permissions(
            installed.directory.path(),
            fs::Permissions::from_mode(0o500),
        )?;
        // Root may write anywhere; the check only matters for users.
        let privileged = File::create(installed.directory.path().join("probe")).is_ok();
        let (progress, _) = watch::channel(InstallProgress::default());
        let result = install(&package, &installed.target, &key, &progress).await;
        fs::set_permissions(
            installed.directory.path(),
            fs::Permissions::from_mode(0o700),
        )?;
        if !privileged {
            assert!(
                matches!(result, Err(InstallError::NotWritable(..))),
                "{result:?}"
            );
        }
        Ok(())
    }

    #[test]
    fn only_https_or_this_machine_is_followed() -> TestResult {
        for (url, allowed) in [
            ("https://github.com/a", true),
            ("http://127.0.0.1:1/a", true),
            ("http://[::1]:1/a", true),
            ("http://localhost/a", true),
            ("http://github.com/a", false),
            ("http://10.0.0.1/a", false),
            ("ftp://github.com/a", false),
        ] {
            assert_eq!(secure(&Url::parse(url)?), allowed, "{url}");
        }
        Ok(())
    }
}
