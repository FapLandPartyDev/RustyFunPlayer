use std::path::PathBuf;

use rfp_adapters::sources::{
    deovr,
    internal::{InternalSettings, playlist::PlaylistInput},
    media::legacy_tcp_endpoint,
    mpc, ofs, vlc, whirligig,
};
use serde::Deserialize;

use super::{super::SourceKind, DesktopSettings};

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub(super) struct LegacySources {
    content_visible: Option<bool>,
    scan_delay: Option<u32>,
    scan_interval: Option<u32>,
    items: Option<Vec<String>>,
    active_item: Option<String>,
    internal: Option<LegacyInternal>,
    #[serde(rename = "MPV")]
    mpv: Option<LegacyMpv>,
    #[serde(rename = "OFS")]
    ofs: Option<LegacyOfs>,
    #[serde(rename = "VLC")]
    vlc: Option<LegacyEndpoint>,
    #[serde(rename = "MPC-HC")]
    mpc: Option<LegacyEndpoint>,
    whirligig: Option<LegacyEndpoint>,
    #[serde(rename = "DeoVR")]
    deovr: Option<LegacyEndpoint>,
    #[serde(rename = "HereSphere")]
    heresphere: Option<LegacyEndpoint>,
    emby: Option<LegacyServer>,
    jellyfin: Option<LegacyServer>,
    plex: Option<LegacyServer>,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
struct LegacyServer {
    server_base_uri: Option<String>,
    auto_connect_enabled: Option<bool>,
    selected_device: Option<String>,
    client_identifier: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
struct LegacyOfs {
    uri: Option<String>,
    force_seek: bool,
    auto_connect_enabled: bool,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
struct LegacyEndpoint {
    endpoint: Option<String>,
    auto_connect_enabled: bool,
}

impl LegacyEndpoint {
    fn import<E>(
        self,
        endpoint: &mut String,
        auto_connect: &mut bool,
        normalize: impl FnOnce(&str) -> Result<String, E>,
    ) {
        *auto_connect = self.auto_connect_enabled;
        if let Some(address) = self.endpoint.and_then(|address| {
            let candidate = legacy_tcp_endpoint(&address).unwrap_or(address);
            normalize(&candidate).ok()
        }) {
            *endpoint = address;
        }
    }
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
struct LegacyInternal {
    auto_connect_enabled: bool,
    is_shuffling: bool,
    is_looping: bool,
    script_playlist: Option<PlaylistInput>,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
struct LegacyMpv {
    executable: Option<PathBuf>,
    arguments: Option<String>,
    auto_connect_enabled: Option<bool>,
    auto_start_enabled: Option<bool>,
}

impl LegacySources {
    pub(super) fn apply(self, settings: &mut DesktopSettings) {
        if let Some(expanded) = self.content_visible {
            settings.source_expanded = expanded;
        }
        if let Some(delay_ms) = self.scan_delay {
            settings.source_scan.delay_ms = delay_ms;
        }
        if let Some(interval_ms) = self.scan_interval {
            settings.source_scan.interval_ms = interval_ms;
        }

        let mut sources = [
            (SourceKind::Internal, &mut settings.internal.visible),
            (SourceKind::Mpv, &mut settings.source_visible),
            (SourceKind::Ofs, &mut settings.ofs.visible),
            (SourceKind::Vlc, &mut settings.vlc.visible),
            (SourceKind::Mpc, &mut settings.mpc.visible),
            (SourceKind::Whirligig, &mut settings.whirligig.visible),
            (SourceKind::DeoVr, &mut settings.deovr.visible),
            (SourceKind::HereSphere, &mut settings.heresphere.visible),
            (SourceKind::Emby, &mut settings.emby.visible),
            (SourceKind::Jellyfin, &mut settings.jellyfin.visible),
            (SourceKind::Plex, &mut settings.plex.visible),
        ];
        if let Some(visible) = self.items {
            for (source, shown) in &mut sources {
                **shown = visible
                    .iter()
                    .any(|item| item.eq_ignore_ascii_case(source.label()));
            }
        }
        settings.selected_source = sources
            .iter()
            .find(|(source, shown)| {
                **shown
                    && self
                        .active_item
                        .as_deref()
                        .is_some_and(|active| active.eq_ignore_ascii_case(source.label()))
            })
            .or_else(|| sources.iter().find(|(_, shown)| **shown))
            .map_or(SourceKind::Mpv, |(source, _)| *source);

        for (legacy, server, kind) in [
            (self.emby, &mut settings.emby, SourceKind::Emby),
            (self.jellyfin, &mut settings.jellyfin, SourceKind::Jellyfin),
            (self.plex, &mut settings.plex, SourceKind::Plex),
        ] {
            if let Some(legacy) = legacy {
                // The original Plex selection names a player machine. Native Plex selects an account.
                let (device_id, controller_id) = if kind == SourceKind::Plex {
                    (None, legacy.client_identifier)
                } else {
                    (legacy.selected_device, None)
                };
                server.import_original(
                    legacy.server_base_uri,
                    legacy.auto_connect_enabled,
                    device_id,
                    controller_id,
                );
            }
        }

        if let Some(ofs) = self.ofs {
            if let Some(endpoint) = ofs.uri.and_then(|uri| ofs::normalize_endpoint(&uri).ok()) {
                settings.ofs.endpoint = endpoint;
            }
            settings.ofs.force_seek = ofs.force_seek;
            settings.ofs.auto_connect = ofs.auto_connect_enabled;
        }
        if let Some(vlc) = self.vlc {
            vlc.import(
                &mut settings.vlc.endpoint,
                &mut settings.vlc.auto_connect,
                vlc::normalize_endpoint,
            );
        }
        if let Some(mpc) = self.mpc {
            mpc.import(
                &mut settings.mpc.endpoint,
                &mut settings.mpc.auto_connect,
                mpc::normalize_endpoint,
            );
        }
        if let Some(whirligig) = self.whirligig {
            whirligig.import(
                &mut settings.whirligig.endpoint,
                &mut settings.whirligig.auto_connect,
                whirligig::normalize_endpoint,
            );
        }
        for (legacy, source) in [
            (self.deovr, &mut settings.deovr),
            (self.heresphere, &mut settings.heresphere),
        ] {
            if let Some(legacy) = legacy {
                legacy.import(
                    &mut source.endpoint,
                    &mut source.auto_connect,
                    deovr::normalize_endpoint,
                );
            }
        }
        if let Some(mpv) = self.mpv {
            settings.mpv_executable = mpv.executable.filter(|path| path.is_absolute());
            if let Some(arguments) = mpv.arguments {
                settings.mpv_arguments = arguments;
            }
            if let Some(auto_connect) = mpv.auto_connect_enabled {
                settings.mpv_auto_connect = auto_connect;
            }
            if let Some(auto_start) = mpv.auto_start_enabled {
                settings.mpv_auto_start = auto_start;
            }
        }
        if let Some(internal) = self.internal {
            settings.internal.auto_connect = internal.auto_connect_enabled;
            settings.internal.source = InternalSettings {
                playlist: internal.script_playlist.and_then(native_playlist),
                shuffle: internal.is_shuffling && !internal.is_looping,
                looping: internal.is_looping,
                ..InternalSettings::default()
            };
        }
    }
}

fn native_playlist(input: PlaylistInput) -> Option<PlaylistInput> {
    match input {
        PlaylistInput::File(path)
            if path.is_absolute() && path.extension().is_some_and(|suffix| suffix == "txt") =>
        {
            Some(PlaylistInput::File(path))
        }
        PlaylistInput::Paths(mut paths) => {
            paths.retain(|path| {
                path.is_absolute()
                    && path
                        .extension()
                        .is_some_and(|suffix| suffix.eq_ignore_ascii_case("funscript"))
            });
            (!paths.is_empty()).then_some(PlaylistInput::Paths(paths))
        }
        PlaylistInput::File(_) => None,
    }
}
