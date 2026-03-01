//! Native .NET helper ownership and authenticated startup.
//!
//! Runtime control and application calls use independently authenticated streams.

mod application;
mod view;
mod wire;

use std::{net::Ipv4Addr, path::Path, process::Stdio, sync::Arc, time::Duration};

use rfp_core::{
    axis::AxisId,
    media::{MediaContext, ResourceInfo},
    playback::ScriptChange,
    script::Resource,
    text::ClrString,
    time::TimeSpan,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    process::{Child, ChildStdin, Command},
    sync::{mpsc, watch},
    task::JoinSet,
    time::{Instant, timeout, timeout_at},
};
use tokio_util::task::AbortOnDropHandle;

pub use application::{
    AxisRequest, MediaControl, MediaProperty, MediaRequest, PluginAxis, PluginAxisService,
};
pub use view::{
    PluginViewMarkup, ViewBinding, ViewBindings, ViewElement, ViewKind, ViewRange, ViewValue,
};
use wire::Frame;

#[derive(Clone, Copy, Debug)]
pub enum PlaybackControl {
    Play(bool),
    Seek(TimeSpan),
    Speed(f64),
}

const STARTUP_TIMEOUT: Duration = Duration::from_secs(30);
const EXIT_TIMEOUT: Duration = Duration::from_secs(5);
const INSPECTION_TIMEOUT: Duration = Duration::from_secs(10);
// Cold Roslyn compilation can take more than 90 seconds in software-emulated
// guests. Cancelling the caller still terminates an obsolete helper immediately.
const LOAD_TIMEOUT: Duration = Duration::from_secs(180);
const AUTH_TIMEOUT: Duration = Duration::from_secs(2);
const UPSTREAM: &str = "36c08fbb99ac9398a63ff1cca1bbf68cd2228a94";
const MIN_RUNTIME: &str = "10.0.15";

fn supported_runtime(version: &str) -> bool {
    version
        .strip_prefix("10.0.")
        .and_then(|patch| patch.parse::<u32>().ok())
        .is_some_and(|patch| patch >= 15)
}

#[derive(Debug, thiserror::Error)]
pub enum HostError {
    #[error("native plugin helper I/O failed: {0}")]
    Io(#[from] std::io::Error),
    #[error("native plugin helper sent invalid JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("native plugin helper protocol error: {0}")]
    Protocol(&'static str),
    #[error("native plugin helper timed out during {0}")]
    Timeout(&'static str),
    #[error("native plugin helper exited during startup: {0}")]
    StartupExit(std::process::ExitStatus),
    #[error("native plugin helper rejected the request ({code}): {message}")]
    Rejected { code: i32, message: String },
    #[error("native plugin helper authentication worker failed: {0}")]
    Worker(#[from] tokio::task::JoinError),
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RuntimeInfo {
    pub protocol: u32,
    pub upstream: String,
    pub framework_version: String,
    pub architecture: String,
    pub operating_system: String,
    /// Implemented helper contracts, not inferred plugin compatibility claims.
    pub capabilities: Vec<String>,
}

#[derive(Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PluginManifest {
    pub name: Option<String>,
    pub version: Option<String>,
    pub author: Option<String>,
    pub description: Option<String>,
    pub url: Option<String>,
    pub references: Vec<String>,
    pub view_path: Option<std::path::PathBuf>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum ShortcutGestureKind {
    Any,
    Empty,
    Toggle,
    Axis,
    Unsupported,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum ShortcutGesture {
    #[default]
    Empty,
    Toggle {
        state: bool,
        is_initial_state: bool,
    },
    Axis {
        value_or_delta_bits: u64,
        delta_time_bits: u64,
        is_absolute: bool,
    },
}

impl ShortcutGesture {
    pub fn axis(value_or_delta: f64, delta_time: f64, is_absolute: bool) -> Self {
        Self::Axis {
            value_or_delta_bits: value_or_delta.to_bits(),
            delta_time_bits: delta_time.to_bits(),
            is_absolute,
        }
    }

    pub fn kind(self) -> ShortcutGestureKind {
        match self {
            Self::Empty => ShortcutGestureKind::Empty,
            Self::Toggle { .. } => ShortcutGestureKind::Toggle,
            Self::Axis { .. } => ShortcutGestureKind::Axis,
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ShortcutActionInfo {
    pub name: String,
    pub setting: Option<NumericActionSetting>,
    #[serde(default)]
    pub gesture: Option<ShortcutGestureKind>,
}

impl ShortcutActionInfo {
    pub fn accepts(&self, kind: ShortcutGestureKind) -> bool {
        match self.gesture {
            Some(ShortcutGestureKind::Any) => true,
            Some(gesture) => gesture == kind,
            None => matches!(
                kind,
                ShortcutGestureKind::Empty | ShortcutGestureKind::Toggle
            ),
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NumericActionSetting {
    pub label: Option<String>,
    pub description: Option<String>,
    pub default_value: f64,
    pub minimum: f64,
    pub maximum: f64,
    pub interval: f64,
    pub format: Option<String>,
}

fn shortcut_arguments(name: &str, value: Option<f64>, gesture: ShortcutGesture) -> Value {
    if matches!(gesture, ShortcutGesture::Empty) {
        json!({"name": name, "value": value})
    } else {
        json!({"name": name, "value": value, "gesture": gesture})
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Endpoint {
    port: u16,
    token: String,
}

#[derive(Serialize)]
struct Startup {
    #[serde(flatten)]
    control: Endpoint,
    #[serde(skip_serializing_if = "Option::is_none")]
    application: Option<Endpoint>,
    #[serde(rename = "axisAccess")]
    axis_access: bool,
    #[serde(rename = "viewAccess")]
    view_access: bool,
}

async fn bind_endpoint() -> Result<(TcpListener, [u8; 32], Endpoint), HostError> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
    let mut token = [0; 32];
    getrandom::fill(&mut token).map_err(|error| std::io::Error::other(error.to_string()))?;
    let endpoint = Endpoint {
        port: listener.local_addr()?.port(),
        token: token.iter().map(|byte| format!("{byte:02x}")).collect(),
    };
    Ok((listener, token, endpoint))
}

#[derive(Debug)]
pub struct PluginHost {
    child: Child,
    control: RuntimeControl,
    runtime: RuntimeInfo,
    _application: Option<AbortOnDropHandle<()>>,
    notification_lifetime: Option<ChildStdin>,
    shortcut_changes: Option<watch::Receiver<()>>,
}

#[derive(Debug)]
struct RuntimeControl {
    stream: Option<TcpStream>,
    next_request: u64,
}

struct RequestAbort<'a> {
    child: &'a mut Child,
    armed: bool,
}

impl Drop for RequestAbort<'_> {
    fn drop(&mut self) {
        if self.armed {
            let _ = self.child.start_kill();
        }
    }
}

impl PluginHost {
    pub async fn start(dotnet: &Path, assembly: &Path) -> Result<Self, HostError> {
        Self::launch(dotnet, assembly, None, None).await
    }

    /// Start the helper with the application's media control service.
    pub async fn start_with_media(
        dotnet: &Path,
        assembly: &Path,
        media: mpsc::Sender<MediaRequest>,
    ) -> Result<Self, HostError> {
        Self::launch(
            dotnet,
            assembly,
            Some(application::Services {
                media,
                axes: None,
                view: None,
            }),
            None,
        )
        .await
    }

    pub async fn start_with_axes(
        dotnet: &Path,
        assembly: &Path,
        media: mpsc::Sender<MediaRequest>,
        axes: PluginAxisService,
    ) -> Result<Self, HostError> {
        Self::launch(
            dotnet,
            assembly,
            Some(application::Services {
                media,
                axes: Some(axes),
                view: None,
            }),
            None,
        )
        .await
    }

    pub async fn start_with_view(
        dotnet: &Path,
        assembly: &Path,
        media: mpsc::Sender<MediaRequest>,
        axes: PluginAxisService,
        view: watch::Sender<Arc<ViewBindings>>,
    ) -> Result<Self, HostError> {
        Self::start_with_view_in(dotnet, assembly, media, axes, view, None).await
    }

    /// Run desktop plugin code from its profile so legacy relative lookups can find Plugins.
    pub async fn start_with_view_in(
        dotnet: &Path,
        assembly: &Path,
        media: mpsc::Sender<MediaRequest>,
        axes: PluginAxisService,
        view: watch::Sender<Arc<ViewBindings>>,
        working_directory: Option<&Path>,
    ) -> Result<Self, HostError> {
        Self::launch(
            dotnet,
            assembly,
            Some(application::Services {
                media,
                axes: Some(axes),
                view: Some(view),
            }),
            working_directory,
        )
        .await
    }

    async fn launch(
        dotnet: &Path,
        assembly: &Path,
        services: Option<application::Services>,
        working_directory: Option<&Path>,
    ) -> Result<Self, HostError> {
        let (listener, token, control) = bind_endpoint().await?;
        let axis_access = services
            .as_ref()
            .is_some_and(|services| services.axes.is_some());
        let view_access = services
            .as_ref()
            .is_some_and(|services| services.view.is_some());
        let (application, services) = if let Some(services) = services {
            let (listener, token, endpoint) = bind_endpoint().await?;
            (Some(endpoint), Some((listener, token, services)))
        } else {
            (None, None)
        };
        let startup = Startup {
            control,
            application,
            axis_access,
            view_access,
        };
        let dotnet = if working_directory.is_some()
            && dotnet
                .file_name()
                .is_none_or(|name| name != dotnet.as_os_str())
        {
            std::path::absolute(dotnet)?
        } else {
            dotnet.to_path_buf()
        };
        let mut command = Command::new(dotnet);
        let assembly = if let Some(directory) = working_directory {
            command.current_dir(directory);
            std::path::absolute(assembly)?
        } else {
            assembly.to_path_buf()
        };
        #[cfg(windows)]
        {
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = command
            .args(["--fx-version", MIN_RUNTIME, "--roll-forward", "LatestPatch"])
            .arg(assembly)
            .stdin(Stdio::piped())
            .stdout(Stdio::inherit())
            .stderr(Stdio::inherit())
            .kill_on_drop(true)
            .spawn()?;
        let deadline = Instant::now() + STARTUP_TIMEOUT;
        let mut input = child
            .stdin
            .take()
            .ok_or(HostError::Protocol("missing bootstrap pipe"))?;
        let mut configuration = serde_json::to_vec(&startup)?;
        configuration.push(b'\n');
        timeout_at(deadline, input.write_all(&configuration))
            .await
            .map_err(|_| HostError::Timeout("bootstrap"))??;
        let notification_lifetime = startup.application.is_some().then_some(input);
        let accept = async {
            tokio::select! {
                result = async {
                    let stream = authenticate(&listener, token).await?;
                    let application = match services {
                        Some((listener, token, media)) => {
                            let stream = authenticate(&listener, token).await?;
                            Some((stream, media))
                        }
                        None => None,
                    };
                    Ok((stream, application))
                } => result,
                status = child.wait() => Err(HostError::StartupExit(status?)),
            }
        };
        let (stream, application) = timeout_at(deadline, accept)
            .await
            .map_err(|_| HostError::Timeout("connection"))??;
        stream.set_nodelay(true)?;
        let mut control = RuntimeControl {
            stream: Some(stream),
            next_request: 1,
        };
        let description = timeout_at(deadline, control.request("runtime.describe", Value::Null))
            .await
            .map_err(|_| HostError::Timeout("initialization"))??;
        let runtime: RuntimeInfo = serde_json::from_value(description)?;
        if runtime.protocol != 1
            || runtime.upstream != UPSTREAM
            || !supported_runtime(&runtime.framework_version)
        {
            return Err(HostError::Protocol("incompatible runtime or baseline"));
        }
        if application.is_some()
            && ![
                "plugin-media-control",
                "plugin-position-events",
                "plugin-shortcut-actions",
            ]
            .into_iter()
            .chain(axis_access.then_some("plugin-axis-motion"))
            .chain(view_access.then_some("plugin-xaml-view"))
            .all(|required| {
                runtime
                    .capabilities
                    .iter()
                    .any(|capability| capability == required)
            })
        {
            return Err(HostError::Protocol(
                "helper lacks required application services",
            ));
        }
        let (application, shortcut_changes) = if let Some((stream, services)) = application {
            let (changed, updates) = watch::channel(());
            let worker = tokio::spawn(application::serve(stream, services, changed));
            (Some(AbortOnDropHandle::new(worker)), Some(updates))
        } else {
            (None, None)
        };
        Ok(Self {
            child,
            control,
            runtime,
            _application: application,
            notification_lifetime,
            shortcut_changes,
        })
    }

    pub fn runtime(&self) -> &RuntimeInfo {
        &self.runtime
    }

    pub async fn wait_for_exit(&mut self) -> std::io::Result<std::process::ExitStatus> {
        self.child.wait().await
    }

    /// Inspect current source directives without compiling or loading the file.
    pub async fn inspect(&mut self, path: &Path) -> Result<Option<PluginManifest>, HostError> {
        let params = json!({ "path": serde_json::to_value(path)? });
        let response = self
            .request("plugin.inspect", params, INSPECTION_TIMEOUT)
            .await?;
        Ok(serde_json::from_value(response)?)
    }

    /// Compile and start one explicitly chosen source plugin without a view.
    pub async fn load_headless(&mut self, path: &Path) -> Result<PluginManifest, HostError> {
        let params = json!({ "path": serde_json::to_value(path)? });
        let response = self.request("plugin.load", params, LOAD_TIMEOUT).await?;
        Ok(serde_json::from_value(response)?)
    }

    /// Activate or deactivate the running headless plugin's lifecycle.
    pub async fn set_plugin_active(&mut self, active: bool) -> Result<bool, HostError> {
        let method = if active {
            "plugin.activate"
        } else {
            "plugin.deactivate"
        };
        let response = self.request(method, Value::Null, EXIT_TIMEOUT).await?;
        Ok(serde_json::from_value(response)?)
    }

    pub async fn subscribes_to_position(&mut self) -> Result<bool, HostError> {
        let response = self
            .request("plugin.position-subscribed", Value::Null, EXIT_TIMEOUT)
            .await?;
        Ok(serde_json::from_value(response)?)
    }

    /// Receive invalidations of the active instance's shortcut action list.
    pub async fn watch_shortcut_actions(
        &mut self,
    ) -> Result<Option<watch::Receiver<()>>, HostError> {
        if self.shortcut_changes.is_none()
            || !self
                .runtime
                .capabilities
                .iter()
                .any(|name| name == "plugin-action-updates")
        {
            return Ok(None);
        }
        let response = self
            .request("plugin.watch-actions", Value::Null, EXIT_TIMEOUT)
            .await?;
        if response != Value::Bool(true) {
            return Err(HostError::Protocol(
                "helper could not watch the shortcut actions",
            ));
        }
        Ok(self.shortcut_changes.take())
    }

    pub async fn shortcut_actions(&mut self) -> Result<Vec<ShortcutActionInfo>, HostError> {
        let response = self
            .request("plugin.actions", Value::Null, EXIT_TIMEOUT)
            .await?;
        Ok(serde_json::from_value(response)?)
    }

    pub async fn view(&mut self) -> Result<Option<PluginViewMarkup>, HostError> {
        let response = self
            .request("plugin.view", Value::Null, EXIT_TIMEOUT)
            .await?;
        Ok(serde_json::from_value(response)?)
    }

    pub async fn invoke_view_action(&mut self, action: &str) -> Result<bool, HostError> {
        let response = self.callback("plugin.view-action", json!(action)).await?;
        Ok(serde_json::from_value(response)?)
    }

    pub async fn set_view_value(
        &mut self,
        binding: &str,
        value: ViewValue,
    ) -> Result<bool, HostError> {
        let response = self
            .callback(
                "plugin.view-value",
                json!({ "binding": binding, "value": value }),
            )
            .await?;
        Ok(serde_json::from_value(response)?)
    }

    pub async fn toggle_view_checkbox(
        &mut self,
        binding: &str,
        three_state: bool,
    ) -> Result<bool, HostError> {
        let method = if three_state {
            "plugin.view-cycle-checkbox"
        } else {
            "plugin.view-toggle-checkbox"
        };
        let response = self.callback(method, json!(binding)).await?;
        Ok(serde_json::from_value(response)?)
    }

    pub async fn invoke_shortcut(
        &mut self,
        name: &str,
        value: Option<f64>,
    ) -> Result<bool, HostError> {
        self.invoke_gesture_shortcut(name, value, ShortcutGesture::Empty)
            .await
    }

    pub async fn invoke_gesture_shortcut(
        &mut self,
        name: &str,
        value: Option<f64>,
        gesture: ShortcutGesture,
    ) -> Result<bool, HostError> {
        if value.is_some_and(|number| !number.is_finite()) {
            return Err(HostError::Protocol("nonfinite shortcut argument"));
        }
        let response = self
            .callback(
                "plugin.action-invoke",
                shortcut_arguments(name, value, gesture),
            )
            .await?;
        Ok(serde_json::from_value(response)?)
    }

    /// Closing this pipe cancels managed position handlers independently of the control reply.
    pub fn take_notification_lifetime(&mut self) -> Option<ChildStdin> {
        self.notification_lifetime.take()
    }

    pub async fn notify_position(
        &mut self,
        generation: u64,
        position: TimeSpan,
        force_seek: bool,
    ) -> Result<(), HostError> {
        let parameters =
            json!({"generation": generation, "ticks": position.ticks(), "forceSeek": force_seek});
        let response = self.callback("plugin.position", parameters).await?;
        if response != Value::Bool(true) {
            return Err(HostError::Protocol("invalid position acknowledgement"));
        }
        Ok(())
    }

    pub async fn subscribes_to_media_controls(&mut self) -> Result<bool, HostError> {
        if !self
            .runtime()
            .capabilities
            .iter()
            .any(|name| name == "plugin-media-control-events")
        {
            return Ok(false);
        }
        let response = self
            .request("plugin.control-subscribed", Value::Null, EXIT_TIMEOUT)
            .await?;
        Ok(serde_json::from_value(response)?)
    }

    pub async fn notify_media_control(
        &mut self,
        generation: Option<u64>,
        control: PlaybackControl,
    ) -> Result<(), HostError> {
        let mut parameters = match control {
            PlaybackControl::Play(playing) => json!({ "playing": playing }),
            PlaybackControl::Seek(position) => json!({ "seekTicks": position.ticks() }),
            PlaybackControl::Speed(speed) => json!({ "speedBits": speed.to_bits() }),
        };
        parameters["generation"] = json!(generation);
        let response = self.callback("plugin.control", parameters).await?;
        if response != Value::Bool(true) {
            return Err(HostError::Protocol(
                "invalid playback control acknowledgement",
            ));
        }
        Ok(())
    }

    pub async fn subscribes_to_script_changes(&mut self) -> Result<bool, HostError> {
        if !self
            .runtime()
            .capabilities
            .iter()
            .any(|name| name == "plugin-script-assignments")
        {
            return Ok(false);
        }
        let response = self
            .request("plugin.script-subscribed", Value::Null, EXIT_TIMEOUT)
            .await?;
        Ok(serde_json::from_value(response)?)
    }

    pub async fn notify_script_changed(
        &mut self,
        generation: Option<u64>,
        change: &ScriptChange,
    ) -> Result<(), HostError> {
        let units =
            |text: Option<&ClrString>| text.map(|text| text.utf16_units().collect::<Vec<_>>());
        let script = change.script.as_ref().map(|resource| {
            json!({
                "name": units(resource.origin.name.as_ref()),
                "source": units(resource.origin.source.as_ref()),
                "linked": change.linked,
            })
        });
        let response = self
            .callback(
                "plugin.script-changed",
                json!({
                    "generation": generation,
                    "axis": change.axis,
                    "revision": change.revision,
                    "script": script,
                }),
            )
            .await?;
        if response != Value::Bool(true) {
            return Err(HostError::Protocol(
                "invalid script assignment acknowledgement",
            ));
        }
        Ok(())
    }

    pub async fn subscribes_to_script_search(&mut self) -> Result<bool, HostError> {
        if !self
            .runtime
            .capabilities
            .iter()
            .any(|name| name == "plugin-script-search")
        {
            return Ok(false);
        }
        let response = self
            .request("plugin.search-subscribed", Value::Null, EXIT_TIMEOUT)
            .await?;
        Ok(serde_json::from_value(response)?)
    }

    pub async fn notify_script_search(
        &mut self,
        generation: Option<u64>,
        media: &ResourceInfo<MediaContext>,
        scripts: &[(AxisId, Option<Arc<Resource>>)],
    ) -> Result<(), HostError> {
        let units =
            |text: Option<&ClrString>| text.map(|text| text.utf16_units().collect::<Vec<_>>());
        let scripts: serde_json::Map<String, Value> = scripts
            .iter()
            .filter_map(|(axis, script)| {
                let resource = script.as_ref()?;
                Some((
                    axis.to_string(),
                    json!({
                        "name": units(resource.origin.name.as_ref()),
                        "source": units(resource.origin.source.as_ref()),
                        "linked": resource.is_linked(),
                    }),
                ))
            })
            .collect();
        let response = self
            .callback(
                "plugin.script-search",
                json!({
                    "generation": generation,
                    "pathType": media.path_type.raw(),
                    "modifiedPath": units(media.modified_path.as_ref()),
                    "originalPath": units(media.original_path.as_ref()),
                    "source": units(media.source.as_ref()),
                    "name": units(media.name.as_ref()),
                    "scripts": scripts,
                }),
            )
            .await?;
        if response != Value::Bool(true) {
            return Err(HostError::Protocol("invalid script search acknowledgement"));
        }
        Ok(())
    }

    /// Close the active plugin, save its settings and join its tracked workers.
    pub async fn stop_plugin(&mut self) -> Result<bool, HostError> {
        let response = self
            .request("plugin.stop", Value::Null, EXIT_TIMEOUT)
            .await?;
        Ok(serde_json::from_value(response)?)
    }

    async fn request(
        &mut self,
        method: &'static str,
        params: Value,
        deadline: Duration,
    ) -> Result<Value, HostError> {
        self.exchange(method, params, Some(deadline)).await
    }

    /// Runs plugin code, such as a shortcut action or a playback handler,
    /// without a deadline: like the original, a slow callback is waited for
    /// rather than treated as a hung helper. Dropping the future still stops
    /// the helper, because the sequential connection cannot be reused.
    async fn callback(&mut self, method: &'static str, params: Value) -> Result<Value, HostError> {
        self.exchange(method, params, None).await
    }

    async fn exchange(
        &mut self,
        method: &'static str,
        params: Value,
        deadline: Option<Duration>,
    ) -> Result<Value, HostError> {
        let mut abort = RequestAbort {
            child: &mut self.child,
            armed: true,
        };
        let request = self.control.request(method, params);
        let result = match deadline {
            Some(deadline) => timeout(deadline, request).await,
            None => Ok(request.await),
        };
        if let Ok(result) = result {
            // A normal reply, including a plugin error, leaves a usable stream.
            abort.armed = self.control.stream.is_none();
            return result;
        }
        abort.child.kill().await?;
        abort.armed = false;
        Err(HostError::Timeout(method))
    }

    pub async fn shutdown(mut self) -> Result<(), HostError> {
        self.notification_lifetime.take();
        let stop = async {
            if self.control.request("runtime.shutdown", json!({})).await? != Value::Bool(true) {
                return Err(HostError::Protocol("invalid shutdown acknowledgement"));
            }
            let status = self.child.wait().await?;
            if !status.success() {
                return Err(HostError::Protocol("helper exited unsuccessfully"));
            }
            Ok(())
        };
        match timeout(EXIT_TIMEOUT, stop).await {
            Ok(result) => {
                if result.is_err() {
                    self.child.kill().await?;
                }
                result
            }
            Err(_) => {
                self.child.kill().await?;
                Err(HostError::Timeout("shutdown"))
            }
        }
    }
}

async fn authenticate(listener: &TcpListener, token: [u8; 32]) -> Result<TcpStream, HostError> {
    // An unrelated local peer must not consume the helper's startup attempt.
    // Bound concurrent candidates while allowing a real peer past partial ones.
    let mut candidates = JoinSet::new();
    loop {
        tokio::select! {
            connection = listener.accept(), if candidates.len() < 16 => {
                let (mut stream, _) = connection?;
                candidates.spawn(async move {
                    let mut authentication = [0; 32];
                    timeout(AUTH_TIMEOUT, stream.read_exact(&mut authentication))
                        .await
                        .map_err(|_| std::io::Error::new(std::io::ErrorKind::TimedOut, "incomplete authentication"))??;
                    Ok::<_, std::io::Error>((authentication == token).then_some(stream))
                });
            }
            completed = candidates.join_next(), if !candidates.is_empty() => {
                if let Some(result) = completed
                    && let Ok(Some(stream)) = result?
                {
                    return Ok(stream);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;

impl RuntimeControl {
    // Runtime control and headless lifecycle requests are sequential. This
    // stream never dispatches callbacks into the application.
    async fn request(&mut self, method: &str, params: Value) -> Result<Value, HostError> {
        let id = self.next_request;
        self.next_request = id
            .checked_add(1)
            .ok_or(HostError::Protocol("request ID exhausted"))?;
        // Until a matching reply is received the request owns the socket.
        // Cancellation or a truncated frame closes it instead of leaving
        // the next request to consume a stale response.
        let mut stream = self
            .stream
            .take()
            .ok_or(HostError::Protocol("runtime control connection is closed"))?;
        wire::write(
            &mut stream,
            &Frame::Request {
                id,
                method: method.into(),
                params,
            },
        )
        .await?;
        let result = match wire::read(&mut stream).await? {
            Some(Frame::Result {
                id: response,
                value,
            }) if response == id => Ok(value),
            Some(Frame::Error {
                id: response,
                code,
                message,
            }) if response == id => Err(HostError::Rejected { code, message }),
            _ => return Err(HostError::Protocol("unexpected runtime control response")),
        };
        self.stream = Some(stream);
        result
    }
}
