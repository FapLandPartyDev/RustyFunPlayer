# Axes and motion

Each axis (L0 stroke, R0 twist, V0 vibrate, …) has its own script, limits and motion settings.

## Limits

Limits set the lowest and highest position the device may reach on each axis. The script is scaled into that band.

<div class="ui-tabs">
<div class="ui-tab" data-ui="mixer" data-label="Mixer">

On the **Mixer** page each axis is a channel strip. Drag the two fader handles.

- Drag the band to move it, **wheel** to move, **Shift+wheel** to resize.
- **Limits of** (dropdown right of **Limits**) picks one output or **All outputs**.
- The icons under each strip toggle **Send to outputs** and **Invert script**.

</div>
<div class="ui-tab" data-ui="classic" data-label="Classic">

Select an output tab and drag the two handles of each axis under **Output range**. Limits are always per output.

- Click an axis badge (L0, R0, …) to turn that axis on or off for this output.
- **Invert** is the second button in the axis toolbar.

</div>
</div>

> **Safety:** Set limits before your first playback with a new device or script.

## Axis settings

<div class="ui-tabs">
<div class="ui-tab" data-ui="mixer" data-label="Mixer">

Click **Axis settings** (third icon under a strip). A side sheet opens with a preview of the next seconds, **Invert**, **Lock script**, the **Advanced** list and the script's offset and scale.

![Axis settings](images/axis-settings.png)

</div>
<div class="ui-tab" data-ui="classic" data-label="Classic">

Select the axis tab (L0 … R2). The toolbar below has, left to right: script menu, invert, bypass, link, motion provider, smart limit, speed limit, interpolation, auto-home. Each opens a popover. The chevron at the right shows the script file, offset and scale.

![Axis settings (classic)](images/axis-settings-classic.png)

</div>
</div>

| Setting | What it does |
| --- | --- |
| **Script** offset, scale | Shift the script in time, scale its amplitude. Double-click scale to reset to 100 %. |
| **Speed limit** | Cap how fast the axis may move, in units/s (1 unit = 0 % to 100 %). |
| **Smart limit** | Limit this axis's range or speed depending on another axis, e.g. less twist when stroke is deep. Edit the curve: *When input axis is at X, limit range to ±Y*. |
| **Interpolation** | How points are joined: Linear, Pchip, Makima, Step, Smooth (PCHIP), Smooth (Makima). |
| **Auto-home** | After a delay without script, move the axis to a target value over a duration. **Auto-home inside script** also homes in long script gaps. |
| **Link to axis** | Play another axis's script on this one. **Priority** makes the link win over auto-loaded scripts. |
| **Bypass** | Ignore the script, the motion provider or the transition for this axis. **Bypass all** / **Disable all** act on every axis. |

## Motion providers

Generate motion when there is no script, or fill gaps.

| Provider | Motion |
| --- | --- |
| **Pattern** | Triangle, Sine, DoubleBounce, SharpBounce, Saw or Square at a set speed. |
| **Random** | Smooth noise; tune **Octaves**, **Persistence**, **Lacunarity**. |
| **Custom Curve** | Draw points; **Loop** and **Sync on end**. |
| **Looping Script** | Loop a chosen funscript. |

Common options:

- **Range**: which part of the axis the provider uses.
- **Update when…**: only when media is paused, the axis has no script, or another axis moves.
- **Fill script gaps**: run the provider in gaps longer than **Minimum gap**.
- **Blend values**: mix script and provider by a slider.
- **Match speed**: follow another axis's speed.

## Sync settings

**Sync** blends position changes over **Duration** after events such as seeking or loading a script, so the device eases into the new position. Events selected under **Ignored sync reasons** skip this blend.
