# Sources

A **source** tells RustyFunPlayer what is playing and where. RustyFunPlayer then loads the matching scripts and keeps them in sync with the source's clock. Only one source plays at a time.

## Add and connect

<div class="ui-tabs">
<div class="ui-tab" data-ui="mixer" data-label="Mixer">

![Source page](../images/sources-page.png)

1. Open the **Source** page.
2. Click **Add source** and pick the program. Use **Another …** to add a second instance of the same kind, for example a VLC on another computer.
3. Click the tile's pen to set its address or options.
4. Double-click the tile (**Launch**) to start the program and connect as soon as it answers, or connect to an already running program.

![Add source menu](../images/add-source-menu.png)

Right-click a tile to rename it, change its icon, toggle **Connect automatically** or remove it. Drag tiles to reorder them.

</div>
<div class="ui-tab" data-ui="classic" data-label="Classic">

![Classic source tabs](../images/sources-page-classic.png)

1. Click **+** right of the source tabs and tick the program. A tab appears.
2. Select its tab and open the chevron at the right of the toolbar below to set its address or options.
3. Click the play button (first in that toolbar) to connect. The button next to it toggles **Connect automatically**.

![Classic Media sources menu](../images/add-source-menu-classic.png)

To remove a source, untick it in the **+** menu. **Rename …** at the end of that menu renames the selected tab. The gear right of **+** sets scan delay and interval.

</div>
</div>

Running programs are often detected for you. A card then asks **Connect to follow its playback?** Click **Connect**, or tick **Connect next time without asking**. See [Funlink](../settings/funlink.md).

<div class="ui-tabs">
<div class="ui-tab" data-ui="mixer" data-label="Mixer">

![Connection offer card](../images/funlink-offer.png)

</div>
<div class="ui-tab" data-ui="classic" data-label="Classic">

![Connection offer card in the classic layout](../images/funlink-offer-classic.png)

</div>
</div>

## All sources

| Source | Kind | Default address | Guide |
| --- | --- | --- | --- |
| mpv | Video player | started by RustyFunPlayer | [Desktop players](desktop-players.md#mpv) |
| VLC | Video player | `127.0.0.1:8080` | [Desktop players](desktop-players.md#vlc) |
| MPC-HC / MPC-BE | Video player | `127.0.0.1:13579` | [Desktop players](desktop-players.md#mpc-hc-and-mpc-be) |
| Internal | Built-in player | – | [Desktop players](desktop-players.md#internal-player) |
| Web | Web browser | Chromium window | [Desktop players](desktop-players.md#web) |
| DeoVR | VR player | `127.0.0.1:23554` | [VR players](vr-players.md#deovr-and-heresphere) |
| HereSphere | VR player | `127.0.0.1:23554` | [VR players](vr-players.md#deovr-and-heresphere) |
| Whirligig | VR player | `127.0.0.1:2000` | [VR players](vr-players.md#whirligig) |
| OpenFunscripter | Script editor | `ws://127.0.0.1:8080/ofs` | [OFS and FapLand](ofs-fapland.md) |
| FapLand | Game | `ws://127.0.0.1:8080/ofs` | [OFS and FapLand](ofs-fapland.md) |
| Plex | Media server | `http://127.0.0.1:32400` | [Media servers](media-servers.md) |
| Jellyfin, Emby | Media server | `http://127.0.0.1:8096` | [Media servers](media-servers.md) |
| EDI | Game server | port `5000` | [EDI games](edi.md) |
| IVE | Browser sync | `ws://127.0.0.1:47278/ofs` | [IVE](ive.md) |
| Virtual serial / USB | Motion input | `$XDG_RUNTIME_DIR/rustyfunplayer/tcode` | [Inputs](inputs.md#virtual-serial-port) |
| TCode network | Motion input | UDP/TCP `8000` | [Inputs](inputs.md#tcode-network) |
| Intiface relay | Motion input | `12345` | [Inputs](inputs.md#intiface-relay) |

## Common source settings

| Setting | What it does |
| --- | --- |
| **Connect automatically** | Connect whenever the program is reachable. |
| **Scan delay** | Wait before the first scan after startup. Needs a restart. |
| **Scan interval** | Time between scans for the program while not connected. |
| **Launch command** (Mixer) | What **Launch** runs. Empty uses the app found on this computer. `%host%`, `%port%` and `%url%` insert address details. `%password%` inserts the VLC password on the command line. See [VLC](desktop-players.md#vlc). |
| **Media path modifiers** | Rewrite the path the player reports (find/replace, regex, URL decode) so scripts are found, for example when a network share is mounted under another path. |
