# Plugins

RustyFunPlayer can run compatible MultiFunPlayer C# plugins through a bundled .NET helper. Tested workflows include shortcut actions, playback callbacks, media control and some companion panels.

## Install a plugin

1. Open the plugins folder: `~/.config/rustyfunplayer/Plugins` (beside `settings.json`; `--portable` uses the folder beside the executable). Create it if it is missing.
2. Copy the plugin's `.cs` file into it, together with any file of the same name that comes with it (for example `MyPlugin.xaml` for its panel).
3. RustyFunPlayer compiles and starts the plugin by itself. Editing a file recompiles it.

<div class="ui-tabs">
<div class="ui-tab" data-ui="mixer" data-label="Mixer">

The **Plugins** button in the top bar shows each plugin's state (**Compiling**, **Running** or its error) and a **Compile** button. A plugin with its own panel adds a **Plugins** page to the navigation.

![Plugins dialog](images/plugins.png)

</div>
<div class="ui-tab" data-ui="classic" data-label="Classic">

The **Plugins** button (plug icon) in the title bar shows each plugin's state (**Compiling**, **Running** or its error) and a **Compile** button. Plugin panels appear in the main window; collapse or expand them with their arrow.

![Plugins dialog (classic)](images/plugins-classic.png)

</div>
</div>

Actions a plugin registers appear in **Settings → Shortcut** like built-in actions; see [Shortcuts](settings/shortcuts.md).

## Which plugins work

The host can load the current `#:plugin` format and the older single-`PluginBase`-class format. Whether a plugin runs depends on the APIs, dependencies and panel features it uses. Support for WPF controls and callbacks is partial. Plugins that require Windows-only components such as the WindowsDesktop runtime are unsupported. The [compatibility matrix](https://github.com/FapLandPartyDev/RustyFunPlayer/blob/main/docs/PLUGIN-COMPATIBILITY.md) lists tested workflows and open gaps for individual plugins.

Plugins are code: only install plugins you trust. They run with your user's rights.

## Nix

The Nix package includes the plugin helper. To leave it out and shrink the install, set `programs.rustyfunplayer.withPluginHost = false;`. RustyFunPlayer still runs, but plugins then do not load.

## Problems

| Message | Fix |
| --- | --- |
| A compile error | The plugin's code does not build on Linux or targets another MultiFunPlayer version. Check the matrix or ask its author. |
| **Plugin helper exited** | The .NET helper crashed. Check the [log](settings/doctor.md); a plugin may need a Windows-only part. |
| **More than one plugin registered** an action | Two plugins use the same action name. Remove one. |
| **Cannot watch plugins** | The folder cannot be read; check its permissions. |
