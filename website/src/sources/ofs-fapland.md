# OpenFunscripter and FapLand

Both use the OpenFunscripter WebSocket API.

## OpenFunscripter (OFS)

<div class="ui-tabs">
<div class="ui-tab" data-ui="mixer" data-label="Mixer">

![OFS source settings](../images/source-settings-ofs.png)

</div>
<div class="ui-tab" data-ui="classic" data-label="Classic">

![OFS source settings (classic)](../images/source-settings-ofs-classic.png)

</div>
</div>

Lets you feel a script while you edit it.

1. In OFS, enable the WebSocket API server (default `ws://127.0.0.1:8080/ofs`).
2. Add **OFS**, keep the endpoint, connect.

RustyFunPlayer receives the scripts directly from OFS, including unsaved edits.

| Setting | What it does |
| --- | --- |
| **Force seek** | Apply every position change immediately. Useful when stepping through frames. Requires the axis **Sync when seek** option to be off. |

**Launch** finds `OpenFunscripter` on `PATH`, its menu entry, or the newest `OFS-*.AppImage` in `~/Applications`, `~/AppImages`, `~/.local/bin` or `~/Downloads`.

## FapLand

FapLand Party Edition serves the same API. When FapLand runs, it announces itself and RustyFunPlayer offers to connect.

1. Start FapLand.
2. Click **Connect** in the offer card, or add **FapLand** manually (default `ws://127.0.0.1:8080/ofs`).

FapLand and RustyFunPlayer then talk [ofs-ws-extended](https://github.com/FapLandPartyDev/funlink/blob/main/OFS-WS-EXTENDED.md): FapLand shows your connected devices and can adjust their travel ranges from inside the game. The source shows **Linked to FapLand** with its version.
