use std::{collections::BTreeMap, sync::Arc};

use rfp_core::{
    axis::AxisId,
    keyframes::{Keyframe, Keyframes},
    script::{Bookmark, Bookmarks, Chapter, Chapters, Origin, Resource, Script},
    text::ClrString,
    time::TimeSpan,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::{
    net::TcpStream,
    sync::{mpsc, oneshot, watch},
};

use super::{
    HostError,
    view::ViewBindings,
    wire::{self, Frame},
};
use crate::{
    playback::{MediaUpdate, PlaybackAction},
    script_directory::read_funscript_file,
    sources::media::native_path,
};

#[derive(Debug)]
pub enum MediaControl {
    Path(Option<ClrString>),
    Play(bool),
    Seek(TimeSpan),
    Speed(f64),
}

#[derive(Debug)]
pub struct MediaRequest {
    pub control: MediaControl,
    pub source_generation: Option<u64>,
    pub completion: oneshot::Sender<Result<(), String>>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginAxis {
    pub name: AxisId,
    pub friendly_name: Option<String>,
    pub default_value_bits: u64,
    pub funscript_names: Option<Vec<Option<String>>>,
}

#[derive(Clone, Debug)]
pub struct PluginAxisService {
    pub catalog: Arc<[PluginAxis]>,
    pub requests: mpsc::Sender<AxisRequest>,
}

#[derive(Debug)]
pub enum AxisRequest {
    PlaybackProperty {
        property: MediaProperty,
        completion: oneshot::Sender<Result<u64, String>>,
    },
    UpdatePlayback {
        action: PlaybackAction,
        source_generation: Option<u64>,
        completion: oneshot::Sender<Result<(), String>>,
    },
    Value {
        axis: AxisId,
        completion: oneshot::Sender<Result<u64, String>>,
    },
    Transition {
        axis: AxisId,
        target: f64,
        duration: f64,
        source_generation: Option<u64>,
        completion: oneshot::Sender<Result<(), String>>,
    },
    ScriptParameter {
        axis: AxisId,
        control: rfp_core::playback::AxisControl,
        assignment: Option<crate::playback::ScriptAssignmentToken>,
        source_generation: Option<u64>,
        completion: oneshot::Sender<Result<(), String>>,
    },
    AssignScripts {
        scripts: Vec<(AxisId, Option<Arc<Resource>>)>,
        source_generation: Option<u64>,
        completion: oneshot::Sender<Result<(), String>>,
    },
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub enum MediaProperty {
    #[serde(rename = "Media::PlayPause")]
    Playing,
    #[serde(rename = "Media::Position")]
    Position,
    #[serde(rename = "Media::Duration")]
    Duration,
    #[serde(rename = "Media::Speed")]
    Speed,
    #[serde(rename = "Media::ScriptOffset")]
    ScriptOffset,
}

pub(super) struct Services {
    pub media: mpsc::Sender<MediaRequest>,
    pub axes: Option<PluginAxisService>,
    pub view: Option<watch::Sender<Arc<ViewBindings>>>,
}

impl Services {
    fn axis_service(&self) -> Result<&PluginAxisService, &'static str> {
        self.axes
            .as_ref()
            .ok_or("Application axis service is unavailable")
    }
}

enum Operation {
    Media(MediaControl),
    PlaybackProperty(MediaProperty),
    UpdatePlayback(PlaybackAction),
    AxisCatalog,
    AxisValue(AxisId),
    AxisTransition(AxisTransition),
    ScriptParameter(AxisId, rfp_core::playback::AxisControl),
    ReadScriptFile(ReadScriptFile),
    ScriptData(u64),
    AssignScripts(Vec<ScriptAssignment>),
    ViewValues(ViewBindings),
    ShortcutActionsChanged,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ClockPosition {
    ticks: i64,
    force_seek: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct AxisTransition {
    axis: AxisId,
    target_bits: u64,
    duration_bits: u64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ScriptParameter {
    axis: AxisId,
    value_bits: u64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ReadScriptFile {
    path: Vec<u16>,
    released: Vec<u64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ScriptAssignment {
    axis: AxisId,
    handle: Option<u64>,
    data: Option<ScriptData>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ScriptData {
    name: Option<Vec<u16>>,
    source: Option<Vec<u16>>,
    keyframes: Option<Vec<[u64; 2]>>,
    chapters: Option<Vec<ScriptChapter>>,
    bookmarks: Option<Vec<ScriptBookmark>>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ScriptChapter {
    name: Option<Vec<u16>>,
    start: u64,
    end: u64,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ScriptBookmark {
    name: Option<Vec<u16>>,
    position: u64,
}

impl ScriptData {
    fn from_resource(resource: &Resource) -> Self {
        fn units(name: &Option<ClrString>) -> Option<Vec<u16>> {
            name.as_ref().map(|name| name.utf16_units().collect())
        }
        Self {
            name: units(&resource.origin.name),
            source: units(&resource.origin.source),
            keyframes: resource.keyframes.as_ref().map(|frames| {
                frames
                    .iter()
                    .map(|frame| [frame.position.to_bits(), frame.value.to_bits()])
                    .collect()
            }),
            chapters: resource.chapters.as_ref().map(|chapters| {
                chapters
                    .iter()
                    .map(|chapter| ScriptChapter {
                        name: units(&chapter.name),
                        start: chapter.start.to_bits(),
                        end: chapter.end.to_bits(),
                    })
                    .collect()
            }),
            bookmarks: resource.bookmarks.as_ref().map(|bookmarks| {
                bookmarks
                    .iter()
                    .map(|bookmark| ScriptBookmark {
                        name: units(&bookmark.name),
                        position: bookmark.position.to_bits(),
                    })
                    .collect()
            }),
        }
    }

    fn into_resource(self) -> Resource {
        Resource {
            origin: Origin {
                name: self.name.map(ClrString::from_utf16),
                source: self.source.map(ClrString::from_utf16),
            },
            keyframes: self.keyframes.map(|frames| {
                Arc::new(Keyframes::from_frames(frames.into_iter().map(
                    |[position, value]| {
                        Keyframe::new(f64::from_bits(position), f64::from_bits(value))
                    },
                )))
            }),
            chapters: self.chapters.map(|chapters| {
                Arc::new(Chapters::from_chapters(chapters.into_iter().map(
                    |chapter| Chapter {
                        name: chapter.name.map(ClrString::from_utf16),
                        start: f64::from_bits(chapter.start),
                        end: f64::from_bits(chapter.end),
                    },
                )))
            }),
            bookmarks: self.bookmarks.map(|bookmarks| {
                Arc::new(Bookmarks::from_bookmarks(bookmarks.into_iter().map(
                    |bookmark| Bookmark {
                        name: bookmark.name.map(ClrString::from_utf16),
                        position: f64::from_bits(bookmark.position),
                    },
                )))
            }),
            ..Resource::default()
        }
    }
}

#[derive(Default)]
struct Assets {
    next: u64,
    resources: BTreeMap<u64, Arc<Resource>>,
}

impl Assets {
    fn insert(&mut self, resource: Resource) -> Result<u64, String> {
        self.next = self
            .next
            .checked_add(1)
            .ok_or("Script handle space exhausted")?;
        self.resources.insert(self.next, Arc::new(resource));
        Ok(self.next)
    }

    async fn read(
        &mut self,
        path: ReadScriptFile,
        catalog: &Arc<[PluginAxis]>,
    ) -> Result<Value, String> {
        for id in path.released {
            self.resources.remove(&id);
        }
        let catalog = catalog.clone();
        let parsed = tokio::task::spawn_blocking(move || {
            let path = native_path(&ClrString::from_utf16(path.path))?;
            let axes = catalog.iter().map(|axis| axis.name).collect::<Vec<_>>();
            read_funscript_file(&path, &axes).ok()
        })
        .await
        .map_err(|error| error.to_string())?;
        let Some(script) = parsed else {
            return Ok(Value::Null);
        };
        let origin = script.origin().clone();
        let mut axis_handles = None;
        let handle = match script {
            Script::Single(resource) => Some(self.insert(resource)?),
            Script::Multi { resources, .. } => {
                let handles = resources
                    .into_iter()
                    .map(|(axis, resource)| self.insert(resource).map(|id| (axis, id)))
                    .collect::<Result<BTreeMap<_, _>, _>>()?;
                axis_handles = Some(handles);
                None
            }
        };
        Ok(json!({
            "name": origin.name.as_ref().map(|name| name.utf16_units().collect::<Vec<_>>()),
            "source": origin.source.as_ref().map(|source| source.utf16_units().collect::<Vec<_>>()),
            "handle": handle,
            "axes": axis_handles,
        }))
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ApplicationArguments {
    payload: Value,
    source_generation: Option<u64>,
    script_assignment: Option<crate::playback::ScriptAssignmentToken>,
}

pub(super) async fn serve(
    mut socket: TcpStream,
    services: Services,
    shortcut_changes: watch::Sender<()>,
) {
    if let Err(error) = serve_frames(&mut socket, &services, &shortcut_changes).await {
        eprintln!("Plugin application connection closed: {error}");
    }
}

async fn serve_frames(
    socket: &mut TcpStream,
    services: &Services,
    shortcut_changes: &watch::Sender<()>,
) -> Result<(), HostError> {
    socket.set_nodelay(true)?;
    let mut assets = Assets::default();
    while let Some(frame) = wire::read(socket).await? {
        let Frame::Request { id, method, params } = frame else {
            return Err(HostError::Protocol("expected application request"));
        };
        if id == 0 {
            return Err(HostError::Protocol("empty application request ID"));
        }
        let parameters = serde_json::from_value::<ApplicationArguments>(params)
            .map_err(|_| (-32602, "Invalid application arguments"))
            .and_then(|arguments| {
                decode(&method, arguments.payload).map(|operation| {
                    (
                        operation,
                        arguments.source_generation,
                        arguments.script_assignment,
                    )
                })
            });
        let response = match parameters {
            Ok((operation, source_generation, assignment)) => {
                let mut probe = [0];
                let result = tokio::select! {
                    next = socket.peek(&mut probe) => return if next? == 0 {
                        Ok(())
                    } else {
                        Err(HostError::Protocol("application requests must be sequential"))
                    },
                    result = dispatch(services, operation, source_generation, assignment, shortcut_changes, &mut assets) => result,
                };
                match result {
                    Ok(value) => Frame::Result { id, value },
                    Err(message) => Frame::Error {
                        id,
                        code: -32010,
                        message,
                    },
                }
            }
            Err((code, message)) => Frame::Error {
                id,
                code,
                message: message.into(),
            },
        };
        wire::write(socket, &response).await?;
    }
    Ok(())
}

fn decode(method: &str, params: Value) -> Result<Operation, (i32, &'static str)> {
    match method {
        "axis.catalog" => {
            return params
                .is_null()
                .then_some(Operation::AxisCatalog)
                .ok_or((-32602, "Expected a catalog request without arguments"));
        }
        "axis.value" => {
            return serde_json::from_value(params)
                .map(Operation::AxisValue)
                .map_err(|_| (-32602, "Expected an axis name"));
        }
        "axis.transition" => {
            return serde_json::from_value(params)
                .map(Operation::AxisTransition)
                .map_err(|_| {
                    (
                        -32602,
                        "Expected an axis and numeric motion target and duration",
                    )
                });
        }
        "axis.script-offset" | "axis.script-scale" => {
            use rfp_core::playback::AxisControl;
            let argument: ScriptParameter = serde_json::from_value(params)
                .map_err(|_| (-32602, "Expected an axis and numeric script parameter"))?;
            let value = f64::from_bits(argument.value_bits);
            if !value.is_finite() {
                return Err((-32602, "Expected a finite script parameter"));
            }
            let control = if method == "axis.script-scale" {
                AxisControl::ScaleChanged(value.clamp(0.01, 4.0))
            } else {
                AxisControl::OffsetChanged(value)
            };
            return Ok(Operation::ScriptParameter(argument.axis, control));
        }
        "script.read-funscript" => {
            return serde_json::from_value(params)
                .map(Operation::ReadScriptFile)
                .map_err(|_| {
                    (
                        -32602,
                        "Expected a funscript file path and released handles",
                    )
                });
        }
        "script.data" => {
            return params
                .as_u64()
                .map(Operation::ScriptData)
                .ok_or((-32602, "Expected a script handle"));
        }
        "script.assign" => {
            return serde_json::from_value(params)
                .map(Operation::AssignScripts)
                .map_err(|_| (-32602, "Expected axis names and script handles"));
        }
        "shortcut.actions-changed" => {
            return params
                .is_null()
                .then_some(Operation::ShortcutActionsChanged)
                .ok_or((-32602, "Expected a shortcut update without arguments"));
        }
        "view.values" => {
            return serde_json::from_value(params)
                .map(Operation::ViewValues)
                .map_err(|_| (-32602, "Expected named plugin view values"));
        }
        _ => {}
    }
    let clock = match method {
        "media.property" => {
            return serde_json::from_value(params)
                .map(Operation::PlaybackProperty)
                .map_err(|_| (-32602, "Unknown playback property"));
        }
        "media.observed-playing" => params.as_bool().map(MediaUpdate::Playing),
        "media.observed-duration" => params
            .as_i64()
            .map(|ticks| MediaUpdate::Duration(TimeSpan::from_ticks(ticks))),
        "media.observed-position" => serde_json::from_value::<ClockPosition>(params.clone())
            .ok()
            .map(|position| MediaUpdate::Position {
                time: TimeSpan::from_ticks(position.ticks),
                force_seek: position.force_seek,
            }),
        "media.observed-speed" => finite_number(&params).map(MediaUpdate::Speed),
        "media.set-script-offset" => {
            return finite_number(&params)
                .map(|offset| Operation::UpdatePlayback(PlaybackAction::GlobalOffset(offset)))
                .ok_or((-32602, "Expected a finite script offset"));
        }
        _ => None,
    };
    if let Some(update) = clock {
        return Ok(Operation::UpdatePlayback(PlaybackAction::Media(update)));
    }
    let control = match method {
        "media.change-path" => serde_json::from_value::<Option<Vec<u16>>>(params)
            .ok()
            .map(|path| MediaControl::Path(path.map(ClrString::from_utf16))),
        "media.play" => params.as_bool().map(MediaControl::Play),
        "media.seek" => params
            .as_i64()
            .map(|ticks| MediaControl::Seek(TimeSpan::from_ticks(ticks))),
        "media.speed" => params
            .as_u64()
            .map(|bits| MediaControl::Speed(f64::from_bits(bits))),
        _ => return Err((-32601, "Unknown application method")),
    };
    control
        .map(Operation::Media)
        .ok_or((-32602, "Invalid media control parameters"))
}

fn finite_number(bits: &Value) -> Option<f64> {
    bits.as_u64()
        .map(f64::from_bits)
        .filter(|value| value.is_finite())
}

async fn dispatch(
    services: &Services,
    operation: Operation,
    generation: Option<u64>,
    assignment: Option<crate::playback::ScriptAssignmentToken>,
    shortcut_changes: &watch::Sender<()>,
    assets: &mut Assets,
) -> Result<Value, String> {
    match operation {
        Operation::Media(control) => dispatch_media(&services.media, control, generation)
            .await
            .map(|()| Value::Null),
        Operation::PlaybackProperty(property) => {
            let (completion, response) = oneshot::channel();
            services
                .axis_service()?
                .requests
                .send(AxisRequest::PlaybackProperty {
                    property,
                    completion,
                })
                .await
                .map_err(|_| "Application playback service stopped")?;
            Ok(json!(
                response
                    .await
                    .map_err(|_| "Unable to read playback property")??
            ))
        }
        Operation::UpdatePlayback(action) => {
            let (completion, response) = oneshot::channel();
            services
                .axis_service()?
                .requests
                .send(AxisRequest::UpdatePlayback {
                    action,
                    source_generation: generation,
                    completion,
                })
                .await
                .map_err(|_| "Application playback service stopped")?;
            response
                .await
                .map_err(|_| "Unable to update playback state")??;
            Ok(Value::Null)
        }
        Operation::AxisCatalog => serde_json::to_value(services.axis_service()?.catalog.as_ref())
            .map_err(|error| error.to_string()),
        Operation::AxisValue(axis) => {
            let (completion, response) = oneshot::channel();
            services
                .axis_service()?
                .requests
                .send(AxisRequest::Value { axis, completion })
                .await
                .map_err(|_| "Application axis service stopped")?;
            let bits = response
                .await
                .map_err(|_| "Unable to read application axis")??;
            Ok(json!(bits))
        }
        Operation::AxisTransition(payload) => {
            let (completion, response) = oneshot::channel();
            services
                .axis_service()?
                .requests
                .send(AxisRequest::Transition {
                    axis: payload.axis,
                    target: f64::from_bits(payload.target_bits),
                    duration: f64::from_bits(payload.duration_bits),
                    source_generation: generation,
                    completion,
                })
                .await
                .map_err(|_| "Application axis service stopped")?;
            response
                .await
                .map_err(|_| "Unable to schedule application axis transition")??;
            Ok(Value::Null)
        }
        Operation::ScriptParameter(axis, control) => {
            let (completion, response) = oneshot::channel();
            services
                .axis_service()?
                .requests
                .send(AxisRequest::ScriptParameter {
                    axis,
                    control,
                    assignment,
                    source_generation: generation,
                    completion,
                })
                .await
                .map_err(|_| "Application axis service stopped")?;
            response
                .await
                .map_err(|_| "Unable to apply a script parameter")??;
            Ok(Value::Null)
        }
        Operation::ReadScriptFile(path) => {
            assets.read(path, &services.axis_service()?.catalog).await
        }
        Operation::ScriptData(handle) => {
            let resource = assets
                .resources
                .get(&handle)
                .ok_or("Unknown script handle")?;
            serde_json::to_value(ScriptData::from_resource(resource))
                .map_err(|error| error.to_string())
        }
        Operation::AssignScripts(assignments) => {
            let service = services.axis_service()?;
            let mut scripts = Vec::with_capacity(assignments.len());
            for ScriptAssignment { axis, handle, data } in assignments {
                if !service
                    .catalog
                    .iter()
                    .any(|configured| configured.name == axis)
                {
                    return Err(format!("Unknown application axis {axis}"));
                }
                let resource = match (handle, data) {
                    (Some(handle), None) => Some(
                        assets
                            .resources
                            .get(&handle)
                            .cloned()
                            .ok_or("Unknown script handle")?,
                    ),
                    (None, Some(data)) => Some(Arc::new(data.into_resource())),
                    (None, None) => None,
                    (Some(_), Some(_)) => {
                        return Err(
                            "A script assignment carries either a handle or a resource".into()
                        );
                    }
                };
                scripts.push((axis, resource));
            }
            if !scripts.is_empty() {
                let (completion, response) = oneshot::channel();
                service
                    .requests
                    .send(AxisRequest::AssignScripts {
                        scripts,
                        source_generation: generation,
                        completion,
                    })
                    .await
                    .map_err(|_| "Application axis service stopped")?;
                response.await.map_err(|_| "Unable to assign scripts")??;
            }
            Ok(Value::Null)
        }
        Operation::ShortcutActionsChanged => {
            shortcut_changes.send_replace(());
            Ok(Value::Null)
        }
        Operation::ViewValues(values) => {
            let view = services
                .view
                .as_ref()
                .ok_or("Application view service is unavailable")?;
            view.send_modify(|bindings| Arc::make_mut(bindings).extend(values));
            Ok(Value::Null)
        }
    }
}

async fn dispatch_media(
    media: &mpsc::Sender<MediaRequest>,
    control: MediaControl,
    source_generation: Option<u64>,
) -> Result<(), String> {
    let (completion, response) = oneshot::channel();
    media
        .send(MediaRequest {
            control,
            source_generation,
            completion,
        })
        .await
        .map_err(|_| "Media control has stopped")?;
    response
        .await
        .map_err(|_| "Media control did not complete")?
}
