//! Application-owned MCP service. All tool calls run on the GPUI foreground executor.

mod protocol;
mod tools;
mod transport;

use gpui::{App, ClipboardItem, Global};
use rfp_adapters::storage::SettingsFile;
use tokio::sync::mpsc;

pub(crate) use transport::bridge;

struct Control {
    enabled: bool,
    profile: SettingsFile,
    runtime: tokio::runtime::Handle,
    requests: mpsc::Sender<protocol::Request>,
    server: Option<transport::Server>,
    clipboard: Option<ClipboardItem>,
}
impl Global for Control {}

pub(crate) fn install(
    initially_enabled: bool,
    profile: SettingsFile,
    runtime: tokio::runtime::Handle,
    cx: &mut App,
) {
    let (requests, mut incoming) = mpsc::channel::<protocol::Request>(8);
    cx.set_global(Control {
        enabled: initially_enabled,
        profile,
        runtime,
        requests,
        server: None,
        clipboard: None,
    });
    if initially_enabled && let Err(error) = set_enabled(true, cx) {
        log::error!("Cannot start MCP: {error}");
    }
    cx.spawn(async move |cx| {
        while let Some(request) = incoming.recv().await {
            if !request.cancel.is_cancelled() && !request.reply.is_closed() {
                let result = cx.update(|cx| with_clipboard(cx, request.job));
                let _ = request.reply.send(result);
            }
        }
    })
    .detach();
}

fn with_clipboard<T>(cx: &mut App, action: impl FnOnce(&mut App) -> T) -> T {
    let mut clipboard = cx.global_mut::<Control>().clipboard.take();
    let result = cx.with_clipboard(&mut clipboard, action);
    if enabled(cx) {
        cx.global_mut::<Control>().clipboard = clipboard;
    }
    result
}

pub(crate) fn enabled(cx: &App) -> bool {
    cx.try_global::<Control>()
        .is_some_and(|control| control.enabled)
}

pub(crate) fn set_enabled(enabled: bool, cx: &mut App) -> std::io::Result<()> {
    let control = cx.global_mut::<Control>();
    if enabled && control.server.is_none() {
        control.server = Some(transport::Server::start(
            &control.profile,
            &control.runtime,
            control.requests.clone(),
        )?);
    }
    if !enabled {
        control.server = None;
        control.clipboard = None;
    }
    control.enabled = enabled;
    Ok(())
}
