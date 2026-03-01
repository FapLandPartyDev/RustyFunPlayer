//! MCP access to the same action catalog, runner and capture state as the shortcut editor.

use gpui::{App, Entity, Global, WeakEntity};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};

use super::{
    ActionBinding, CapturedGesture, InputKind, Instant, ScheduledAction, ScheduledShortcut,
    ShortcutGesture, ShortcutGestureKind, Shortcuts, native, shortcut_key_label,
};

struct ShortcutEntity(WeakEntity<Shortcuts>);
impl Global for ShortcutEntity {}

pub(in crate::app) fn register(shortcuts: &Entity<Shortcuts>, cx: &mut App) {
    cx.set_global(ShortcutEntity(shortcuts.downgrade()));
}

fn entity(cx: &App) -> Result<Entity<Shortcuts>, String> {
    cx.try_global::<ShortcutEntity>()
        .and_then(|shortcuts| shortcuts.0.upgrade())
        .ok_or_else(|| "RustyFunPlayer shortcut runner is unavailable".into())
}

#[derive(Clone, Copy, Default, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum GestureKind {
    #[default]
    Empty,
    Toggle,
    Axis,
}

impl From<GestureKind> for ShortcutGestureKind {
    fn from(value: GestureKind) -> Self {
        match value {
            GestureKind::Empty => Self::Empty,
            GestureKind::Toggle => Self::Toggle,
            GestureKind::Axis => Self::Axis,
        }
    }
}

#[derive(Default, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Gesture {
    #[default]
    Empty,
    Toggle {
        state: bool,
        #[serde(default)]
        is_initial_state: bool,
    },
    Axis {
        value_or_delta: f64,
        elapsed_seconds: f64,
        is_absolute: bool,
    },
}

impl Gesture {
    fn into_shortcut(self) -> Result<ShortcutGesture, String> {
        Ok(match self {
            Self::Empty => ShortcutGesture::Empty,
            Self::Toggle {
                state,
                is_initial_state,
            } => ShortcutGesture::Toggle {
                state,
                is_initial_state,
            },
            Self::Axis {
                value_or_delta,
                elapsed_seconds,
                is_absolute,
            } => {
                let range = if is_absolute { 0.0..=1.0 } else { -1.0..=1.0 };
                if !range.contains(&value_or_delta)
                    || !elapsed_seconds.is_finite()
                    || elapsed_seconds < 0.0
                {
                    return Err(
                        "Supply a normalized axis value or delta and a nonnegative elapsed time"
                            .into(),
                    );
                }
                ShortcutGesture::axis(value_or_delta, elapsed_seconds, is_absolute)
            }
        })
    }
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Catalog {
    #[serde(default)]
    pub gesture: GestureKind,
    /// Case-insensitive substring of the action name.
    pub filter: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Invocation {
    name: String,
    /// Shortcut value in the native profile format. Numeric values are listed by shortcut_actions.
    value: Option<Value>,
    #[serde(default)]
    gesture: Gesture,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Capture {
    input_kind: InputKind,
    /// Native input identifier, for example the keyboard keysym 65477 for F8.
    name: String,
    #[serde(default)]
    axis: bool,
}

pub(crate) fn catalog(args: Catalog, cx: &App) -> Result<Value, String> {
    let shortcuts = entity(cx)?;
    let state = shortcuts.read(cx);
    let kind = args.gesture.into();
    let actions = state.full_catalog(state.plugin_actions(kind, cx));
    let filter = args.filter.unwrap_or_default().to_lowercase();
    let actions: Vec<_> = actions
        .values()
        .filter(|info| info.accepts(kind) && info.name.to_lowercase().contains(&filter))
        .map(|info| {
            let name = &info.name;
            let setting = info.setting.as_ref().map(|setting| {
                json!({
                    "label": setting.label,
                    "description": setting.description,
                    "default": setting.default_value,
                    "minimum": setting.minimum,
                    "maximum": setting.maximum,
                    "step": setting.interval,
                    "format": setting.format,
                })
            });
            json!({"name": name, "numeric_setting": setting, "editor_only": shortcut_key_label(name).is_some()})
        })
        .collect();
    Ok(json!({"actions": actions}))
}

pub(crate) fn invoke(args: Invocation, cx: &App) -> Result<Value, String> {
    if shortcut_key_label(&args.name).is_some() {
        return Err("Change this credential through its settings control".into());
    }
    let gesture = args.gesture.into_shortcut()?;
    let kind = gesture.kind();
    let binding = ActionBinding {
        name: args.name,
        value: args
            .value
            .map(serde_json::from_value)
            .transpose()
            .map_err(|err| err.to_string())?,
        enabled: true,
    };
    if !binding.valid() {
        return Err("Value is incompatible with this shortcut action".into());
    }
    let shortcuts = entity(cx)?;
    let state = shortcuts.read(cx);
    let action = ScheduledAction::new(binding, &state.output_connections, gesture);
    let binding = &action.binding;
    let native = native::catalog()
        .get(binding.name.as_str())
        .is_some_and(|(_, info)| info.accepts(kind) && binding.compatible_with_native());
    let plugin = state
        .plugin_actions(kind, cx)
        .contains_key(binding.name.as_str());
    if action.output.is_none() && !native && !plugin {
        return Err("No shortcut action accepts this name, value and gesture".into());
    }
    state
        .dispatch
        .send(ScheduledShortcut {
            actions: vec![action],
            gesture,
            scheduled: Default::default(),
        })
        .map_err(|_| "Shortcut action runner stopped")?;
    Ok(json!({"queued": true}))
}

pub(crate) fn capture(args: Capture, cx: &mut App) -> Result<Value, String> {
    if args.name.trim().is_empty() || (args.axis && args.input_kind.is_keyboard()) {
        return Err("Invalid shortcut input identifier or gesture type".into());
    }
    entity(cx)?.update(cx, |shortcuts, cx| {
        let now = Instant::now();
        let Some(capture) = shortcuts
            .capture
            .as_mut()
            .filter(|capture| capture.window.contains(&now))
        else {
            return Err("Start capturing in Settings > Shortcut first".into());
        };
        let recorded = capture.record_gesture(
            CapturedGesture {
                name: args.name,
                input_kind: args.input_kind,
                axis: args.axis,
            },
            now,
        );
        if recorded {
            cx.notify();
        }
        Ok(json!({"recorded": recorded}))
    })
}
