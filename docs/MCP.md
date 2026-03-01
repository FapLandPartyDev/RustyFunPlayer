# Control RustyFunPlayer through MCP

On Linux, RustyFunPlayer enables MCP by default. Start the desktop app, then configure your MCP client to run the stdio bridge:

```json
{
  "mcpServers": {
    "rustyfunplayer": {
      "command": "rustyfunplayer",
      "args": ["--mcp"]
    }
  }
}
```

Use the executable's absolute path if your client has a different `PATH`. Add `--portable` to the bridge arguments if the desktop app uses portable mode. Run the client under the same Linux user and with the same profile and XDG environment. The first app instance for each profile owns its socket. The bridge attaches to the running desktop and keeps its log messages on stderr.

Turn control on or off in **Settings > General > Enable MCP**. Turning it off disconnects current clients and blocks new connections. For NixOS and Home Manager, set `programs.rustyfunplayer.settings.mcp_enabled = false;` to start with MCP off. Managed profiles load this value at startup. Changes made in Settings last for the current session when a managed profile is active.

The service listens on a private Unix socket and accepts connections from the same Linux user. A connected client can operate the application with the same effect as a local user, including selecting files, changing output and motion settings, copying and pasting app data, and interacting with installed plugins. Connect clients you trust with that level of access.

## Tools

| Tool | Use |
| --- | --- |
| `ui_list_windows` | Find the player, Settings and application dialogs. |
| `ui_inspect` | Read a live accessibility tree, or only the nodes that match a `filter`. Set `screenshot: true` for a PNG of the app window, including custom plots, timelines and plugin controls. |
| `ui_input` | Act on a node or send pointer moves, clicks, drags, scrolling, keystrokes, text and file drops. |
| `ui_wait` | Wait up to 30 seconds for a window or matching nodes to appear, or with `gone: true` to disappear. |
| `ui_clipboard` | Read or write the isolated MCP clipboard for app imports, exports and paste. |
| `ui_window` | Activate, minimize, maximize, resize, toggle fullscreen or close an app window. |
| `player_state` | Read the media source, playback clock, axis values and scripts, output connections and recently reported errors. |
| `app_log` | Read recent Info, Warn and Error records of this session, including errors that a snackbar showed only briefly. |
| `shortcut_actions` | Discover the shared native, output and active plugin action catalog. |
| `shortcut_invoke` | Queue an action with the value and gesture expected by the shortcut runner. |
| `shortcut_capture` | Supply a native input identifier while the Shortcut editor is capturing. |
| `settings_read` | Read the settings document the app saves, or one part of it by JSON pointer. |
| `settings_write` | Change general, source and output settings with a JSON merge patch and apply them to the running app. |

Run `ui_list_windows`, then call `ui_inspect` with the chosen `window_id`. An accessibility node reports its `accesskit_id` and supported actions under `aria.on_action`. For example, `ui_input` accepts `{"window_id": 4294967297, "event": {"type": "accessible", "node_id": "123", "action": "Click"}}`. Substitute the IDs from your inspection. Use a new inspection after navigating or changing controls.

A `filter` matches text in a node's label, description, value, placeholder, tooltip or element ID, ignoring case. Add `exact: true` to match the whole text, `role` to match an accessibility role such as `Button`, and `enabled: true` to skip disabled nodes. For example, `ui_wait` with `{"window_id": 4294967297, "filter": {"text": "Pause", "exact": true, "role": "Button"}}` returns once playback starts. Use `window_title` instead of `window_id` to wait for a window that is not open yet.

Node bounds and pointer positions are logical pixels. A pointer position is either `{"x": 10, "y": 20}` or `{"node_id": "123"}`, which targets the center of that node. Add `"offset": {"x": 4, "y": 4}` to target a point measured from the node's top-left corner instead. Use a node target for a control that offers only `Focus`, such as a popover trigger. To use a point from a screenshot, divide its coordinates by the window's `scale_factor`.

To answer a file or folder picker, include `picker_paths` in the input call that opens it. Supply absolute paths, or an empty array to cancel. This uses the app's regular selection callback. OS dialogs and separate programs such as external media players are outside the application window tools. Use RustyFunPlayer's source and playback controls to operate supported players.

Shortcut invocations share the desktop action queue. Use `ui_wait` or `player_state` after a queued invocation to confirm its effect. Use the shortcut editor for action configuration and stored credentials. Shortcut capture expects the native identifier from a binding. For example, a single F8 key uses the XKB keysym `65477`.

## Change settings

`settings_read` returns the same JSON document the app saves to `settings.json`, built from the live window. Pass `pointer`, such as `/serial` or `/source_instances`, to read one part. Without a pointer, the result also lists the top-level settings that `settings_write` accepts in `writable`.

`settings_write` takes an [RFC 7386](https://www.rfc-editor.org/rfc/rfc7386) JSON merge patch over that document. Objects merge, other values replace, and `null` removes a member. For example, `{"patch": {"serial": {"baud_rate": 9600}}}` changes the primary serial output, and `{"patch": {"network_instances": {"udp": {"1": {"visible": true, "port": 8124}}}}}` adds a second UDP output. Setting `visible` lists or removes a source or output. Patching an instance with `null` removes it. The app applies each change the way its own controls would:

- General: logging, language, regional format, orientation, always on top, window resizing, background frame rate, error display, per-integration device ranges and update checks.
- Sources: OFS, FapLand, IVE, VLC, MPC-HC, Whirligig, DeoVR, HereSphere, Emby, Jellyfin and Plex, with their added instances. A source must be disconnected while it changes.
- Outputs: serial, UDP, TCP, WebSocket, named pipe, file recording and Intiface, with their added instances. A changed output is rebuilt from its new settings and must be disconnected. A removed output disconnects first and, like one removed in the window, returns to its default settings.

A write that changes another setting, includes an invalid value or endpoint, changes or removes a connected source, or changes a connected output, changes nothing and returns an error. Otherwise the result lists the changed top-level settings in `changed`. `not_applied` lists JSON pointers where the running app kept or normalized a different value than requested. `errors` lists errors the app reported during the write. Passwords, API keys and connection keys stay in the system credential store, so enter them through the application controls. Changes are saved with the other settings when the app closes. When a managed profile is active, they last for the current session.

## Extending coverage

GPUI widgets inherit pointer and keyboard control automatically, including plugin-provided widgets. Give interactive widgets meaningful accessibility labels and actions so clients can operate them without a screenshot. Use GPUI's path prompt for path selection.

New shortcut actions enter the MCP catalog through the existing shortcut registries. Add a dedicated tool only when it improves discovery or supports a purpose-built operation. Register its typed arguments, description and implementation together in [the tool registry](../crates/rfp-ui/src/mcp/tools.rs). The argument type generates the MCP input schema. [MCP tools specification](https://modelcontextprotocol.io/specification/2025-11-25/server/tools)
