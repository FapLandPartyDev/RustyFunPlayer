# General

<div class="ui-tabs">
<div class="ui-tab" data-ui="mixer" data-label="Mixer">

![General settings](../images/settings-general.png)

</div>
<div class="ui-tab" data-ui="classic" data-label="Classic">

![General settings (classic)](../images/settings-general-classic.png)

</div>
</div>

The **Nix key** column is the name under `programs.rustyfunplayer.settings` (and in `settings.json`).

## Language

| Setting | What it does | Nix key |
| --- | --- | --- |
| **Language** | Interface language. **System** follows your desktop. Some text changes after a restart. | `language` = `"system"`, `"en"`, `"zh-Hans"` |
| **Regional format** | How numbers, dates and times are written. | `regional_format` = `"system"` or a locale such as `"fr-FR"` |

## Window

| Setting | What it does | Nix key |
| --- | --- | --- |
| **Always on top** | Keep the main window above others. | `always_on_top` |
| **Limit background FPS** | Draw at 30 FPS while unfocused to save power; devices are not affected ([why](../faq.md#the-window-only-updates-at-30-fps-when-it-is-not-focused)). On by default. | `throttle_background_fps` |
| **Allow window resize** | Let the main window be resized. | `allow_window_resize` |
| **Remember window location** | Restore the last position at startup. | `window_location.remember` |
| **App orientation** | Vertical or horizontal layout. | `orientation` = `"vertical"`, `"horizontal"` |

On Wayland compositors such as Hyprland, the compositor controls placement, stacking and resizing. These settings then show **Compositor**; use a window rule instead. See [Troubleshooting](../troubleshooting.md#window-placement-on-wayland).

## Diagnostics

| Setting | What it does | Nix key |
| --- | --- | --- |
| **Show errors as** | Snackbar, dialog or nothing. | `error_display` = `"snackbar"`, `"dialog"`, `"none"` |
| **Log level** | Trace, Debug, Info, Warn, Error, Fatal. Raise to Debug before reproducing a problem. | `logging.level` |
| **Enable UI logging** | Log interface events. | `logging.ui` |
| **Enable JSON logging** | Log raw JSON messages of sources. | `logging.json` |

## Updates

AppImage only; the Nix package never updates itself.

| Setting | What it does | Nix key |
| --- | --- | --- |
| **Check for updates at startup** | Contact GitHub at startup to check for new releases. On by default. | `updates.check_on_startup` |
| **Update channel** | Stable or Pre-release. | `updates.channel` = `"stable"`, `"prerelease"` |

## Connections

| Setting | What it does | Nix key |
| --- | --- | --- |
| **Per integration device range** | Save output limits and the motion each axis plays without a script (such as **No motion** or **Random**) per source or game, and restore them when it connects. | `per_integration_device_range` |
| **Enable MCP** | Let MCP clients control the app. See [MCP](#mcp). | `mcp_enabled` |

## MCP

RustyFunPlayer can be controlled by MCP clients (AI assistants, automation). Configure the client to run:

```json
{ "mcpServers": { "rustyfunplayer": { "command": "rustyfunplayer", "args": ["--mcp"] } } }
```

The bridge attaches to the running app over a private socket, only for your own user. A client can do everything you can in the app; connect only clients you trust.
