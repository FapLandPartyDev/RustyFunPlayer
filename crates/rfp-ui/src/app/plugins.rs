//! Keep plugin compilation and process ownership off the GPUI thread.

use crate::app::theme::colors;
use crate::app::widgets::modal::Modal;
use crate::i18n::tr;
use std::{
    collections::BTreeMap,
    io,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use gpui::{
    Context, Entity, FontWeight, IntoElement, Render, SharedString, Task, Window, div, prelude::*,
    px, rgb,
};
use gpui_component::{ActiveTheme, Disableable, Icon, WindowExt, tooltip::Tooltip};
use rfp_adapters::plugin_host::{
    MediaRequest, PluginAxisService, PluginViewMarkup, ShortcutActionInfo, ShortcutGesture,
    ShortcutGestureKind, ViewBindings, ViewValue,
};
use rfp_core::{
    axis::AxisId,
    media::{MediaContext, ResourceInfo},
    script::Resource,
    time::TimeSpan,
};
use tokio::{
    runtime::Handle,
    sync::{Mutex, broadcast, mpsc, oneshot, watch},
    task::JoinHandle,
};

use super::{
    playback::{PluginNotification, ScriptSearch},
    widgets::{all_small_caps, toolbar_button},
};
use catalog::{Catalog, Revision, SourceWatch};

mod catalog;
mod services;
mod views;
mod worker;
pub(super) use services::{MediaSource, axis_service, media_service};
pub(super) use views::{PluginStrip, PluginVisibilityChanged};
pub(super) use worker::PluginShutdown;
use worker::{join_worker, run};

#[derive(Clone, Debug)]
enum State {
    Compiling,
    Running {
        actions: Arc<[ShortcutActionInfo]>,
        invoke: mpsc::Sender<PluginCommand>,
        view: Option<BoundView>,
        watches_script_search: bool,
    },
    Faulted(SharedString),
}

#[derive(Clone, Debug)]
struct BoundView {
    id: u64,
    title: SharedString,
    markup: Arc<PluginViewMarkup>,
    bindings: Arc<ViewBindings>,
    retired: watch::Receiver<()>,
}

#[derive(Debug)]
enum PluginCommand {
    Shortcut(ShortcutInvocation),
    Activate(bool, oneshot::Sender<()>),
    ViewClick(String),
    SetViewValue(String, ViewValue),
    ToggleViewCheckbox { binding: String, three_state: bool },
}

impl State {
    fn summary(&self) -> SharedString {
        match self {
            Self::Compiling => tr().msg_plugin_compiling().into(),
            Self::Running { .. } => tr().msg_plugin_running().into(),
            Self::Faulted(error) => error.clone(),
        }
    }
}

#[derive(Debug)]
struct ShortcutInvocation {
    name: String,
    value: Option<f64>,
    gesture: ShortcutGesture,
    completion: oneshot::Sender<Result<(), String>>,
}

#[derive(Debug)]
struct PluginWorker {
    reload: mpsc::Sender<()>,
    stop: oneshot::Sender<()>,
    task: JoinHandle<()>,
}

impl PluginWorker {
    fn stop(self) -> JoinHandle<()> {
        let _ = self.stop.send(());
        self.task
    }
}

#[derive(Debug)]
struct Row {
    state: State,
    revision: Revision,
    worker: PluginWorker,
    _updates: Task<()>,
}

impl Row {
    fn queue_compile(&mut self) {
        if self.worker.reload.try_send(()).is_ok() {
            self.state = State::Compiling;
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct MediaPosition {
    generation: u64,
    position: TimeSpan,
    force_seek: bool,
}

#[derive(Clone)]
struct PluginServices {
    compiler: Arc<Mutex<()>>,
    media: mpsc::Sender<MediaRequest>,
    axes: PluginAxisService,
    working_directory: Option<PathBuf>,
    source: watch::Receiver<Option<(u64, MediaSource)>>,
    positions: broadcast::Sender<MediaPosition>,
    notifications: broadcast::Sender<PluginNotification>,
}

/// Plugin rows and a revision that every mutable access advances. Equal
/// revisions prove that no row, and so no declared shortcut action, changed.
#[derive(Debug, Default)]
struct Rows {
    rows: BTreeMap<PathBuf, Row>,
    revision: u64,
}

impl std::ops::Deref for Rows {
    type Target = BTreeMap<PathBuf, Row>;

    fn deref(&self) -> &Self::Target {
        &self.rows
    }
}

impl Rows {
    fn touch(&mut self) -> &mut BTreeMap<PathBuf, Row> {
        self.revision = self.revision.wrapping_add(1);
        &mut self.rows
    }
}

#[derive(Debug)]
pub(super) struct Plugins {
    rows: Rows,
    stopped: BTreeMap<PathBuf, JoinHandle<()>>,
    error: Option<SharedString>,
    discovery: Option<Task<()>>,
    positions: broadcast::Sender<MediaPosition>,
    notifications: broadcast::Sender<PluginNotification>,
    views: views::Selection,
}

fn unambiguous_shortcuts<'a>(
    owners: impl Iterator<Item = &'a [ShortcutActionInfo]>,
    gesture: ShortcutGestureKind,
) -> BTreeMap<&'a str, &'a ShortcutActionInfo> {
    let mut actions = BTreeMap::new();
    for (owner, declared) in owners.enumerate() {
        for action in declared.iter().filter(|action| action.accepts(gesture)) {
            actions
                .entry(action.name.as_str())
                .and_modify(|(first_owner, unique)| {
                    if *first_owner != owner {
                        *unique = None;
                    }
                })
                .or_insert((owner, Some(action)));
        }
    }
    actions
        .into_iter()
        .filter_map(|(name, (_, action))| Some((name, action?)))
        .collect()
}

impl Plugins {
    pub(super) fn start(
        directory: PathBuf,
        runtime: &Handle,
        source: watch::Receiver<Option<(u64, MediaSource)>>,
        media: mpsc::Sender<MediaRequest>,
        axes: PluginAxisService,
        notifications: broadcast::Sender<PluginNotification>,
        cx: &mut Context<Self>,
    ) -> Self {
        let directory_to_watch = directory.clone();
        let watcher = runtime.spawn_blocking(move || SourceWatch::open(&directory_to_watch));
        let runtime = runtime.clone();
        let (positions, _) = broadcast::channel(128);
        let services = PluginServices {
            compiler: Arc::new(Mutex::new(())),
            media,
            axes,
            working_directory: directory.parent().map(Path::to_path_buf),
            source,
            positions: positions.clone(),
            notifications: notifications.clone(),
        };
        let discovery = cx.spawn(async move |this, cx| {
            let (mut watcher, mut warning) = match watcher.await {
                Ok(Ok(watcher)) => (Some(watcher), None),
                Ok(Err(error)) => (None, Some(tr().msg_plugin_watch_failed(error.to_string()))),
                Err(error) => (
                    None,
                    Some(tr().msg_plugin_watcher_stopped(error.to_string())),
                ),
            };
            loop {
                let path = directory.clone();
                let result = runtime
                    .spawn_blocking(move || catalog::scan(&path))
                    .await
                    .map_err(io::Error::other)
                    .and_then(|result| result);
                if this
                    .update(cx, |this, cx| {
                        this.error = match result {
                            Ok(catalog) => this
                                .reconcile(catalog, &services, &runtime, cx)
                                .or_else(|| warning.clone()),
                            Err(error) => Some(tr().msg_plugin_read_failed(error.to_string())),
                        }
                        .map(Into::into);
                        cx.notify();
                    })
                    .is_err()
                {
                    break;
                }
                let Some(watcher) = &mut watcher else {
                    break;
                };
                if watcher.changes.changed().await.is_err() {
                    break;
                }
                // Coalesce the create/rename/write events from a single editor save.
                cx.background_executor()
                    .timer(Duration::from_millis(150))
                    .await;
                warning = watcher
                    .changes
                    .borrow_and_update()
                    .as_ref()
                    .map(|error| tr().msg_plugin_watch_error(error));
                if let Err(error) = watcher.rearm() {
                    warning.get_or_insert_with(|| tr().msg_plugin_watch_failed(error.to_string()));
                }
            }
        });
        Self {
            discovery: Some(discovery),
            positions,
            notifications,
            rows: Rows::default(),
            stopped: BTreeMap::new(),
            error: None,
            views: views::Selection::new(cx),
        }
    }

    pub(super) fn publish_position(&self, generation: u64, position: TimeSpan, force_seek: bool) {
        let _ = self.positions.send(MediaPosition {
            generation,
            position,
            force_seek,
        });
    }

    pub(super) fn watches_script_search(&self) -> bool {
        self.rows.values().any(|row| {
            matches!(
                row.state,
                State::Running {
                    watches_script_search: true,
                    ..
                }
            )
        })
    }

    pub(super) fn publish_script_search(
        &self,
        generation: Option<u64>,
        media: Arc<ResourceInfo<MediaContext>>,
        scripts: Vec<(AxisId, Option<Arc<Resource>>)>,
    ) {
        let _ = self
            .notifications
            .send(PluginNotification::Search(Arc::new(ScriptSearch {
                generation,
                media,
                scripts,
            })));
    }

    fn shortcut_owners(
        &self,
    ) -> impl Iterator<Item = (&[ShortcutActionInfo], &mpsc::Sender<PluginCommand>)> {
        self.rows.values().filter_map(|row| match &row.state {
            State::Running {
                actions, invoke, ..
            } => Some((actions.as_ref(), invoke)),
            _ => None,
        })
    }

    /// Changes whenever the running plugins' declared actions may have.
    pub(super) fn shortcut_actions_revision(&self) -> u64 {
        self.rows.revision
    }

    pub(super) fn shortcut_actions(
        &self,
        gesture: ShortcutGestureKind,
    ) -> BTreeMap<&str, &ShortcutActionInfo> {
        unambiguous_shortcuts(self.shortcut_owners().map(|(actions, _)| actions), gesture)
    }

    pub(super) fn invoke_shortcut(
        &self,
        name: &str,
        value: Option<f64>,
        gesture: ShortcutGesture,
    ) -> Result<Option<oneshot::Receiver<Result<(), String>>>, String> {
        let mut owners = self.shortcut_owners().filter_map(|(actions, invoke)| {
            actions
                .iter()
                .any(|action| action.name == name && action.accepts(gesture.kind()))
                .then_some(invoke)
        });
        let Some(invoke) = owners.next() else {
            return Ok(None);
        };
        if owners.next().is_some() {
            return Err(tr().msg_plugin_action_ambiguous(name));
        }
        let (completion, result) = oneshot::channel();
        invoke
            .try_send(PluginCommand::Shortcut(ShortcutInvocation {
                name: name.to_owned(),
                value,
                gesture,
                completion,
            }))
            .map_err(|error| tr().msg_plugin_invoke_failed(name, error.to_string()))?;
        Ok(Some(result))
    }

    fn reconcile(
        &mut self,
        catalog: Catalog,
        services: &PluginServices,
        runtime: &Handle,
        cx: &mut Context<Self>,
    ) -> Option<String> {
        self.stopped.retain(|_, task| !task.is_finished());
        for (path, row) in self
            .rows
            .touch()
            .extract_if(.., |path, _| catalog.confirms_removal(path))
        {
            self.stopped.insert(path, row.worker.stop());
        }
        for (path, revision) in catalog.sources {
            if let Some(row) = self.rows.touch().get_mut(&path) {
                if row.revision != revision {
                    row.revision = revision;
                    row.queue_compile();
                }
            } else {
                self.add(path, revision, services.clone(), runtime, cx);
            }
        }
        self.refresh_view_selection(cx);
        catalog.warning
    }

    fn add(
        &mut self,
        path: PathBuf,
        revision: Revision,
        services: PluginServices,
        runtime: &Handle,
        cx: &mut Context<Self>,
    ) {
        let (reload, requests) = mpsc::channel(1);
        let (stop, shutdown) = oneshot::channel();
        let (state, mut updates) = watch::channel(State::Compiling);
        let previous = self.stopped.remove(&path);
        let worker_path = path.clone();
        let task = runtime.spawn(async move {
            // A file reinstated during OnClose must observe the old instance's saved settings.
            if let Some(previous) = previous {
                join_worker(previous).await;
            }
            run(worker_path, services, requests, shutdown, state).await;
        });
        let row_path = path.clone();
        let updates = cx.spawn(async move |this, cx| {
            while updates.changed().await.is_ok() {
                let state = updates.borrow_and_update().clone();
                if this
                    .update(cx, |this, cx| {
                        if let Some(row) = this.rows.touch().get_mut(&row_path) {
                            row.state = state;
                            this.refresh_view_selection(cx);
                            cx.notify();
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        });
        self.rows.touch().insert(
            path,
            Row {
                state: State::Compiling,
                revision,
                worker: PluginWorker { reload, stop, task },
                _updates: updates,
            },
        );
    }

    pub(super) fn take_workers(&mut self) -> PluginShutdown {
        self.discovery.take();
        let running = std::mem::take(self.rows.touch())
            .into_values()
            .map(|row| row.worker)
            .collect();
        PluginShutdown {
            running,
            stopped: std::mem::take(&mut self.stopped).into_values().collect(),
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use rfp_adapters::{plugin_host::MediaControl, sources::mpv::MpvSession};
    use tokio::{
        io::{AsyncBufReadExt, BufReader},
        net::UnixListener,
        time::timeout,
    };

    #[tokio::test]
    async fn a_callback_from_an_old_source_cannot_seek_its_replacement()
    -> Result<(), Box<dyn std::error::Error>> {
        let directory = tempfile::tempdir()?;
        let endpoint = directory.path().join("mpv.sock");
        let listener = UnixListener::bind(&endpoint)?;
        let (session, _events) = MpvSession::connect_ordered(&endpoint).await?;
        let (peer, _) = listener.accept().await?;
        let mut lines = BufReader::new(peer).lines();
        for _ in 0..5 {
            assert!(
                timeout(Duration::from_secs(2), lines.next_line())
                    .await??
                    .is_some()
            );
        }
        let (source, requests) = media_service(&Handle::current());
        source.send_replace(Some((2, MediaSource::Mpv(session.client()))));
        for generation in [1, 2] {
            let (completion, result) = oneshot::channel();
            requests
                .send(MediaRequest {
                    control: MediaControl::Seek(TimeSpan::from_ticks(
                        generation as i64 * 10_000_000,
                    )),
                    source_generation: Some(generation),
                    completion,
                })
                .await?;
            timeout(Duration::from_secs(2), result).await???;
        }
        assert_eq!(
            timeout(Duration::from_secs(2), lines.next_line())
                .await??
                .as_deref(),
            Some(r#"{ "command": ["set_property", "time-pos", "2.0000"] }"#)
        );
        session.shutdown().await?;
        assert!(
            timeout(Duration::from_secs(2), lines.next_line())
                .await??
                .is_none()
        );
        Ok(())
    }
}

pub(super) fn status_button(plugins: Entity<Plugins>) -> impl IntoElement {
    toolbar_button(
        "plugin-status",
        Icon::default()
            .path("rfp/power-plug.svg")
            .text_color(rgb(colors::BLUE_GREY_100)),
        24.0,
    )
    .w(px(40.0))
    .h(px(32.0))
    .accessibility_label(tr().msg_plugin_plugins())
    .tooltip(tr().msg_plugin_plugins())
    .on_click(move |_, window, cx| open_status(plugins.clone(), window, cx))
}

pub(super) fn open_status(plugins: Entity<Plugins>, window: &mut Window, cx: &mut gpui::App) {
    window.open_modal(cx, move |dialog, _, cx| {
        let empty = plugins.read(cx).rows.is_empty();
        let modern = super::ui::Interface::modern(cx);
        let dialog = dialog
            .width(px(if modern {
                super::ui::plugins::WIDTH
            } else if empty {
                200.0
            } else {
                420.0
            }))
            .p(px(0.0))
            .centered()
            .close_button(false)
            .child(plugins.clone());
        if modern {
            super::ui::plugins::surface(dialog, cx)
        } else {
            dialog
        }
    });
}

impl Plugins {
    /// The rows for the Material 3 dialog.
    fn entries(&self, cx: &mut Context<Self>) -> Vec<super::ui::plugins::Entry> {
        use super::ui::plugins::{Entry, Status};
        self.rows
            .iter()
            .map(|(path, row)| {
                let status = match row.state {
                    State::Compiling => Status::Compiling,
                    State::Running { .. } => Status::Running,
                    State::Faulted(_) => Status::Faulted,
                };
                let name = path
                    .file_name()
                    .unwrap_or(path.as_os_str())
                    .to_string_lossy()
                    .into_owned();
                let path = path.clone();
                Entry {
                    name,
                    status,
                    summary: row.state.summary(),
                    compile: Box::new(cx.listener(move |this, _, _, cx| {
                        if let Some(row) = this.rows.touch().get_mut(&path) {
                            row.queue_compile();
                            cx.notify();
                        }
                    })),
                }
            })
            .collect()
    }
}

impl Render for Plugins {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if super::ui::Interface::modern(cx) {
            let entries = self.entries(cx);
            return super::ui::plugins::dialog(entries, self.error.clone(), window, cx)
                .into_any_element();
        }
        let foreground = cx.theme().foreground;
        let background = cx.theme().background;
        let rows = self.rows.iter().enumerate().map(|(index, (path, row))| {
            let (icon, color) = match row.state {
                State::Compiling => ("rfp/wrench.svg", foreground),
                State::Running { .. } => ("rfp/play.svg", rgb(colors::ACTIVE).into()),
                State::Faulted(_) => ("rfp/exclamation-thick.svg", rgb(colors::FAULT).into()),
            };
            let path = path.clone();
            let summary = row.state.summary();
            let name = path
                .file_name()
                .unwrap_or(path.as_os_str())
                .to_string_lossy()
                .into_owned();
            div()
                .flex()
                .h(px(30.0))
                .items_center()
                .rounded(px(2.0))
                .shadow_sm()
                .bg(background)
                .child(
                    div()
                        .id(("plugin-state", index))
                        .size(px(30.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(gpui::svg().path(icon).size(px(20.0)).text_color(color))
                        .tooltip(move |window, cx| Tooltip::new(summary.clone()).build(window, cx)),
                )
                .child(
                    div()
                        .flex_1()
                        .overflow_hidden()
                        .text_ellipsis()
                        .pl(px(10.0))
                        .child(name),
                )
                .child(
                    toolbar_button(
                        ("plugin-compile", index),
                        Icon::default().path("rfp/replay.svg"),
                        20.0,
                    )
                    .size(px(30.0))
                    .tooltip(tr().msg_plugin_compile())
                    .accessibility_label(tr().msg_plugin_compile())
                    .disabled(matches!(row.state, State::Compiling))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(row) = this.rows.touch().get_mut(&path) {
                            row.queue_compile();
                            cx.notify();
                        }
                    })),
                )
        });
        div()
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(px(4.0))
            .child(
                div()
                    .h(px(34.0))
                    .px(px(8.0))
                    .flex()
                    .items_center()
                    .justify_between()
                    .bg(rgb(colors::BLUE_GREY_400))
                    .text_color(rgb(colors::WHITE))
                    .child(
                        div()
                            .pl(px(2.0))
                            .text_size(px(14.0))
                            .font_weight(FontWeight::BOLD)
                            .font_features(all_small_caps())
                            .child(tr().msg_plugin_plugins()),
                    )
                    .child(
                        toolbar_button(
                            "plugin-dialog-close",
                            Icon::default()
                                .path("rfp/close.svg")
                                .text_color(rgb(colors::WHITE)),
                            20.0,
                        )
                        .size(px(24.0))
                        .accessibility_label(tr().msg_common_close())
                        .on_click(|_, window, cx| window.close_dialog(cx)),
                    ),
            )
            .child(
                div()
                    .id("plugin-rows")
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .p(px(10.0))
                    .max_h(px(366.0))
                    .overflow_y_scroll()
                    .when_some(self.error.clone(), |list, error| {
                        list.text_color(rgb(colors::FAULT)).child(error)
                    })
                    .children(rows),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod shortcut_catalog_tests {
    use super::*;

    #[test]
    fn shortcut_ambiguity_depends_on_eligible_plugin_owners() {
        use ShortcutGestureKind::{Axis, Empty, Toggle};
        let action = |gesture| ShortcutActionInfo {
            name: "Shared action".into(),
            setting: None,
            gesture: Some(gesture),
        };
        let button = [action(Empty)];
        let axis = [action(Axis), action(Axis)];
        let owners = [button.as_slice(), axis.as_slice()];
        for (gesture, owner) in [(Empty, owners[0]), (Axis, owners[1])] {
            let catalog = unambiguous_shortcuts(owners.into_iter(), gesture);
            assert!(std::ptr::eq(catalog["Shared action"], &owner[0]));
        }
        assert!(unambiguous_shortcuts(owners.into_iter(), Toggle).is_empty());
        let other = [action(Axis)];
        let owners = [owners[0], owners[1], other.as_slice()];
        assert!(unambiguous_shortcuts(owners.into_iter(), Axis).is_empty());
        assert_eq!(unambiguous_shortcuts(owners.into_iter(), Empty).len(), 1);
    }
}
