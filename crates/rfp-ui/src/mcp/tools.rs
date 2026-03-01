//! Typed tool registration. Each argument type also generates its MCP input schema.

use std::{path::PathBuf, time::Duration};

use accesskit::{Action, ActionData, ActionRequest, NodeId, TreeId};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use gpui::{
    App, ClipboardItem, ExternalPaths, FileDropEvent, KeyUpEvent, Keystroke, Modifiers,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, NavigationDirection, Pixels,
    PlatformInput, Point, ScrollDelta, ScrollEvent, Window, point, px, size,
};
use image::{ImageEncoder, codecs::png::PngEncoder};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{
    app::{mcp_settings, mcp_shortcuts, mcp_state},
    logging::{self, LogLevel},
};

pub(super) type ToolResult = Result<Vec<Value>, String>;

const MAX_WAIT: Duration = Duration::from_secs(30);

macro_rules! register_tools {
    ($($name:ident($args:ty) => $description:literal),+ $(,)?) => {
        #[allow(non_camel_case_types)]
        pub(super) enum Command { $($name($args)),+ }

        impl Command {
            pub(super) fn parse(name: &str, arguments: Value) -> Option<serde_json::Result<Self>> {
                match name {
                    $(stringify!($name) => Some(serde_json::from_value(arguments).map(Self::$name)),)+
                    _ => None,
                }
            }

            pub(super) fn run(self, cx: &mut App) -> ToolResult {
                match self {
                    $(Self::$name(arguments) => $name(arguments, cx)),+
                }
            }
        }

        pub(super) fn list() -> Vec<Value> {
            vec![$({
                let mut schema = json!(schemars::schema_for!($args));
                schema["type"] = json!("object");
                json!({
                    "name": stringify!($name),
                    "description": $description,
                    "inputSchema": schema,
                })
            }),+]
        }
    };
}

register_tools! {
    ui_list_windows(Empty) => "List live RustyFunPlayer windows and their IDs. Includes settings and separate dialogs.",
    ui_inspect(Inspect) => "Read the live accessibility tree and optionally take a screenshot. Use filter to return only matching nodes. Use screenshot=true to locate canvases, icon buttons and other controls. Node bounds and all input coordinates are logical pixels relative to the window; divide image pixels by scale_factor.",
    ui_input(Input) => "Operate any rendered RustyFunPlayer control using accessibility node actions, pointer gestures, keyboard input or a file drop. A pointer position is either logical {x, y} or {node_id} for the center of a node, with an optional offset from its top-left corner. Use picker_paths with the input that opens a file/folder picker.",
    ui_wait(Wait) => "Wait until a window or matching accessibility nodes appear, or with gone=true disappear. Returns the window and matching nodes. Use it after an input or a queued shortcut instead of repeated inspections.",
    player_state(Empty) => "Read the source, playback clock, axis values and scripts, output connections and recently reported errors.",
    app_log(LogQuery) => "Read recent application log records from this session, oldest first. Use it to find why a connection or action failed.",
    shortcut_actions(mcp_shortcuts::Catalog) => "List native, output and active plugin shortcut actions for the specified gesture type. Optional name filter.",
    shortcut_invoke(mcp_shortcuts::Invocation) => "Queue a named shortcut action on the same runner used by desktop shortcuts. Inspect the UI to confirm asynchronous effects.",
    shortcut_capture(mcp_shortcuts::Capture) => "Record a keyboard, mouse, gamepad or TCode input in the open shortcut editor after Start capturing.",
    ui_clipboard(ClipboardOperation) => "Read or write MCP session clipboard text for application workflows such as device and shortcut import/export.",
    ui_window(WindowCommand) => "Activate, minimize, maximize/restore, resize or close a RustyFunPlayer window.",
    settings_read(SettingsQuery) => "Read the settings document the app saves: general, source and output settings as JSON. Use pointer for one part, for example /serial or /source_instances. The full read lists the top-level settings settings_write accepts.",
    settings_write(SettingsPatch) => "Change settings with an RFC 7386 JSON merge patch over the document settings_read returns, and apply them to the running app. Objects merge and null removes a member, such as an added source or output instance. A visible flag lists or removes a source or output. Sources must be disconnected while they change. Outputs must be disconnected while they change, but a connected output can be removed. A write that includes a setting MCP cannot change, or a connected source or output, changes nothing. Returns changed settings, the JSON pointers that took a different value than requested, and errors the app reported. Credentials stay in the system credential store.",
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct Empty {}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct Inspect {
    window_id: u64,
    #[serde(default)]
    screenshot: bool,
    /// Return only matching nodes instead of the whole tree.
    filter: Option<NodeFilter>,
}

#[derive(Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct NodeFilter {
    /// Case-insensitive text in a node's label, description, value, placeholder, tooltip or element ID.
    text: Option<String>,
    /// Require one of those fields to equal the text, ignoring case.
    #[serde(default)]
    exact: bool,
    /// Accessibility role, for example Button, TextInput or Slider.
    role: Option<String>,
    /// Skip disabled nodes.
    #[serde(default)]
    enabled: bool,
}

impl NodeFilter {
    fn matches(&self, node: &Value) -> bool {
        let aria = &node["aria"];
        let role = self.role.as_deref().is_none_or(|role| {
            aria["role"]
                .as_str()
                .is_some_and(|actual| actual.eq_ignore_ascii_case(role))
        });
        let text = self.text.as_deref().is_none_or(|text| {
            let text = text.to_lowercase();
            [
                &aria["label"],
                &aria["description"],
                &aria["value"],
                &aria["placeholder"],
                &aria["tooltip"],
                &node["element_id"],
            ]
            .into_iter()
            .filter_map(Value::as_str)
            .map(str::to_lowercase)
            .any(|field| {
                if self.exact {
                    field == text
                } else {
                    field.contains(&text)
                }
            })
        });
        let enabled = !self.enabled || aria["disabled"] != true;
        role && text && enabled
    }
}

#[derive(Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct Wait {
    /// Window to search.
    window_id: Option<u64>,
    /// Exact window title, for a window that may not be open yet, for example Settings.
    window_title: Option<String>,
    /// Nodes to wait for. Without a filter the call waits for the window itself.
    filter: Option<NodeFilter>,
    /// Wait until nothing matches.
    #[serde(default)]
    gone: bool,
    /// At most 30000. Defaults to 5000.
    timeout_ms: Option<u16>,
}

impl Wait {
    pub(super) fn timeout(&self) -> Result<Duration, String> {
        if self.window_id.is_none() && self.window_title.is_none() {
            return Err("Supply a window_id or window_title".into());
        }
        let timeout = Duration::from_millis(self.timeout_ms.unwrap_or(5000).into());
        if timeout > MAX_WAIT {
            return Err("Wait at most 30000 ms".into());
        }
        Ok(timeout)
    }
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct LogQuery {
    /// Lowest level to return. Defaults to warn.
    #[serde(default)]
    minimum: MinimumLevel,
    /// Most recent records to return, up to 500. Defaults to 50.
    limit: Option<u16>,
}

#[derive(Clone, Copy, Default, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
enum MinimumLevel {
    Info,
    #[default]
    Warn,
    Error,
}

impl From<MinimumLevel> for LogLevel {
    fn from(level: MinimumLevel) -> Self {
        match level {
            MinimumLevel::Info => Self::Info,
            MinimumLevel::Warn => Self::Warn,
            MinimumLevel::Error => Self::Error,
        }
    }
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct Input {
    window_id: u64,
    event: Event,
    /// Absolute paths for the picker opened by this input. An empty array cancels it.
    picker_paths: Option<Vec<PathBuf>>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
enum Event {
    /// Use the accesskit_id and action name from the latest accessibility tree.
    Accessible {
        node_id: String,
        action: String,
        value: Option<AccessibleValue>,
    },
    /// Move the pointer to inspect a tooltip or reveal a hover control.
    Move { at: Target },
    Click {
        at: Target,
        #[serde(default)]
        button: Button,
        #[serde(default)]
        modifiers: Modifiers,
        #[serde(default)]
        double: bool,
        /// Hold the button for up to 10 seconds before releasing it.
        #[serde(default)]
        hold_ms: u16,
    },
    /// Drag with the left mouse button. Supply intermediate positions for drawing or curve editing.
    Drag {
        from: Target,
        #[serde(default)]
        through: Vec<Target>,
        to: Target,
        #[serde(default)]
        modifiers: Modifiers,
    },
    /// Positive deltas scroll toward the top/left. Negative deltas scroll toward the bottom/right.
    Scroll {
        at: Target,
        delta: Position,
        #[serde(default)]
        modifiers: Modifiers,
    },
    /// A GPUI keystroke, for example 'ctrl-a', 'shift-tab', 'enter' or 'escape'.
    Key { key: String },
    /// Insert text into the focused field, including Unicode and multiline values.
    Text { text: String },
    /// Drop files at a point in the window, using the native file-drop handlers.
    DropFiles { at: Target, paths: Vec<PathBuf> },
}

impl Event {
    fn uses_nodes(&self) -> bool {
        let node = |target: &Target| matches!(target, Target::Node(_));
        match self {
            Self::Accessible { .. } => true,
            Self::Move { at }
            | Self::Click { at, .. }
            | Self::Scroll { at, .. }
            | Self::DropFiles { at, .. } => node(at),
            Self::Drag {
                from, through, to, ..
            } => node(from) || node(to) || through.iter().any(node),
            Self::Key { .. } | Self::Text { .. } => false,
        }
    }
}

#[derive(Deserialize, JsonSchema)]
#[serde(untagged)]
enum Target {
    Point(Position),
    Node(NodeTarget),
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct NodeTarget {
    /// The accesskit_id from the latest inspection.
    node_id: String,
    /// Logical offset from the node's top-left corner. Defaults to its center.
    offset: Option<Position>,
}

/// Resolves pointer targets against the tree drawn for this input.
struct Locator(Option<Value>);

impl Locator {
    fn point(&self, target: &Target) -> Result<Point<Pixels>, String> {
        let NodeTarget { node_id, offset } = match target {
            Target::Point(position) => return Ok(position.point()),
            Target::Node(node) => node,
        };
        let node = self
            .0
            .as_ref()
            .and_then(|tree| tree["nodes"].as_object())
            .and_then(|nodes| {
                nodes
                    .values()
                    .find(|node| node["accesskit_id"] == node_id.as_str())
            })
            .ok_or("The node is unavailable. Inspect the window again.")?;
        let bounds = &node["aria"]["bounds"];
        let field = |name| bounds[name].as_f64().map(|value| value as f32);
        let (Some(x), Some(y), Some(width), Some(height)) =
            (field("x"), field("y"), field("width"), field("height"))
        else {
            return Err("The node has no bounds".into());
        };
        let offset = offset.unwrap_or(Position {
            x: width / 2.0,
            y: height / 2.0,
        });
        Ok(point(px(x + offset.x), px(y + offset.y)))
    }
}

#[derive(Deserialize, JsonSchema)]
#[serde(untagged)]
enum AccessibleValue {
    Text(String),
    Number(f64),
}

#[derive(Clone, Copy, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Position {
    x: f32,
    y: f32,
}

impl Position {
    fn point(self) -> Point<Pixels> {
        point(px(self.x), px(self.y))
    }
}

#[derive(Clone, Copy, Default, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
enum Button {
    #[default]
    Left,
    Right,
    Middle,
    Back,
    Forward,
}

impl From<Button> for MouseButton {
    fn from(button: Button) -> Self {
        match button {
            Button::Left => Self::Left,
            Button::Right => Self::Right,
            Button::Middle => Self::Middle,
            Button::Back => Self::Navigate(NavigationDirection::Back),
            Button::Forward => Self::Navigate(NavigationDirection::Forward),
        }
    }
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct WindowCommand {
    window_id: u64,
    operation: WindowOperation,
}

#[derive(Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
enum WindowOperation {
    Activate,
    Minimize,
    ToggleMaximize,
    ToggleFullscreen,
    Resize { width: u16, height: u16 },
    Close,
}

fn text(value: Value) -> Vec<Value> {
    vec![json!({"type": "text", "text": value.to_string()})]
}

fn with_window(
    id: u64,
    cx: &mut App,
    action: impl FnOnce(&mut Window, &mut App) -> ToolResult,
) -> ToolResult {
    let handle = cx
        .windows()
        .into_iter()
        .find(|window| window.window_id().as_u64() == id)
        .ok_or_else(|| format!("No RustyFunPlayer window with ID {id}"))?;
    handle
        .update(cx, |_, window, cx| action(window, cx))
        .map_err(|error| error.to_string())?
}

fn window_info(window: &Window) -> Value {
    let size = window.viewport_size();
    json!({
        "window_id": window.window_handle().window_id().as_u64(),
        "title": window.window_title(),
        "active": window.is_window_active(),
        "width": f32::from(size.width),
        "height": f32::from(size.height),
        "scale_factor": window.scale_factor(),
    })
}

fn ui_list_windows(_: Empty, cx: &mut App) -> ToolResult {
    let mut windows = cx.windows();
    windows.sort_by_key(|window| window.window_id().as_u64());
    let windows: Vec<_> = windows
        .into_iter()
        .filter_map(|handle| handle.update(cx, |_, window, _| window_info(window)).ok())
        .collect();
    Ok(text(json!({"windows": windows})))
}

/// The accessibility tree of the latest frame. AccessKit bounds are physical
/// pixels; they are converted to the logical pixels that input uses.
fn logical_tree(window: &Window) -> Option<Value> {
    let mut tree = window
        .debug_a11y_tree_json()
        .and_then(|tree| serde_json::from_str::<Value>(&tree).ok())?;
    let scale = f64::from(window.scale_factor());
    if let Some(nodes) = tree["nodes"].as_object_mut() {
        for node in nodes.values_mut() {
            if let Some(bounds) = node["aria"]["bounds"].as_object_mut() {
                for value in bounds.values_mut() {
                    if let Some(physical) = value.as_f64() {
                        *value = json!((physical / scale * 100.0).round() / 100.0);
                    }
                }
            }
        }
    }
    Some(tree)
}

/// Matching nodes, each with its key in the tree.
fn matching_nodes(tree: Option<&Value>, filter: &NodeFilter) -> Vec<Value> {
    let Some(nodes) = tree.and_then(|tree| tree["nodes"].as_object()) else {
        return Vec::new();
    };
    nodes
        .iter()
        .filter(|(_, node)| filter.matches(node))
        .map(|(key, node)| {
            let mut node = node.clone();
            node["key"] = json!(key);
            node
        })
        .collect()
}

fn ui_inspect(args: Inspect, cx: &mut App) -> ToolResult {
    with_window(args.window_id, cx, |window, cx| {
        window.draw_for_inspection(true, cx);
        let tree = logical_tree(window);
        let mut content = text(match &args.filter {
            Some(filter) => json!({
                "window": window_info(window),
                "nodes": matching_nodes(tree.as_ref(), filter),
            }),
            None => json!({"window": window_info(window), "tree": tree}),
        });
        if args.screenshot {
            let image = window
                .render_to_image()
                .map_err(|error| error.to_string())?;
            let mut bytes = Vec::new();
            PngEncoder::new(&mut bytes)
                .write_image(
                    image.as_raw(),
                    image.width(),
                    image.height(),
                    image::ExtendedColorType::Rgba8,
                )
                .map_err(|error| error.to_string())?;
            content.push(
                json!({"type": "image", "mimeType": "image/png", "data": STANDARD.encode(bytes)}),
            );
        }
        Ok(content)
    })
}

fn ui_input(args: Input, cx: &mut App) -> ToolResult {
    with_window(args.window_id, cx, |window, cx| {
        let nodes = args.event.uses_nodes();
        window.draw_for_inspection(nodes, cx);
        let locator = Locator(nodes.then(|| logical_tree(window)).flatten());
        if let Some(paths) = args.picker_paths {
            if matches!(args.event, Event::Click { hold_ms: 1.., .. }) {
                return Err(
                    "A picker selection requires an input without a delayed release".into(),
                );
            }
            cx.with_path_prompt_selection(paths, |cx| args.event.dispatch(window, cx, &locator))?;
        } else {
            args.event.dispatch(window, cx, &locator)?;
        }
        Ok(text(json!({"dispatched": true})))
    })
}

fn ui_wait(args: Wait, cx: &mut App) -> ToolResult {
    let handle = cx.windows().into_iter().find(|handle| {
        args.window_id
            .is_none_or(|id| handle.window_id().as_u64() == id)
            && args.window_title.as_deref().is_none_or(|title| {
                handle
                    .update(cx, |_, window, _| window.window_title() == title)
                    .unwrap_or(false)
            })
    });
    let found = handle.and_then(|handle| {
        handle
            .update(cx, |_, window, cx| {
                let nodes = args.filter.as_ref().map(|filter| {
                    window.draw_for_inspection(true, cx);
                    matching_nodes(logical_tree(window).as_ref(), filter)
                });
                (window_info(window), nodes)
            })
            .ok()
    });
    let met = match &found {
        None => false,
        Some((_, None)) => true,
        Some((_, Some(nodes))) => !nodes.is_empty(),
    };
    // Empty content asks the protocol to check again.
    Ok(if met == args.gone {
        Vec::new()
    } else if let Some((window, nodes)) = found {
        text(json!({"window": window, "nodes": nodes}))
    } else {
        text(json!({"window": null}))
    })
}

fn player_state(_: Empty, cx: &mut App) -> ToolResult {
    mcp_state::snapshot(cx).map(text)
}

fn app_log(args: LogQuery, _: &mut App) -> ToolResult {
    let limit = args.limit.unwrap_or(50);
    if !(1..=500).contains(&limit) {
        return Err("Request between 1 and 500 records".into());
    }
    let records = logging::recent(args.minimum.into(), limit.into());
    Ok(text(json!({"records": records})))
}

impl Event {
    fn dispatch(self, window: &mut Window, cx: &mut App, locator: &Locator) -> Result<(), String> {
        match self {
            Self::Accessible {
                node_id,
                action,
                value,
            } => {
                let target_node = NodeId(
                    node_id
                        .parse()
                        .map_err(|_| "Invalid accessibility node ID")?,
                );
                let action = (0..=u8::MAX)
                    .map_while(Action::n)
                    .find(|candidate| format!("{candidate:?}") == action)
                    .ok_or("Unknown accessibility action")?;
                let data = value.map(|value| match value {
                    AccessibleValue::Text(text) => ActionData::Value(text.into_boxed_str()),
                    AccessibleValue::Number(number) => ActionData::NumericValue(number),
                });
                if !window.perform_accessible_action(
                    ActionRequest {
                        action,
                        target_node,
                        target_tree: TreeId::ROOT,
                        data,
                    },
                    cx,
                ) {
                    return Err("The current node is unavailable or does not support that action. Inspect the window again.".into());
                }
            }
            Self::Move { at } => {
                let at = locator.point(&at)?;
                move_pointer(window, cx, at, None, Modifiers::default());
            }
            Self::Click {
                at,
                button,
                modifiers,
                double,
                hold_ms,
            } => {
                if hold_ms > 10_000 || (double && hold_ms != 0) {
                    return Err("Use either a double click or a hold of up to 10 seconds".into());
                }
                let button = button.into();
                let at = locator.point(&at)?;
                move_pointer(window, cx, at, None, modifiers);
                for click_count in 1..=if double { 2 } else { 1 } {
                    let position = at;
                    window.dispatch_event(
                        PlatformInput::MouseDown(MouseDownEvent {
                            button,
                            position,
                            modifiers,
                            click_count,
                            first_mouse: false,
                        }),
                        cx,
                    );
                    let release = MouseUpEvent {
                        button,
                        position,
                        modifiers,
                        click_count,
                    };
                    if hold_ms == 0 {
                        window.dispatch_event(PlatformInput::MouseUp(release), cx);
                    } else {
                        let timer = cx
                            .background_executor()
                            .timer(Duration::from_millis(hold_ms.into()));
                        let target = window.window_handle();
                        cx.spawn(async move |cx| {
                            timer.await;
                            let _ = target.update(cx, |_, window, cx| {
                                super::with_clipboard(cx, |cx| {
                                    window.dispatch_event(PlatformInput::MouseUp(release), cx);
                                });
                            });
                        })
                        .detach();
                    }
                    if double && click_count == 1 {
                        window.draw_for_inspection(false, cx);
                    }
                }
            }
            Self::Drag {
                from,
                through,
                to,
                modifiers,
            } => {
                if through.len() > 100 {
                    return Err("A drag accepts at most 100 intermediate positions".into());
                }
                if cx.has_active_drag() {
                    return Err("Finish the current drag first".into());
                }
                let from = locator.point(&from)?;
                let through = through
                    .iter()
                    .map(|at| locator.point(at))
                    .collect::<Result<Vec<_>, _>>()?;
                let to = locator.point(&to)?;
                let button = MouseButton::Left;
                move_pointer(window, cx, from, None, modifiers);
                window.dispatch_event(
                    PlatformInput::MouseDown(MouseDownEvent {
                        button,
                        position: from,
                        modifiers,
                        click_count: 1,
                        first_mouse: false,
                    }),
                    cx,
                );
                for at in through.into_iter().chain([to, to]) {
                    move_pointer(window, cx, at, Some(button), modifiers);
                    window.draw_for_inspection(false, cx);
                }
                window.dispatch_event(
                    PlatformInput::MouseUp(MouseUpEvent {
                        button,
                        position: to,
                        modifiers,
                        click_count: 1,
                    }),
                    cx,
                );
            }
            Self::Scroll {
                at,
                delta,
                modifiers,
            } => {
                window.dispatch_event(
                    PlatformInput::Scroll(ScrollEvent {
                        position: locator.point(&at)?,
                        delta: ScrollDelta::Pixels(delta.point()),
                        modifiers,
                        ..Default::default()
                    }),
                    cx,
                );
            }
            Self::Key { key } => {
                let key = Keystroke::parse_with_os(&key, cx.platform_info().os)
                    .map_err(|error| error.to_string())?;
                window.dispatch_keystroke(key.clone(), cx);
                window.dispatch_event(PlatformInput::KeyUp(KeyUpEvent { keystroke: key }), cx);
            }
            Self::Text { text } => {
                if !window.insert_input_text(&text, cx) {
                    return Err("Focus an editable input before inserting text".into());
                }
            }
            Self::DropFiles { at, paths } => {
                if cx.has_active_drag() {
                    return Err("Finish the current drag first".into());
                }
                if paths.is_empty() || paths.iter().any(|path| !path.is_absolute()) {
                    return Err("Supply absolute paths for at least one file".into());
                }
                let position = locator.point(&at)?;
                for event in [
                    FileDropEvent::Entered {
                        position,
                        paths: ExternalPaths(paths.into_iter().collect()),
                    },
                    FileDropEvent::Submit { position },
                    FileDropEvent::Ended,
                ] {
                    window.dispatch_event(PlatformInput::FileDrop(event), cx);
                }
            }
        }
        Ok(())
    }
}

fn move_pointer(
    window: &mut Window,
    cx: &mut App,
    at: Point<Pixels>,
    pressed_button: Option<MouseButton>,
    modifiers: Modifiers,
) {
    window.dispatch_event(
        PlatformInput::MouseMove(MouseMoveEvent {
            position: at,
            pressed_button,
            modifiers,
        }),
        cx,
    );
}

fn ui_window(args: WindowCommand, cx: &mut App) -> ToolResult {
    with_window(args.window_id, cx, |window, cx| {
        match args.operation {
            WindowOperation::Activate => window.activate_window(),
            WindowOperation::Minimize => window.minimize_window(),
            WindowOperation::ToggleMaximize => window.zoom_window(),
            WindowOperation::ToggleFullscreen => window.toggle_fullscreen(),
            WindowOperation::Resize { width, height } => {
                if !(1..=8192).contains(&width) || !(1..=8192).contains(&height) {
                    return Err(
                        "Window dimensions must be between 1 and 8192 logical pixels".into(),
                    );
                }
                window.resize(size(px(f32::from(width)), px(f32::from(height))));
            }
            WindowOperation::Close => {
                if !window.request_close(cx) {
                    return Err("Window declined the close request".into());
                }
            }
        }
        Ok(text(json!({"dispatched": true})))
    })
}

fn shortcut_actions(args: mcp_shortcuts::Catalog, cx: &mut App) -> ToolResult {
    mcp_shortcuts::catalog(args, cx).map(text)
}

fn shortcut_invoke(args: mcp_shortcuts::Invocation, cx: &mut App) -> ToolResult {
    mcp_shortcuts::invoke(args, cx).map(text)
}

fn shortcut_capture(args: mcp_shortcuts::Capture, cx: &mut App) -> ToolResult {
    mcp_shortcuts::capture(args, cx).map(text)
}

#[derive(Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum ClipboardOperation {
    Read,
    Write { text: String },
}

fn ui_clipboard(args: ClipboardOperation, cx: &mut App) -> ToolResult {
    match args {
        ClipboardOperation::Read => {
            let clipboard = cx.read_from_clipboard().and_then(|item| item.text());
            Ok(text(json!({"text": clipboard})))
        }
        ClipboardOperation::Write { text: value } => {
            cx.write_to_clipboard(ClipboardItem::new_string(value));
            Ok(text(json!({"written": true})))
        }
    }
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct SettingsQuery {
    /// JSON pointer to one part of the document, for example /vlc/endpoint.
    pointer: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct SettingsPatch {
    /// JSON merge patch over the settings document, for example
    /// {"serial": {"baud_rate": 115200}}.
    patch: Value,
}

fn settings_read(args: SettingsQuery, cx: &mut App) -> ToolResult {
    mcp_settings::read(args.pointer.as_deref(), cx).map(text)
}

fn settings_write(args: SettingsPatch, cx: &mut App) -> ToolResult {
    mcp_settings::write(args.patch, cx).map(text)
}
