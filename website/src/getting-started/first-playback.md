# First playback

From a fresh install to a moving device, using mpv and a local video. Use the **Mixer / Classic** switch to match your layout (**Settings → Appearance → Style**; classic: **Settings → Interface**).

You need:

- **mpv**: the Nix package includes it. For the AppImage, install mpv from your distribution and check that `mpv --version` works in a terminal.
- A video and a funscript with the same name in the same folder:

  ```
  Movie.mp4
  Movie.funscript          → L0 (up/down stroke)
  Movie.twist.funscript    → R0 (twist), optional
  ```

## 1. Pick your device profile

Open **Settings → Device** and select the profile matching your device's firmware, for example `TCode-0.3` for an OSR2 or SR6. The profile lists the device's axes (L0 stroke, R0 twist, …) and which script file feeds each. See [Device](../settings/device.md).

## 2. Add an output, but do not connect yet

Choose how the device is connected: [Serial](../outputs/serial.md) (USB cable), [Network](../outputs/network.md) (Wi-Fi TCode), [Intiface](../outputs/intiface.md) (toys through Intiface Central) or [The Handy](../outputs/handy.md).

<div class="ui-tabs">
<div class="ui-tab" data-ui="mixer" data-label="Mixer">

Open the **Outputs** page, click **Add output**, pick the kind and fill in its target, such as the serial port.

![Outputs page](../images/outputs-page.png)

</div>
<div class="ui-tab" data-ui="classic" data-label="Classic">

Click **+** right of the output tabs at the bottom, pick the kind and fill in its target, such as the serial port.

![Classic serial output, not connected](../images/output-settings-serial-classic.png)

</div>
</div>

## 3. Set safe limits

Limit each axis to the travel your device and body allow. Limits apply live. See [Axes and motion](../axes.md#limits).

<div class="ui-tabs">
<div class="ui-tab" data-ui="mixer" data-label="Mixer">

On the **Mixer** page, pick your new output in **Limits of** (right of **Limits**), then drag each strip's two fader handles.

</div>
<div class="ui-tab" data-ui="classic" data-label="Classic">

On your new output tab, drag the two handles of each axis under **Output range**.

</div>
</div>

## 4. Connect the output

> **Intiface toys:** first start the server in Intiface Central and put your toy in pairing mode. After connecting, wait for the toy under **Connected devices** (the output scans on connect), then map `L0` to its actuator. See [Intiface](../outputs/intiface.md#connect). Otherwise the output sends nothing.

<div class="ui-tabs">
<div class="ui-tab" data-ui="mixer" data-label="Mixer">

Turn on the switch of the output's card. The top bar shows **1 output active**.

</div>
<div class="ui-tab" data-ui="classic" data-label="Classic">

Click the play button at the left of the output toolbar. The tab shows **Connected**.

</div>
</div>

## 5. Start mpv and play

<div class="ui-tabs">
<div class="ui-tab" data-ui="mixer" data-label="Mixer">

1. Open the **Source** page. If there is no **MPV** tile, click **Add source → MPV**.
2. Double-click the **MPV** tile. mpv opens and RustyFunPlayer connects to it.
3. Drop `Movie.mp4` into the mpv window. mpv opens paused: press **Space** to play.

![Source page](../images/sources-page.png)

</div>
<div class="ui-tab" data-ui="classic" data-label="Classic">

1. If there is no **MPV** tab at the top, click **+** right of the source tabs and tick **MPV**.
2. Select the **MPV** tab and click the play button below the tabs. mpv opens and the tab shows **Connected**.
3. Drop `Movie.mp4` into the mpv window. mpv opens paused: press **Space** to play.

![Classic source tabs](../images/sources-page-classic.png)

</div>
</div>

The script name appears on each axis and the heatmap fills in. The device now follows the video.

Using another player? See [Sources](../sources/index.md), for example [VLC](../sources/desktop-players.md#vlc). Scripts in another folder are found through [script libraries](../scripts.md#local-libraries).

## Stop

<div class="ui-tabs">
<div class="ui-tab" data-ui="mixer" data-label="Mixer">

**Stop** in the top bar pauses playback and disconnects every output. **Resume** reconnects the outputs and resumes playback if it was playing.

</div>
<div class="ui-tab" data-ui="classic" data-label="Classic">

Pause in mpv and disconnect the output with its toolbar button. For a one-click **Stop all axes**, turn on the tray icon in **Settings → Interface**.

</div>
</div>
