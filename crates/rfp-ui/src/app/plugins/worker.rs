//! The plugin worker: loading a plugin and running its host session.

use std::{
    future::pending,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use rfp_adapters::plugin_host::{HostError, PluginHost, PluginManifest, ViewBindings};
use tokio::{
    sync::{broadcast, mpsc, oneshot, watch},
    task::JoinHandle,
};

use super::{
    BoundView, MediaPosition, PluginCommand, PluginServices, PluginWorker, State,
    services::MediaSource, views,
};
use crate::app::playback::PluginNotification;
use crate::i18n::tr;

/// How long a stop or reload waits for a running plugin callback.
const CALLBACK_GRACE: Duration = Duration::from_secs(5);

struct LoadedPlugin {
    host: PluginHost,
    manifest: PluginManifest,
    view_bindings: watch::Receiver<Arc<ViewBindings>>,
}

/// Where the plugin helper and its .NET runtime ship: beside the program,
/// or in a macOS app bundle's resources, since `Contents/MacOS` may hold
/// only code that macOS signs.
fn helper_directory(executable: &Path) -> PathBuf {
    let beside = executable.parent().unwrap_or(executable).to_owned();
    if cfg!(target_os = "macos")
        && beside.ends_with("Contents/MacOS")
        && let Some(contents) = beside.parent()
    {
        let resources = contents.join("Resources/plugin-host");
        if resources.is_dir() {
            return resources;
        }
    }
    beside
}

async fn load(path: &Path, services: &PluginServices) -> Result<LoadedPlugin, HostError> {
    let _permit = services.compiler.lock().await;
    let helper = helper_directory(&std::env::current_exe()?);
    let dotnet = match std::env::var_os("RFP_DOTNET") {
        Some(path) => PathBuf::from(path),
        None => {
            let program = if cfg!(windows) {
                "dotnet.exe"
            } else {
                "dotnet"
            };
            let bundled = helper.join("dotnet").join(program);
            if bundled.is_file() {
                bundled
            } else {
                PathBuf::from(program)
            }
        }
    };
    let assembly = match std::env::var_os("RFP_PLUGIN_HOST_DLL") {
        Some(path) => PathBuf::from(path),
        None => helper.join("Rfp.PluginHost.dll"),
    };
    let (bindings, view_bindings) = watch::channel(Arc::new(ViewBindings::new()));
    let mut host = PluginHost::start_with_view_in(
        &dotnet,
        &assembly,
        services.media.clone(),
        services.axes.clone(),
        bindings,
        services.working_directory.as_deref(),
    )
    .await?;
    let manifest = host.load_headless(path).await?;
    Ok(LoadedPlugin {
        host,
        manifest,
        view_bindings,
    })
}

async fn next_notification<T: Clone>(
    feed: &mut Option<broadcast::Receiver<T>>,
) -> Result<T, broadcast::error::RecvError> {
    match feed {
        Some(feed) => feed.recv().await,
        None => pending().await,
    }
}

struct RunningEvents<'a> {
    positions: Option<broadcast::Receiver<MediaPosition>>,
    notifications: Option<broadcast::Receiver<PluginNotification>>,
    script_changes: bool,
    media_controls: bool,
    script_searches: bool,
    bindings: Option<watch::Receiver<Arc<ViewBindings>>>,
    shortcut_changes: Option<watch::Receiver<()>>,
    state: &'a watch::Sender<State>,
}

enum RunningEvent {
    Command(PluginCommand),
    Bindings(Arc<ViewBindings>),
    ShortcutActionsChanged(Result<(), watch::error::RecvError>),
    Notice(Result<Notification, broadcast::error::RecvError>),
}

enum Notification {
    Position(MediaPosition),
    Application(PluginNotification),
}

impl Notification {
    fn generation(&self) -> Option<u64> {
        match self {
            Self::Position(position) => Some(position.generation),
            Self::Application(PluginNotification::Change { .. }) => None,
            Self::Application(PluginNotification::Control { generation, .. }) => Some(*generation),
            Self::Application(PluginNotification::Search(search)) => search.generation,
        }
    }

    async fn deliver(self, host: &mut PluginHost) -> Result<(), HostError> {
        match self {
            Self::Position(position) => {
                host.notify_position(position.generation, position.position, position.force_seek)
                    .await
            }
            Self::Application(PluginNotification::Control {
                generation,
                control,
            }) => {
                host.notify_media_control((generation != 0).then_some(generation), control)
                    .await
            }
            Self::Application(PluginNotification::Change { generation, change }) => {
                host.notify_script_changed(generation, &change).await
            }
            Self::Application(PluginNotification::Search(search)) => {
                host.notify_script_search(search.generation, &search.media, &search.scripts)
                    .await
            }
        }
    }
}

impl RunningEvents<'_> {
    async fn next(&mut self, commands: &mut mpsc::Receiver<PluginCommand>) -> RunningEvent {
        loop {
            tokio::select! {
                Some(command) = commands.recv() => return RunningEvent::Command(command),
                change = shortcut_actions_changed(&mut self.shortcut_changes) => return RunningEvent::ShortcutActionsChanged(change),
                Some(bindings) = next_bindings(&mut self.bindings) => return RunningEvent::Bindings(bindings),
                position = next_notification(&mut self.positions) => return RunningEvent::Notice(position.map(Notification::Position)),
                notification = next_notification(&mut self.notifications) => match notification {
                    Ok(PluginNotification::Change { .. }) if !self.script_changes => continue,
                    Ok(PluginNotification::Control { .. }) if !self.media_controls => continue,
                    Ok(PluginNotification::Search(_)) if !self.script_searches => continue,
                    notice => return RunningEvent::Notice(notice.map(Notification::Application)),
                },
            }
        }
    }
}

async fn shortcut_actions_changed(
    changes: &mut Option<watch::Receiver<()>>,
) -> Result<(), watch::error::RecvError> {
    match changes {
        Some(changes) => changes.changed().await,
        None => pending().await,
    }
}

async fn next_bindings(
    bindings: &mut Option<watch::Receiver<Arc<ViewBindings>>>,
) -> Option<Arc<ViewBindings>> {
    let Some(bindings) = bindings else {
        return pending().await;
    };
    bindings.changed().await.ok()?;
    Some(bindings.borrow_and_update().clone())
}

async fn run_command(host: &mut PluginHost, command: PluginCommand) -> Result<(), String> {
    let result = match command {
        PluginCommand::Shortcut(action) => {
            let result = host
                .invoke_gesture_shortcut(&action.name, action.value, action.gesture)
                .await;
            let reply = result.as_ref().map(|_| ()).map_err(ToString::to_string);
            let _ = action.completion.send(reply);
            result
        }
        PluginCommand::Activate(active, completed) => {
            let result = host.set_plugin_active(active).await;
            let _ = completed.send(());
            result
        }
        PluginCommand::ViewClick(action) => host.invoke_view_action(&action).await,
        PluginCommand::SetViewValue(binding, value) => host.set_view_value(&binding, value).await,
        PluginCommand::ToggleViewCheckbox {
            binding,
            three_state,
        } => host.toggle_view_checkbox(&binding, three_state).await,
    };
    match result {
        Ok(_) => Ok(()),
        Err(error @ HostError::Rejected { .. }) => {
            eprintln!("Plugin command failed: {error}");
            Ok(())
        }
        Err(error) => Err(error.to_string()),
    }
}

async fn wait_running(
    host: &mut PluginHost,
    mut events: RunningEvents<'_>,
    mut commands: mpsc::Receiver<PluginCommand>,
    source: &watch::Receiver<Option<(u64, MediaSource)>>,
    reload: &mut mpsc::Receiver<()>,
    stop: &mut oneshot::Receiver<()>,
) -> Result<bool, String> {
    let mut notification_lifetime = host.take_notification_lifetime();
    loop {
        tokio::select! {
            biased;
            _ = &mut *stop => return Ok(false),
            request = reload.recv() => return Ok(request.is_some()),
            exit = host.wait_for_exit() => return Err(match exit {
                Ok(status) => tr().msg_plugin_helper_exited(status.to_string()),
                Err(error) => error.to_string(),
            }),
            event = events.next(&mut commands) => {
                let notice = match event {
                    RunningEvent::Command(command) => {
                        // Plugin actions have no deadline. A stop or reload
                        // gives a running one a grace period, then stops the
                        // helper by dropping the request.
                        let mut running = std::pin::pin!(run_command(host, command));
                        let interruption = tokio::select! {
                            biased;
                            _ = &mut *stop => Some(false),
                            request = reload.recv() => Some(request.is_some()),
                            result = &mut running => { result?; None },
                        };
                        if let Some(recompile) = interruption {
                            notification_lifetime.take();
                            let finished = tokio::time::timeout(CALLBACK_GRACE, running)
                                .await
                                .unwrap_or_else(|_| Err(tr().msg_plugin_action_unfinished()));
                            if let Err(error) = finished {
                                if recompile {
                                    return Err(error);
                                }
                                eprintln!("Cannot finish plugin action: {error}");
                            }
                            return Ok(recompile);
                        }
                        continue;
                    }
                    RunningEvent::Bindings(bindings) => {
                        events.state.send_modify(|state| {
                            if let State::Running { view: Some(view), .. } = state {
                                view.bindings = bindings;
                            }
                        });
                        continue;
                    }
                    RunningEvent::ShortcutActionsChanged(Ok(())) => {
                        let actions = host.shortcut_actions().await.map_err(|error| error.to_string())?;
                        events.state.send_modify(|state| {
                            if let State::Running { actions: registered, .. } = state {
                                *registered = actions.into();
                            }
                        });
                        continue;
                    }
                    RunningEvent::ShortcutActionsChanged(Err(_)) => {
                        events.state.send_modify(|state| {
                            if let State::Running { actions, .. } = state {
                                *actions = Arc::default();
                            }
                        });
                        return Err(tr().msg_plugin_actions_closed());
                    }
                    RunningEvent::Notice(notice) => notice,
                };
                let notice = notice.map_err(|error| tr().msg_plugin_playback_events_failed(error.to_string()))?;
                let current = notice.generation().is_none_or(|expected| {
                    source.borrow().as_ref().map_or(0, |(generation, _)| *generation) == expected
                });
                if current {
                    let mut notification = std::pin::pin!(notice.deliver(host));
                    let interruption = tokio::select! {
                        biased;
                        _ = &mut *stop => Some(false),
                        request = reload.recv() => Some(request.is_some()),
                        result = &mut notification => { result.map_err(|error| error.to_string())?; None },
                    };
                    if let Some(recompile) = interruption {
                        notification_lifetime.take();
                        let finished = tokio::time::timeout(CALLBACK_GRACE, notification)
                            .await
                            .map_err(|_| tr().msg_plugin_playback_handler_unfinished())
                            .and_then(|result| result.map_err(|error| error.to_string()));
                        if let Err(error) = finished {
                            if recompile {
                                return Err(error);
                            }
                            eprintln!("Cannot cancel plugin playback notification: {error}");
                        }
                        return Ok(recompile);
                    }
                }
            }
        }
    }
}

pub(super) async fn run(
    path: PathBuf,
    services: PluginServices,
    mut reload: mpsc::Receiver<()>,
    mut stop: oneshot::Receiver<()>,
    state: watch::Sender<State>,
) {
    loop {
        if !matches!(stop.try_recv(), Err(oneshot::error::TryRecvError::Empty)) {
            return;
        }
        state.send_replace(State::Compiling);
        let result = tokio::select! {
            biased;
            result = load(&path, &services) => result,
            _ = &mut stop => return,
        };
        let error = match result {
            Ok(LoadedPlugin {
                mut host,
                manifest,
                mut view_bindings,
            }) => {
                // Dropping the sender signals that this helper has shut down,
                // even when its command receiver closed earlier for a reload.
                let (_retire, retired) = watch::channel(());
                let ready = async {
                    let subscribed = host.subscribes_to_position().await?;
                    let subscribed_controls = host.subscribes_to_media_controls().await?;
                    let subscribed_scripts = host.subscribes_to_script_changes().await?;
                    let subscribed_search = host.subscribes_to_script_search().await?;
                    let shortcut_changes = host.watch_shortcut_actions().await?;
                    let actions = host.shortcut_actions().await?;
                    let markup = host.view().await?;
                    Ok::<_, HostError>((
                        subscribed,
                        subscribed_controls,
                        subscribed_scripts,
                        subscribed_search,
                        actions,
                        markup,
                        shortcut_changes,
                    ))
                }
                .await;
                let next = match ready {
                    Ok((
                        subscribed,
                        subscribed_controls,
                        subscribed_scripts,
                        subscribed_search,
                        actions,
                        markup,
                        shortcut_changes,
                    )) => {
                        let positions = subscribed.then(|| services.positions.subscribe());
                        let notifications =
                            (subscribed_controls || subscribed_scripts || subscribed_search)
                                .then(|| services.notifications.subscribe());
                        let (invoke, invocations) = mpsc::channel(32);
                        let view = markup.map(|markup| BoundView {
                            id: views::next_view_id(),
                            title: manifest
                                .name
                                .unwrap_or_else(|| {
                                    path.file_stem()
                                        .unwrap_or(path.as_os_str())
                                        .to_string_lossy()
                                        .into_owned()
                                })
                                .into(),
                            markup: Arc::new(markup),
                            bindings: view_bindings.borrow_and_update().clone(),
                            retired,
                        });
                        let bindings = view.is_some().then_some(view_bindings);
                        state.send_replace(State::Running {
                            actions: actions.into(),
                            invoke,
                            view,
                            watches_script_search: subscribed_search,
                        });
                        wait_running(
                            &mut host,
                            RunningEvents {
                                positions,
                                notifications,
                                script_changes: subscribed_scripts,
                                media_controls: subscribed_controls,
                                script_searches: subscribed_search,
                                bindings,
                                shortcut_changes,
                                state: &state,
                            },
                            invocations,
                            &services.source,
                            &mut reload,
                            &mut stop,
                        )
                        .await
                    }
                    Err(error) => Err(error.to_string()),
                };
                match next {
                    Ok(recompile) => {
                        let result = host.shutdown().await;
                        if !recompile {
                            if let Err(error) = result {
                                eprintln!("Cannot close plugin {}: {error}", path.display());
                            }
                            return;
                        }
                        match result {
                            Ok(()) => continue,
                            Err(error) => error.to_string(),
                        }
                    }
                    Err(error) => {
                        let _ = host.shutdown().await;
                        error
                    }
                }
            }
            Err(error) => error.to_string(),
        };
        eprintln!("Plugin {} failed: {error}", path.display());
        state.send_replace(State::Faulted(error.into()));
        let retry = tokio::select! {
            biased;
            _ = &mut stop => false,
            request = reload.recv() => request.is_some(),
        };
        if !retry {
            return;
        }
    }
}

#[derive(Debug, Default)]
pub(in crate::app) struct PluginShutdown {
    pub(super) running: Vec<PluginWorker>,
    pub(super) stopped: Vec<JoinHandle<()>>,
}

impl PluginShutdown {
    pub(in crate::app) async fn finish(mut self) {
        self.stopped
            .extend(self.running.into_iter().map(PluginWorker::stop));
        for task in self.stopped {
            join_worker(task).await;
        }
    }
}

pub(super) async fn join_worker(task: JoinHandle<()>) {
    if let Err(error) = task.await {
        eprintln!("Plugin worker failed: {error}");
    }
}
