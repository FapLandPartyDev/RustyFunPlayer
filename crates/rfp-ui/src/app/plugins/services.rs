//! Host services that plugins call: media control and axis access.

use std::path::PathBuf;

use rfp_adapters::{
    playback::PlaybackAction,
    plugin_host::{
        AxisRequest, MediaControl, MediaProperty, MediaRequest, PluginAxis, PluginAxisService,
    },
    sources::{
        mpv::MpvClient,
        ofs::{OfsClient, OfsControl},
    },
};
use tokio::{
    runtime::Handle,
    sync::{mpsc, watch},
};

use crate::app::{DesktopPlayback, playback::path_text_or_empty};

#[derive(Debug)]
pub(in crate::app) enum MediaSource {
    Mpv(MpvClient),
    Ofs(OfsClient),
    Vlc(rfp_adapters::sources::vlc::VlcClient),
    Mpc(rfp_adapters::sources::mpc::MpcClient),
    DeoVr(rfp_adapters::sources::deovr::DeoVrClient),
    Internal(rfp_adapters::sources::internal::InternalClient),
    Server(rfp_adapters::sources::media_server::ServerClient),
    #[cfg(unix)]
    Web(rfp_adapters::sources::web::Client),
    ReadOnly,
}

impl MediaSource {
    fn queue(&self, control: MediaControl) {
        match self {
            Self::Mpv(client) => drop(match control {
                MediaControl::Path(path) => client.queue_load_text(path),
                MediaControl::Play(playing) => client.queue_pause(!playing),
                MediaControl::Seek(position) => client.queue_seek_time(position),
                MediaControl::Speed(speed) => client.queue_speed(speed),
            }),
            Self::Ofs(client) => {
                let control = match control {
                    MediaControl::Path(_) => return,
                    MediaControl::Play(playing) => OfsControl::Play(playing),
                    MediaControl::Seek(position) => OfsControl::Seek(position),
                    MediaControl::Speed(speed) => OfsControl::Speed(speed),
                };
                drop(client.queue_media_message(control));
            }
            Self::Vlc(client) => {
                use rfp_adapters::sources::vlc::VlcControl;
                drop(client.queue(match control {
                    MediaControl::Path(path) => VlcControl::Path(path_text_or_empty(path)),
                    MediaControl::Play(playing) => VlcControl::Play(playing),
                    MediaControl::Seek(position) => VlcControl::Seek(position),
                    MediaControl::Speed(speed) => VlcControl::Speed(speed),
                }));
            }
            Self::Mpc(client) => {
                use rfp_adapters::sources::mpc::MpcControl;
                drop(client.queue(match control {
                    MediaControl::Path(path) => MpcControl::Path(path_text_or_empty(path)),
                    MediaControl::Play(playing) => MpcControl::Play(playing),
                    MediaControl::Seek(position) => MpcControl::Seek(position),
                    MediaControl::Speed(_) => return,
                }));
            }
            Self::DeoVr(client) => {
                use rfp_adapters::sources::deovr::DeoVrControl;
                drop(client.queue(match control {
                    MediaControl::Path(path) => DeoVrControl::Path(path_text_or_empty(path)),
                    MediaControl::Play(playing) => DeoVrControl::Play(playing),
                    MediaControl::Seek(position) => DeoVrControl::Seek(position),
                    MediaControl::Speed(speed) => DeoVrControl::Speed(speed),
                }));
            }
            Self::Internal(client) => {
                use rfp_adapters::sources::internal::InternalControl;
                drop(client.queue(match control {
                    MediaControl::Path(path) => InternalControl::ChangePath(
                        path.map(|value| PathBuf::from(value.to_utf8_lossy().as_ref())),
                    ),
                    MediaControl::Play(playing) => InternalControl::Play(playing),
                    MediaControl::Seek(position) => InternalControl::Seek(position),
                    MediaControl::Speed(speed) => InternalControl::Speed(speed),
                }));
            }
            Self::Server(client) => {
                use rfp_adapters::sources::media_server::ServerControl;
                let control = match control {
                    MediaControl::Play(playing) => ServerControl::Play(playing),
                    MediaControl::Seek(position) => ServerControl::Seek(position),
                    MediaControl::Path(_) | MediaControl::Speed(_) => return,
                };
                drop(client.queue(control));
            }
            #[cfg(unix)]
            Self::Web(client) => {
                use rfp_adapters::sources::web::WebControl;
                let control = match control {
                    MediaControl::Path(path) => WebControl::Navigate(path_text_or_empty(path)),
                    MediaControl::Play(playing) => WebControl::Play(playing),
                    MediaControl::Seek(position) => WebControl::Seek(position),
                    MediaControl::Speed(speed) => WebControl::Speed(speed),
                };
                drop(client.send(control));
            }
            Self::ReadOnly => {}
        }
    }
}

pub(in crate::app) fn media_service(
    runtime: &Handle,
) -> (
    watch::Sender<Option<(u64, MediaSource)>>,
    mpsc::Sender<MediaRequest>,
) {
    let (source, active) = watch::channel(None::<(u64, MediaSource)>);
    let (requests, mut incoming) = mpsc::channel::<MediaRequest>(32);
    runtime.spawn(async move {
        while let Some(request) = incoming.recv().await {
            if request.completion.is_closed() {
                continue;
            }
            // The original message handler acknowledges dispatch to the active
            // source, whose writer owns encoding and I/O errors asynchronously.
            if let Some((generation, client)) = active.borrow().as_ref()
                && request
                    .source_generation
                    .is_none_or(|expected| expected == *generation)
            {
                client.queue(request.control);
            }
            let _ = request.completion.send(Ok(()));
        }
    });
    (source, requests)
}

pub(in crate::app) fn axis_service(
    playback: &DesktopPlayback,
    source: watch::Receiver<Option<(u64, MediaSource)>>,
    runtime: &Handle,
) -> PluginAxisService {
    let catalog = playback
        .axes()
        .iter()
        .map(|(id, definition)| PluginAxis {
            name: *id,
            friendly_name: definition.friendly_name.clone(),
            default_value_bits: definition.default_value.to_bits(),
            funscript_names: definition.funscript_names.clone(),
        })
        .collect();
    let client = playback.client();
    let (requests, mut incoming) = mpsc::channel(32);
    runtime.spawn(async move {
        while let Some(request) = incoming.recv().await {
            let (action, source_generation, completion) = match request {
                AxisRequest::PlaybackProperty {
                    property,
                    completion,
                } => {
                    let clock = client.clock();
                    let value = match property {
                        MediaProperty::Playing => u64::from(clock.playing),
                        MediaProperty::Position => clock.position.to_bits(),
                        MediaProperty::Duration => clock.duration.to_bits(),
                        MediaProperty::Speed => clock.speed.to_bits(),
                        MediaProperty::ScriptOffset => clock.global_offset.to_bits(),
                    };
                    let _ = completion.send(Ok(value));
                    continue;
                }
                AxisRequest::UpdatePlayback {
                    action,
                    source_generation,
                    completion,
                } => (action, source_generation, completion),
                AxisRequest::Value { axis, completion } => {
                    let result = client
                        .axis_value(axis)
                        .map(f64::to_bits)
                        .ok_or_else(|| format!("Unknown application axis {axis}"));
                    let _ = completion.send(result);
                    continue;
                }
                AxisRequest::Transition {
                    axis,
                    target,
                    duration,
                    source_generation,
                    completion,
                } => (
                    PlaybackAction::AxisTransition {
                        axis,
                        target,
                        duration,
                        relative: false,
                    },
                    source_generation,
                    completion,
                ),
                AxisRequest::ScriptParameter {
                    axis,
                    control,
                    source_generation,
                    assignment,
                    completion,
                } => (
                    PlaybackAction::PluginScriptParameter {
                        axis,
                        control,
                        assignment,
                    },
                    if assignment.is_some() {
                        None
                    } else {
                        source_generation
                    },
                    completion,
                ),
                AxisRequest::AssignScripts {
                    scripts,
                    source_generation,
                    completion,
                } => (
                    PlaybackAction::ChangeScripts(scripts),
                    source_generation,
                    completion,
                ),
            };
            if completion.is_closed() {
                continue;
            }
            let queued = {
                let active = source.borrow();
                if let Some(expected) = source_generation
                    && active
                        .as_ref()
                        .is_none_or(|(actual, _)| *actual != expected)
                {
                    let _ = completion.send(Ok(()));
                    continue;
                }
                match source_generation {
                    Some(generation) => client.queue_for_source(action, generation),
                    None => client.queue(action),
                }
            };
            let result = match queued {
                Ok(queued) => queued.wait().await,
                Err(error) => Err(error),
            };
            let _ = completion.send(result.map_err(|error| error.to_string()));
        }
    });
    PluginAxisService { catalog, requests }
}
