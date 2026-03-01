//! Ordered media notifications and filesystem boundaries shared by sources.

use std::{convert::Infallible, io, path::PathBuf, sync::Arc};

use hyper::http::uri::Authority;
use rfp_core::{
    media::{
        MediaContext, ResourceBuilder, ResourceInfo, modifier::MediaPathModifier, path::PathFlavor,
    },
    text::ClrString,
    time::TimeSpan,
};
use tokio::{
    runtime::Handle,
    sync::{mpsc, oneshot},
};

use crate::playback::{
    MediaUpdate, PlaybackAction, PlaybackClient, PlaybackCompletion, PlaybackError,
};

pub(crate) fn tcp_endpoint(endpoint: &str, default_port: u16) -> Option<String> {
    let endpoint = endpoint.trim();
    let authority: Authority = endpoint.parse().ok()?;
    let host = authority.host();
    if host.is_empty() || endpoint.contains(['/', '?', '#', '@']) {
        return None;
    }
    let port = if endpoint.len() == host.len() {
        default_port
    } else {
        authority.port_u16().filter(|port| *port != 0)?
    };
    Some(format!("{host}:{port}"))
}

/// Decode the portable host and explicit port from an original source setting.
pub fn legacy_tcp_endpoint(value: &str) -> Option<String> {
    let value = value.trim();
    let endpoint = match value.split_once('/') {
        Some(("Unspecified" | "InterNetwork" | "InterNetworkV6", endpoint)) => endpoint,
        Some(_) => return None,
        None => value,
    };
    let (host, port) = endpoint.rsplit_once(':')?;
    if !port.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let port = port.parse::<u16>().ok().filter(|port| *port != 0)?;
    let endpoint = if host.contains(['[', ']', ':']) {
        let address = host
            .strip_prefix('[')
            .and_then(|host| host.strip_suffix(']'))
            .unwrap_or(host)
            .parse::<std::net::Ipv6Addr>()
            .ok()?;
        format!("[{address}]:{port}")
    } else {
        format!("{host}:{port}")
    };
    tcp_endpoint(&endpoint, port)
}

#[cfg(test)]
#[test]
fn original_socket_addresses_keep_host_and_explicit_port() {
    for (source, expected) in [
        ("2001:db8::2:35000", "[2001:db8::2]:35000"),
        ("[::1]:45100", "[::1]:45100"),
        ("InterNetwork/localhost:24000", "localhost:24000"),
        ("Unspecified/127.0.0.1:1234", "127.0.0.1:1234"),
    ] {
        assert_eq!(legacy_tcp_endpoint(source).as_deref(), Some(expected));
    }
    for invalid in [
        "localhost",
        "host:65536",
        "[bad]:9000",
        "host:0",
        "http://host:42",
    ] {
        assert_eq!(legacy_tcp_endpoint(invalid), None);
    }
}

/// Interpret drive letters and UNC paths from a remote Windows player on Unix.
pub fn remote_path_flavor(path: &str) -> PathFlavor {
    let file = path.strip_prefix("file:///").unwrap_or(path);
    if file.starts_with("\\\\")
        || matches!(file.as_bytes(), [drive, b':', b'\\' | b'/', ..] if drive.is_ascii_alphabetic())
    {
        PathFlavor::Windows
    } else {
        PathFlavor::native()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum MediaEvent {
    Path(Arc<str>),
    ItemChanged {
        path: Arc<str>,
        revision: u64,
    },
    InternalItemChanged {
        path: PathBuf,
        revision: u64,
        load_additional_scripts: bool,
    },
    PlaylistEnd {
        revision: u64,
        attempt: u64,
    },
    Reset,
    ControlsChanged,
    Playing(bool),
    Duration(TimeSpan),
    DurationCleared,
    Position {
        time: TimeSpan,
        force_seek: bool,
    },
    Speed(f64),
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlaybackState {
    pub connected: bool,
    pub path: Option<Arc<str>>,
    pub paused: bool,
    pub position: Option<f64>,
    pub duration: Option<f64>,
    pub speed: f64,
    /// Advances on each valid seek-position event, including repeated positions.
    pub seek_sequence: u64,
    /// Advances on every media reset, including repeated empty paths.
    pub reset_sequence: u64,
}

impl Default for PlaybackState {
    fn default() -> Self {
        Self {
            connected: false,
            path: None,
            paused: true,
            position: None,
            duration: None,
            speed: 1.0,
            seek_sequence: 0,
            reset_sequence: 0,
        }
    }
}

impl PlaybackState {
    /// Project one ordered source event into presentation state. Motion owners
    /// must still process each event rather than observe a coalesced snapshot.
    pub fn apply(&mut self, event: MediaEvent) -> bool {
        match event {
            MediaEvent::Path(path) => replace(&mut self.path, Some(path)),
            MediaEvent::Reset => {
                self.reset();
                true
            }
            MediaEvent::Playing(playing) => replace(&mut self.paused, !playing),
            MediaEvent::Position { time, force_seek } => {
                let changed = replace(&mut self.position, Some(time.seconds()));
                if force_seek {
                    self.seek_sequence = self.seek_sequence.wrapping_add(1);
                }
                changed || force_seek
            }
            MediaEvent::Duration(time) => replace(&mut self.duration, Some(time.seconds())),
            MediaEvent::DurationCleared => replace(&mut self.duration, None),
            MediaEvent::ItemChanged { path, .. } => replace(&mut self.path, Some(path)),
            MediaEvent::InternalItemChanged { path, .. } => replace(
                &mut self.path,
                Some(path.to_string_lossy().into_owned().into()),
            ),
            MediaEvent::PlaylistEnd { .. } | MediaEvent::ControlsChanged => false,
            MediaEvent::Speed(speed) => replace(&mut self.speed, speed),
        }
    }

    pub(super) fn reset(&mut self) {
        *self = Self {
            connected: self.connected,
            seek_sequence: self.seek_sequence,
            reset_sequence: self.reset_sequence.wrapping_add(1),
            ..Self::default()
        };
    }
}

fn replace<T: PartialEq>(target: &mut T, value: T) -> bool {
    if *target == value {
        return false;
    }
    *target = value;
    true
}

#[derive(Debug)]
pub struct MediaEvents {
    receiver: mpsc::Receiver<MediaEvent>,
    ended: bool,
}

pub type MediaReceipt<E> = Result<PlaybackCompletion<E>, PlaybackError<E>>;

#[derive(Debug)]
pub enum MediaDelivery<E> {
    Clock(MediaEvent, MediaReceipt<E>),
    Resource(MediaEvent, oneshot::Sender<()>),
}

impl MediaEvents {
    pub(crate) fn new(receiver: mpsc::Receiver<MediaEvent>) -> Self {
        Self {
            receiver,
            ended: false,
        }
    }

    /// Deliver every published event, then one final media reset. Termination
    /// needs no queue slot when a slow consumer has fallen behind.
    pub async fn recv(&mut self) -> Option<MediaEvent> {
        if self.ended {
            return None;
        }
        if let Some(event) = self.receiver.recv().await {
            return Some(event);
        }
        self.ended = true;
        Some(MediaEvent::Reset)
    }

    /// Deliver clock observations to the motion owner without waiting for a
    /// window repaint. Resource changes still wait for the app to resolve
    /// the path and admit the corresponding ordered motion update.
    pub fn relay_motion<E: Send + 'static>(
        mut self,
        runtime: &Handle,
        playback: PlaybackClient<E>,
        generation: u64,
    ) -> mpsc::Receiver<MediaDelivery<E>> {
        let (presentation, receiver) = mpsc::channel(128);
        runtime.spawn(async move {
            loop {
                let event = tokio::select! {
                    _ = presentation.closed() => break,
                    event = self.recv() => {
                        let Some(event) = event else { break };
                        event
                    }
                };
                if let Some(update) = clock_update(&event) {
                    let receipt =
                        playback.queue_for_source(PlaybackAction::Media(update), generation);
                    if presentation
                        .send(MediaDelivery::Clock(event, receipt))
                        .await
                        .is_err()
                    {
                        break;
                    }
                } else {
                    let (resume, ordered) = oneshot::channel();
                    if presentation
                        .send(MediaDelivery::Resource(event, resume))
                        .await
                        .is_err()
                    {
                        break;
                    }
                    let _ = ordered.await;
                }
            }
        });
        receiver
    }
}

fn clock_update(event: &MediaEvent) -> Option<MediaUpdate> {
    Some(match *event {
        MediaEvent::Position { time, force_seek } => MediaUpdate::Position { time, force_seek },
        MediaEvent::Duration(duration) => MediaUpdate::Duration(duration),
        MediaEvent::DurationCleared => MediaUpdate::DurationCleared,
        MediaEvent::Playing(playing) => MediaUpdate::Playing(playing),
        MediaEvent::Speed(speed) => MediaUpdate::Speed(speed),
        MediaEvent::Path(_)
        | MediaEvent::ItemChanged { .. }
        | MediaEvent::InternalItemChanged { .. }
        | MediaEvent::PlaylistEnd { .. }
        | MediaEvent::Reset
        | MediaEvent::ControlsChanged => return None,
    })
}

/// Resolve both the original source identity and the user-modified file or URL.
/// Run on the I/O executor because resolving a native path can read the disk.
pub fn resolve_resource(
    original: ClrString,
    modifiers: &[MediaPathModifier],
    path_flavor: impl FnOnce(&ClrString) -> PathFlavor,
) -> io::Result<Option<Arc<ResourceInfo<MediaContext>>>> {
    let mut builder = ResourceBuilder::new(Some(original));
    builder
        .with_modifiers(modifiers.iter().map(|modifier| {
            move |path: Option<ClrString>| {
                Ok::<_, Infallible>(path.map(|path| modifier.apply(path)))
            }
        }))
        .unwrap_or_else(|never| match never {});
    let flavor = builder.path().map_or_else(PathFlavor::native, path_flavor);
    builder
        .build_with_directory(
            flavor,
            || std::env::current_dir().map(|directory| path_text(&directory)),
            &ClrString::from("-"),
            |path| flavor == PathFlavor::native() && file_exists(path),
        )
        .map(|resource| resource.map(Arc::new))
}

/// FileInfo/DirectoryInfo paths cross native UTF-16 on Windows and the CLR's
/// replacement-decoded UTF-8 boundary on Unix.
pub fn path_text(path: &std::path::Path) -> ClrString {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        ClrString::from_utf16(path.as_os_str().encode_wide().collect::<Vec<_>>())
    }
    #[cfg(not(windows))]
    ClrString::from(path.to_string_lossy().as_ref())
}

/// .NET File.Exists normalizes dot segments before following filesystem links.
/// It distinguishes files from directories. A Unix dangling link still exists;
/// a link resolving to a directory does not count as a file.
/// Invalid paths and inaccessible entries return false. On Unix, .NET's UTF-8
/// marshaler replaces unpaired surrogates; Windows retains native UTF-16 units.
pub fn file_exists(path: &ClrString) -> bool {
    let Some(native) = native_path(path) else {
        return false;
    };
    #[cfg(not(windows))]
    if path.utf16_units().last() == Some(47) {
        return false;
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        if native
            .as_os_str()
            .encode_wide()
            .last()
            .is_some_and(|unit| matches!(unit, 47 | 92))
        {
            return false;
        }
    }
    #[cfg(unix)]
    {
        std::fs::symlink_metadata(&native).is_ok_and(|metadata| {
            if metadata.is_symlink() {
                !std::fs::metadata(&native).is_ok_and(|target| target.is_dir())
            } else {
                !metadata.is_dir()
            }
        })
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // .NET inspects the reparse point's own attributes, not its target.
        std::fs::symlink_metadata(native)
            .is_ok_and(|metadata| metadata.file_attributes() & 0x10 == 0)
    }
    #[cfg(not(any(unix, windows)))]
    std::fs::metadata(native).is_ok_and(|metadata| !metadata.is_dir())
}

/// Directory.Exists shares path normalization with File.Exists, but permits
/// trailing separators and follows directory links on Unix.
pub fn directory_exists(path: &ClrString) -> bool {
    let Some(native) = native_path(path) else {
        return false;
    };
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        std::fs::symlink_metadata(native)
            .is_ok_and(|metadata| metadata.file_attributes() & 0x10 != 0)
    }
    #[cfg(not(windows))]
    std::fs::metadata(native).is_ok_and(|metadata| metadata.is_dir())
}

/// Normalize before following links, retaining the CLR's native text conversion.
pub fn native_path(path: &ClrString) -> Option<std::path::PathBuf> {
    if path.utf16_len() == 0 || path.utf16_units().any(|unit| unit == 0) {
        return None;
    }
    #[cfg(windows)]
    let path = {
        use std::os::windows::ffi::OsStringExt;
        std::path::PathBuf::from(std::ffi::OsString::from_wide(
            &path.utf16_units().collect::<Vec<_>>(),
        ))
    };
    #[cfg(not(windows))]
    let path = {
        let text = path.to_utf8_lossy();
        if text.is_empty() || text.contains('\0') {
            return None;
        }
        let path = std::path::Path::new(text.as_ref());
        let absolute = if path.is_absolute() {
            path.to_path_buf()
        } else {
            let directory = std::env::current_dir().ok()?;
            // Environment.CurrentDirectory is a .NET string. Its UTF-8 decode
            // already replaced invalid native bytes before Path.GetFullPath.
            std::path::Path::new(directory.to_string_lossy().as_ref()).join(path)
        };
        let mut normalized = std::path::PathBuf::from("/");
        for component in absolute.components() {
            match component {
                std::path::Component::ParentDir => {
                    normalized.pop();
                }
                std::path::Component::Normal(part) => normalized.push(part),
                _ => {}
            }
        }
        normalized
    };
    #[cfg(windows)]
    let path = { std::path::absolute(path).ok()? };
    Some(path)
}

#[cfg(test)]
mod delivery_tests {
    use std::{convert::Infallible, time::Duration};

    use rfp_core::{
        axis::AxisId,
        playback::{CadenceEvent, Engine, ScriptChange, providers::ProviderBank},
    };

    use super::*;
    use crate::playback::{
        PlaybackDispatch, PlaybackOwner, PlaybackSnapshot, PlaybackSubscription,
    };

    struct ActiveSource;

    impl PlaybackDispatch for ActiveSource {
        type Error = Infallible;

        fn script_changed(&self, _: &mut Engine, _: ScriptChange) -> Result<(), Self::Error> {
            Ok(())
        }

        fn reload_scripts(&self, _: &mut Engine) -> Result<(), Self::Error> {
            Ok(())
        }

        fn duration_changed(&self, _: &mut Engine) -> Result<(), Self::Error> {
            Ok(())
        }

        fn source_is_current(&self, generation: u64) -> bool {
            generation == 1
        }

        fn play_pause(&self, _: &mut Engine, _: bool, _: Option<u64>) -> Result<(), Self::Error> {
            Ok(())
        }

        fn change_speed(&self, _: &mut Engine, _: f64, _: Option<u64>) -> Result<(), Self::Error> {
            Ok(())
        }

        fn effect(
            &self,
            _: &mut Engine,
            _: CadenceEvent,
            _: Option<u64>,
        ) -> Result<(), Self::Error> {
            Ok(())
        }
    }

    async fn observe_position(
        snapshots: &mut PlaybackSubscription<PlaybackSnapshot>,
        expected: f64,
    ) -> Result<(), Box<dyn std::error::Error>> {
        tokio::time::timeout(Duration::from_secs(3), async {
            loop {
                if snapshots.next().await?.position == expected {
                    return Ok::<_, tokio::sync::watch::error::RecvError>(());
                }
            }
        })
        .await??;
        Ok(())
    }

    #[tokio::test]
    async fn the_motion_clock_can_advance_while_presentation_waits_for_a_resource()
    -> Result<(), Box<dyn std::error::Error>> {
        let axis = AxisId::STROKE;
        let owner = PlaybackOwner::start(
            Engine::new([(axis, 0.5)])?,
            ProviderBank::new([(axis, 42)])?,
            ActiveSource,
        )?;
        let playback = owner.client();
        let mut snapshots = playback.subscribe();
        let (source, raw) = mpsc::channel(8);
        let mut presentation =
            MediaEvents::new(raw).relay_motion(&Handle::current(), playback.clone(), 1);
        source
            .send(MediaEvent::Position {
                time: TimeSpan::from_seconds(2.0)?,
                force_seek: true,
            })
            .await?;
        // Motion applied the first clock observation before the renderer
        // consumed any presentation messages.
        observe_position(&mut snapshots, 2.0).await?;
        source.send(MediaEvent::Path(Arc::from("next.mp4"))).await?;
        source
            .send(MediaEvent::Position {
                time: TimeSpan::from_seconds(5.0)?,
                force_seek: true,
            })
            .await?;

        let Some(MediaDelivery::Clock(MediaEvent::Position { .. }, receipt)) =
            presentation.recv().await
        else {
            return Err("missing presentation clock observation".into());
        };
        receipt?.wait().await?;
        let Some(MediaDelivery::Resource(MediaEvent::Path(_), resume)) = presentation.recv().await
        else {
            return Err("missing resource barrier".into());
        };
        assert_eq!(playback.snapshot().position, 2.0);
        drop(resume);
        observe_position(&mut snapshots, 5.0).await?;

        let stale = PlaybackAction::Media(MediaUpdate::Position {
            time: TimeSpan::from_seconds(9.0)?,
            force_seek: true,
        });
        playback.queue_for_source(stale, 2)?.wait().await?;
        assert_eq!(playback.snapshot().position, 5.0);
        Ok(())
    }
}
