# Desktop players

## mpv

<div class="ui-tabs">
<div class="ui-tab" data-ui="mixer" data-label="Mixer">

![mpv source settings](../images/source-settings-mpv.png)

</div>
<div class="ui-tab" data-ui="classic" data-label="Classic">

![mpv source settings (classic)](../images/source-settings-mpv-classic.png)

</div>
</div>

RustyFunPlayer starts and controls its own mpv through mpv's IPC socket. The Nix package ships mpv; elsewhere `mpv` must be on `PATH`.

1. Add **mpv** as a source.
2. Launch it (double-click the tile in the Mixer layout, or connect its tab in the Classic layout). mpv opens; drop a video into it and press **Space** (mpv starts paused).

| Setting | What it does |
| --- | --- |
| **Auto-start** | Launch mpv when you connect and its IPC socket does not answer. |
| **Executable** | Path to a specific `mpv` binary. |
| **Arguments** | Extra mpv command-line arguments. |
| **IPC endpoint** | Socket path. To use an mpv you start yourself, run it with `--input-ipc-server=<path>` and enter the same path. `~/` is allowed. |

## VLC

VLC is followed through its web interface.

<div class="ui-tabs">
<div class="ui-tab" data-ui="mixer" data-label="Mixer">

![VLC source settings](../images/source-settings-vlc.png)

</div>
<div class="ui-tab" data-ui="classic" data-label="Classic">

![VLC source settings (classic)](../images/source-settings-vlc-classic.png)

</div>
</div>

<div class="ui-tabs">
<div class="ui-tab" data-ui="mixer" data-label="Mixer">

1. Add **VLC**. Keep the address `127.0.0.1:8080` and enter a **Password** of your choice in the tile's settings (pen).
2. Click **Launch**. RustyFunPlayer starts VLC (`vlc` on `PATH` or the VLC Flatpak) with its web interface on that port and password, and connects.

If VLC is not found, the tile shows **Connect**. To use a VLC you start yourself, enable its web interface as in the Classic steps, enter the same address and password in the tile, then click **Launch** or **Connect**, whichever it shows.

</div>
<div class="ui-tab" data-ui="classic" data-label="Classic">

1. In VLC, open **Tools → Preferences**, show **All** settings, enable **Interface → Main interfaces → Web**, and set a password under **Main interfaces → Lua**. Restart VLC.
2. Add **VLC**, open its settings (chevron), keep `127.0.0.1:8080` and enter the same **Password**.
3. Click the play button to connect.

</div>
</div>

The password is saved in your desktop's Secret Service (GNOME Keyring, KeePassXC, …). Without one, enter it once per session. When RustyFunPlayer starts VLC using **Launch**, it passes the password on the command line, where other local users may be able to read it. On shared computers, configure VLC in its own preferences as shown in the Classic steps and start it before connecting RustyFunPlayer.

> **Port clash:** VLC and FapLand both default to port 8080. If you use both, move one of them.

## MPC-HC and MPC-BE

1. In MPC, open **Options → Player → Web Interface** and enable **Listen on port** (default `13579`).
2. Add **MPC-HC**, keep or change `127.0.0.1:13579`, connect.

MPC runs on Windows only, so point the source at the Windows machine or a Wine instance. There is no default launch command.

## Internal player

Plays scripts without any video player, from a playlist.

1. Add **Internal**.
2. Drop `.funscript` files onto **Drop scripts here**, or use **Load additional scripts**.
3. Use the transport controls, **Loop** and **Shuffle**.

**Remove missing items** drops playlist entries whose files are gone.

## Web

<div class="ui-tabs">
<div class="ui-tab" data-ui="mixer" data-label="Mixer">

![Web source settings](../images/source-settings-web.png)

</div>
<div class="ui-tab" data-ui="classic" data-label="Classic">

![Web source settings (classic)](../images/source-settings-web-classic.png)

</div>
</div>

Plays HTML video in a dedicated Chromium window and follows the page's main video. Use it for sites such as [FapTap](../scripts.md#faptap).

| Setting | What it does |
| --- | --- |
| **Start page** | Page opened when the window starts. |
| **Browser** | Chromium executable. Empty uses the bundled or `PATH` Chromium. |
| **Private mode** | Fresh profile, nothing kept after closing. |

The source follows the largest visible video on the page.
