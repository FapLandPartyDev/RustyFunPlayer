# The interface

RustyFunPlayer has two layouts with the same features: the **Mixer** (default) and the **Classic** layout of the original MultiFunPlayer. Switch in **Settings → Appearance → Style** (classic: **Settings → Interface**).

Where the steps or screenshots differ, choose **Mixer** or **Classic**. The guide remembers your choice.

<div class="ui-tabs">
<div class="ui-tab" data-ui="mixer" data-label="Mixer">

![Mixer interface](../images/mixer-overview.png)

| Area | What it does |
| --- | --- |
| Top bar | Current source and **Connect**, number of active outputs, **Stop** / **Resume**, Plugins, Settings, **Information** (?) with links to this documentation and the repository. |
| Media header | Play/pause, media name, **Offset**, then icons: open media location, script repositories, path modifiers, map path to file, auto-skip, media loop (AB), sync settings, media file. |
| Heatmap | Script intensity over time. Right-click for options. |
| **Mixer** page | One strip per axis: script menu (dropdown under the name), two-handle limit fader, position level, speed meter. The icons below toggle sending to outputs, invert and open **Axis settings**. |
| **Limits of** | Dropdown right of **Limits**: edit the limits of **All outputs** or of one output. |
| 3D view | The device moving with the axes (script motion before output limits). |
| **Source** page | Tiles for apps and games. Double-click launches, the pen edits, right-click for more. Drop a game folder to add a game. |
| **Outputs** page | One card per output. Switch to connect, expand to configure, drag by name to reorder. |

Fader keys: **Up/Down** move the upper limit, **Shift+Up/Down** the lower limit, **Page Up/Down** take larger steps. Mouse wheel moves the band, **Shift+wheel** resizes it.

</div>
<div class="ui-tab" data-ui="classic" data-label="Classic">

![Classic interface](../images/mixer-overview-classic.png)

From top to bottom:

| Area | What it does |
| --- | --- |
| Title bar | **Plugins**, **Settings** (gear), **Information** (?) with links to this documentation and the repository. |
| Source tabs | One tab per source with its status. **+** adds or removes sources (and renames the selected one); the gear sets scan delay and interval. |
| Source toolbar | Connect/disconnect (play button), auto-connect, and the chevron at the right for the source's settings. |
| Media toolbar | Open media location, script repositories, path modifiers, map path to file, auto-skip, media loop (AB), media and script name, play/pause, sync settings, and the **Media details** chevron. |
| Heatmap | Script intensity over time. Right-click for options. |
| Axis tabs | L0 … R2. The toolbar below: script menu, invert, bypass, link, motion provider, smart limit, speed limit, interpolation, auto-home; the chevron at the right opens file, offset and scale. |
| Axis values | Live bars per axis. |
| Output tabs | One tab per output. **+** adds one, **×** on a tab removes it. The toolbar connects; the panel below holds the settings and **Output range** limits. |

</div>
</div>

## Tray

Turn on **Tray icon** in **Settings → Appearance** (classic: **Settings → Interface**). Clicking it shows a popover with playback, axis values, outputs, **Stop all axes** and **Resume**. Your panel needs a StatusNotifierItem tray (Waybar tray module, KDE Plasma, GNOME AppIndicator extension).

## Information and documentation

The **?** button opens **Information**: version, **Documentation** (this guide), the port's GitHub repository, and a link to the original MultiFunPlayer's author.

<div class="ui-tabs">
<div class="ui-tab" data-ui="mixer" data-label="Mixer">

![Information dialog](../images/about.png)

</div>
<div class="ui-tab" data-ui="classic" data-label="Classic">

![Information dialog (classic)](../images/about-classic.png)

</div>
</div>
