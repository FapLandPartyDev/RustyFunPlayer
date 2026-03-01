# Outputs

An **output** sends the motion to a device. Most DIY strokers (OSR2, SR6, SSR1) understand **TCode**, a simple text protocol of position commands per axis; the Serial and Network outputs speak it. You can run several outputs at once, for example a serial stroker and an Intiface vibrator.

<div class="ui-tabs">
<div class="ui-tab" data-ui="mixer" data-label="Mixer">

![Outputs page](../images/outputs-page.png)

</div>
<div class="ui-tab" data-ui="classic" data-label="Classic">

![Outputs page (classic)](../images/outputs-page-classic.png)

</div>
</div>

## Add and connect

<div class="ui-tabs">
<div class="ui-tab" data-ui="mixer" data-label="Mixer">

1. Open the **Outputs** page and click **Add output**.
2. Choose the kind (see table).
3. Expand the card and fill in its target.
4. [Set its limits](#limits-per-output) before the first connect.
5. Turn the card's switch on to connect.

Drag a card by its name to reorder. Right-click for more actions.

</div>
<div class="ui-tab" data-ui="classic" data-label="Classic">

1. Click **+** right of the output tabs (bottom of the window).
2. Choose the kind (see table). A tab appears.
3. Fill in its target in the panel below the toolbar. The chevron at the toolbar's right collapses or expands the panel.
4. [Set its limits](#limits-per-output) under **Output range** before the first connect.
5. Click the play button (first in the output toolbar) to connect. The button next to it toggles **Connect automatically**.

Remove an output with the **×** on its tab. Outputs can be reordered only in the Mixer layout.

</div>
</div>

Removing an output deletes its settings, including its limits.

**Connect** means the card's switch in the Mixer layout, or the play button in the output toolbar in the Classic layout.

| Output | Use for | Guide |
| --- | --- | --- |
| Serial | USB TCode devices: OSR2, SR6, SSR1, … | [Serial](serial.md) |
| UDP, TCP, WebSocket | Wi-Fi TCode devices | [Network](network.md) |
| Pipe | Programs that read TCode from a named pipe | [Network](network.md#pipe) |
| Buttplug.io | Toys through Intiface Central | [Intiface](intiface.md) |
| The Handy | The Handy over its cloud API | [The Handy](handy.md) |
| File | Recording the played motion as a script | [File recording](file.md) |

## Common settings

| Setting | What it does |
| --- | --- |
| **Update rate** | How often commands are sent (Hz). Higher is smoother but needs a faster link. |
| **Update type** | Fixed rate, or polled (send when the device is ready). |
| **Additional elapsed time** | Stretch each command's duration a little. Smooths stutter from jitter. |
| **Stop device on pause (DSTOP)** | Freeze every axis at once when playback pauses or stops or the output disconnects. |
| **Connect automatically** | Connect at startup. |

## Limits per output

Each output has its own axis limits. See [Axes and motion](../axes.md#limits).

<div class="ui-tabs">
<div class="ui-tab" data-ui="mixer" data-label="Mixer">

On the Mixer page, pick an output or **All outputs** in the **Limits of** dropdown right of **Limits**, then drag the faders. When outputs differ, **Match** copies one output's limits to all.

</div>
<div class="ui-tab" data-ui="classic" data-label="Classic">

Select the output tab and drag the handles under **Output range**, one slider per axis. Click an axis badge (L0, R0, …) to turn that axis on or off for this output.

</div>
</div>

With **Settings → General → Per integration device range**, limits are saved per source (for example per game) and restored when it connects.

## Stop everything

<div class="ui-tabs">
<div class="ui-tab" data-ui="mixer" data-label="Mixer">

**Stop** in the top bar pauses playback and disconnects every output. **Resume** reconnects the outputs and resumes playback if it was playing. The tray has the same actions.

</div>
<div class="ui-tab" data-ui="classic" data-label="Classic">

The classic window has no stop-all button. Turn on the tray icon (**Settings → Interface → Tray icon**); its popover has **Stop all axes** and **Resume**. Otherwise pause playback and disconnect each output with its toolbar button.

</div>
</div>
