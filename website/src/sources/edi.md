# EDI games

Many games ship an [EDI (Easy Device Integration)](https://github.com/NoGRo/Edi) mod. The game asks a local EDI server to play named scenes. RustyFunPlayer is that server: no `Edi.exe` and no Wine needed for it. Windows games under Proton or Wine reach it too.

## Add a game

<div class="ui-tabs">
<div class="ui-tab" data-ui="mixer" data-label="Mixer">

![EDI games](../images/source-edi.png)

</div>
<div class="ui-tab" data-ui="classic" data-label="Classic">

![EDI games (classic)](../images/source-edi-classic.png)

</div>
</div>

You can add the game folder, its executable, its `Edi` folder, `EdiConfig.json` or `Definitions.csv`. RustyFunPlayer finds the scene gallery and shows the game with its icon.

<div class="ui-tabs">
<div class="ui-tab" data-ui="mixer" data-label="Mixer">

1. On the Source page, drop the game folder onto the page, or click **Add source → EDI game…**.
2. A tile with the game's icon appears under **Games**.
3. Double-click the tile to start the EDI server and launch the game.

</div>
<div class="ui-tab" data-ui="classic" data-label="Classic">

1. Click **+** right of the source tabs and tick **EDI**.
2. Select the **EDI** tab and open its settings with the chevron at the right of the toolbar.
3. Drop the game folder on **Drop a game folder here**, or click **Browse…**.
4. Click a game to make it the playing game; its play button starts the EDI server and launches it.

</div>
</div>

A running EDI game is also detected and offered in a card.

## Game settings

Open them with the tile's pen (Mixer) or the game's cog in the EDI panel (Classic):

| Setting | What it does |
| --- | --- |
| **Variant** | Gallery folder to play, such as `detailed` or `handy1`. **None** mutes the game. |
| **Launch with** | Automatic, Steam, Proton, Wine, Native, Shell script or Custom command. |
| **Proton** | Proton build for games outside Steam. |
| **Script** | Launch script for **Shell script** mode. |
| **Options** | Arguments passed to the game. |
| **EDI port** | Default `5000`, shared by every game. |
| **Start / Connect EDI automatically** | Start the server and connect without clicking. |

## How games are launched

- **Steam** games open through Steam, with Steam's Proton and prefix.
- Other Windows games use `umu-run` if installed, else the newest Proton (GE-Proton preferred). Each game gets its own prefix under `~/.local/share/rustyfunplayer/proton/<game>`.
- Native games and shell scripts run from the game folder.
- In a custom command, `%command%` is the quoted executable path.

## Status line

Shows **Listening on localhost:5000**, then the requested scene, for example **Playing Intro (gallery) · intensity 50**. Scenes the gallery does not define are listed as **unknown scene**.

## CubiLink games

In CubiLink: **Scripts → Playback**, turn on **Script Playback** and **Use EDI**, turn off **Live Tracking**, click **Sync Scripts**. Then add the game folder. Each script becomes a scene named after its file.

## The Handy and EDI

With The Handy in HSSP mode, the scenes of the selected variant are uploaded together, so scenes usually start without waiting. See [The Handy](../outputs/handy.md).
