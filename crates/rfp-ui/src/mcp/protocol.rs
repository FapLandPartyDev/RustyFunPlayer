//! MCP stdio framing is handled by the transport. This module owns JSON-RPC and session state.

use std::time::Duration;

use gpui::App;
use serde_json::{Value, json};
use tokio::{
    sync::{mpsc, oneshot},
    time::Instant,
};
use tokio_util::sync::CancellationToken;

use super::tools::{self, Command, ToolResult};

const VERSIONS: &[&str] = &["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];
const WAIT_POLL: Duration = Duration::from_millis(100);

pub(super) type Job = Box<dyn FnOnce(&mut App) -> ToolResult + Send>;

pub(super) struct Request {
    pub job: Job,
    pub reply: oneshot::Sender<ToolResult>,
    pub cancel: CancellationToken,
}

#[derive(Default)]
pub(super) enum Session {
    #[default]
    New,
    Initialized,
    Ready,
}

impl Session {
    pub async fn handle(
        &mut self,
        line: &str,
        requests: &mpsc::Sender<Request>,
        cancel: &CancellationToken,
    ) -> Option<Value> {
        let error = |id: Value, code, message| json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}});
        let Ok(message) = serde_json::from_str::<Value>(line) else {
            return Some(error(Value::Null, -32700, "Parse error"));
        };
        let id = message.get("id");
        let Some(method) = message.get("method").and_then(Value::as_str).filter(|_| {
            message.get("jsonrpc").and_then(Value::as_str) == Some("2.0")
                && id.is_none_or(|id| id.is_string() || id.is_number())
        }) else {
            // Responses to server requests do not require a response of their own.
            if message.get("jsonrpc").and_then(Value::as_str) == Some("2.0")
                && id.is_some()
                && message.get("method").is_none()
                && (message.get("result").is_some() || message.get("error").is_some())
            {
                return None;
            }
            return Some(error(Value::Null, -32600, "Invalid Request"));
        };
        let Some(id) = id.cloned() else {
            if method == "notifications/initialized" && matches!(self, Self::Initialized) {
                *self = Self::Ready;
            }
            return None;
        };
        let params = &message["params"];
        let result = match method {
            "initialize" if matches!(self, Self::New) => {
                let Some(requested) = params["protocolVersion"].as_str() else {
                    return Some(error(id, -32602, "Missing protocolVersion"));
                };
                let version = if VERSIONS.contains(&requested) {
                    requested
                } else {
                    VERSIONS[0]
                };
                *self = Self::Initialized;
                json!({
                    "protocolVersion": version,
                    "capabilities": {"tools": {}},
                    "serverInfo": {"name": "rustyfunplayer", "version": env!("CARGO_PKG_VERSION")},
                    "instructions": "Controls the running RustyFunPlayer desktop. List windows and inspect a window before you interact with it. Use accessibility node IDs for labeled widgets and screenshots for custom controls. Use ui_wait instead of repeated inspections, player_state for playback, axis and output state, and app_log to diagnose failures."
                })
            }
            "ping" => json!({}),
            _ if !matches!(self, Self::Ready) => {
                return Some(error(id, -32002, "Server is not initialized"));
            }
            "tools/list" => json!({"tools": tools::list()}),
            "tools/call" => {
                let Some(name) = params["name"].as_str() else {
                    return Some(error(id, -32602, "Missing tool name"));
                };
                let arguments = params
                    .get("arguments")
                    .cloned()
                    .unwrap_or_else(|| json!({}));
                let Some(command) = Command::parse(name, arguments) else {
                    return Some(error(id, -32602, "Unknown tool"));
                };
                let result = match command {
                    Err(error) => Err(error.to_string()),
                    Ok(Command::ui_wait(wait)) => wait_until(wait, requests, cancel).await,
                    Ok(command) => run(requests, cancel, Box::new(move |cx| command.run(cx))).await,
                };
                match result {
                    Ok(content) => json!({"content": content}),
                    Err(message) => {
                        json!({"content": [{"type": "text", "text": message}], "isError": true})
                    }
                }
            }
            _ => return Some(error(id, -32601, "Method not found")),
        };
        Some(json!({"jsonrpc": "2.0", "id": id, "result": result}))
    }
}

async fn run(requests: &mpsc::Sender<Request>, cancel: &CancellationToken, job: Job) -> ToolResult {
    let (reply, receiver) = oneshot::channel();
    let request = Request {
        job,
        reply,
        cancel: cancel.clone(),
    };
    if requests.send(request).await.is_err() {
        return Err("RustyFunPlayer closed".into());
    }
    receiver
        .await
        .unwrap_or_else(|_| Err("RustyFunPlayer closed".into()))
}

/// Polls between foreground checks, so a wait never holds up other clients.
/// A check reports an unmet condition as empty content.
async fn wait_until(
    wait: tools::Wait,
    requests: &mpsc::Sender<Request>,
    cancel: &CancellationToken,
) -> ToolResult {
    let timeout = wait.timeout()?;
    let deadline = Instant::now() + timeout;
    loop {
        let check = Command::ui_wait(wait.clone());
        let content = run(requests, cancel, Box::new(move |cx| check.run(cx))).await?;
        if !content.is_empty() {
            return Ok(content);
        }
        if Instant::now() >= deadline {
            return Err(format!(
                "The condition was not met within {} ms",
                timeout.as_millis()
            ));
        }
        tokio::select! {
            () = cancel.cancelled() => return Err("MCP stopped".into()),
            () = tokio::time::sleep(WAIT_POLL) => {}
        }
    }
}
