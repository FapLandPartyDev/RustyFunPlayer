# Settings

Changes apply immediately and are saved automatically.

<div class="ui-tabs">
<div class="ui-tab" data-ui="mixer" data-label="Mixer">

Open Settings with the gear at the right of the top bar. The pages are listed on the left.

| Page | Contents |
| --- | --- |
| [General](general.md) | Language, window, diagnostics, updates, MCP. |
| [Appearance](interface.md) | Mixer or classic layout, tray icon, colors and font. |
| [Device](device.md) | Device profile: axes and script names. |
| [Input](shortcuts.md#input-page) | Mouse and gamepad tuning. |
| [Shortcut](shortcuts.md) | Keyboard, mouse, gamepad, TCode and Wayland global shortcuts. |
| [Funlink](funlink.md) | Which running apps, games and devices are offered for connection. |
| [Doctor](doctor.md) | System check with fixes. |
| What's New | Release notes of the running version. |

</div>
<div class="ui-tab" data-ui="classic" data-label="Classic">

Open Settings with the gear in the title bar, between **Plugins** and **?**. The pages are tabs along the top.

| Page | Contents |
| --- | --- |
| [General](general.md) | Language, window, diagnostics, updates, MCP. |
| [Interface](interface.md) | Mixer or classic layout, tray icon, mixer and tray colors. |
| [Device](device.md) | Device profile: axes and script names. |
| [Theme](interface.md#classic-theme) | Colors of the classic layout. |
| [Input](shortcuts.md#input-page) | Mouse and gamepad tuning. |
| [Shortcut](shortcuts.md) | Keyboard, mouse, gamepad, TCode and Wayland global shortcuts. |
| [Funlink](funlink.md) | Which running apps, games and devices are offered for connection. |
| [Doctor](doctor.md) | System check with fixes. |
| What's New | Release notes of the running version. |

</div>
</div>

## Where settings are stored

| File | Contents |
| --- | --- |
| `~/.config/rustyfunplayer/settings.json` | All settings. |
| `~/.config/rustyfunplayer/managed-settings.json` | Settings from Nix; see [NixOS and Home Manager](nix.md). |
| `~/.config/rustyfunplayer/theme.json` | Colors and font from Stylix or another tool. |
| `~/.local/state/rustyfunplayer/application.log` | Log file. |
| Desktop Secret Service | Passwords, API keys, Handy keys. Never in `settings.json`. |

Start with `--portable` to keep everything beside the executable instead.

When a Nix-managed profile is active, Settings shows **Nix-managed settings. Changes last for this session only.**

## Import a Windows profile

Put the Windows MultiFunPlayer 1.32.1 `MultiFunPlayer.config.json` in `~/.config/rustyfunplayer/` before the first start. It is imported when no `settings.json` exists; the original is kept. Device definitions and Serial, TCP, UDP, Pipe, WebSocket, File, The Handy and Buttplug settings carry over. Afterwards:

- Select the Linux serial port.
- Re-enter Handy credentials.
- Pick a Linux folder for File outputs.
- Check axis ranges before connecting.
