# IVE

[IVE](https://iveplay.io) syncs scripts to videos on many websites through a browser extension and the IVE Companion app. On its own, IVE plays one script on the stroke axis. With RustyFunPlayer in between, the video's scripts play on **every axis** with your own device settings. IVE's panels, library and Hub keep working.

## Set up

<div class="ui-tabs">
<div class="ui-tab" data-ui="mixer" data-label="Mixer">

![IVE source settings](../images/source-ive.png)

</div>
<div class="ui-tab" data-ui="classic" data-label="Classic">

![IVE source settings (classic)](../images/source-ive-classic.png)

</div>
</div>

1. Install the IVE Companion (`ive-companion` or the `io.iveplay.companion` Flatpak) and the IVE browser extension.
2. Connect your devices to RustyFunPlayer's [outputs](../outputs/index.md) and disconnect them in the Companion, so only RustyFunPlayer drives them.
3. Start the IVE Companion from your app menu; RustyFunPlayer does not start it by itself. In the Mixer layout, **Launch** on the IVE tile also starts it.
4. Open a video in the browser. When IVE is offered in a card, click **Connect**. (Or add the **IVE** source and connect it.)
5. Pick a script in IVE's panel.

RustyFunPlayer loads the picked script plus the other axis files of the same video (`.twist`, `.roll`, `.pitch`, …), even if you picked the twist file by mistake.

**Settings → Funlink → Relay IVE to play every axis** must be on (default).

## How it works

RustyFunPlayer's helper `rustyfunplayer-detect` sits between the extension and the Companion. On first run it moves the Companion from port `47269` to `47279` (restarting it if it runs), takes `47269` itself and passes every message through. It keeps relaying while RustyFunPlayer is closed, through a login autostart entry or the [detection service](../settings/funlink.md#detect-while-the-app-is-closed). Downloaded script sets are cached in `~/.cache/rustyfunplayer/ive`.

## Turn it off

Turn off **Relay IVE to play every axis**, or in Nix:

```nix
programs.rustyfunplayer.settings.ive.enabled = false;
```

The Companion is moved back to port `47269` and restarted, and the login entry is removed.

> **Uninstalling?** Turn the relay off first. If RustyFunPlayer is already gone, IVE's extension can no longer reach the Companion: set `wsPort` back to `47269` (or delete it) in the Companion's `config.json` (`~/.config/io.iveplay.companion/` or, for the Flatpak, `~/.var/app/io.iveplay.companion/config/io.iveplay.companion/`) and restart the Companion.
