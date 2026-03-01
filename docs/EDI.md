# EDI games

RustyFunPlayer can stand in for [EDI (Easy Device Integration)](https://github.com/NoGRo/Edi), the Windows server that EDI game mods call. A game asks for a named scene over HTTP on `localhost:5000`, and RustyFunPlayer plays that scene's funscripts on your outputs. You do not need Edi.exe or Wine for the server. Games running under Proton reach the server through Wine's host sockets.

Only your own programs can use the server. It refuses connections from other users' processes, and requests that web pages on other sites send through a browser. Games that load their pages from their own files, as Electron and NW.js games do, and pages on `localhost` still work.

## Adding games

Select the **EDI** media source and drop a game onto its panel, or use **Browse…**. You can drop the game folder, its executable, its `Edi` folder, `EdiConfig.json` or `Definitions.csv`. RustyFunPlayer searches the folder for the gallery. It reads `EdiConfig.json` first, including Windows paths such as `.\Gallery`. A folder with `Definitions.csv` also works. Without `Definitions.csv`, RustyFunPlayer builds the scenes from OFS chapters or file names, as EDI does.

Each game shows its icon and name. The icon comes from Steam's library cache, a Unity window icon, an engine icon file or the Windows executable. Click a game to make it the playing game. The status line shows the requested scene and lists scene names the gallery does not define.

The cog button sets the game's options:

- **Variant**: the gallery folder to play, such as `detailed` or `handy1`. **None** mutes the game, as in EDI.
- **Launch with** offers Automatic, Steam, Proton, Wine, Native, Shell script and Custom command.
- **Proton**: the Proton build for games outside Steam.
- Use **Script** to select a `.sh` file from the game folder or click **Browse…** to pick one elsewhere.
- **Options**: arguments passed to the game.

## CubiLink games

[CubiLink](https://discuss.eroscripts.com/t/305584) is a BepInEx plugin for Unity games. Its script integrations can hand playback to EDI, and RustyFunPlayer can take EDI's place:

1. In CubiLink, open **Scripts > Playback**, turn on **Script Playback**, turn off **Live Tracking** and turn on **Use EDI**. Keep the EDI URL `http://127.0.0.1:5000`, or match the port set in RustyFunPlayer.
2. Click **Sync Scripts**. CubiLink copies its scripts to `Gallery/CubiLink` in the game folder.
3. Add the game folder to the EDI source, or accept the card the detector shows. CubiLink writes no `Definitions.csv`, so each script becomes a scene named after its file, such as `Walk_1x`, with `Walk_1x.roll.funscript` and the other suffixed files as its other axes. `CubiLink` appears as the game's variant.
4. Click **Test** in CubiLink. CubiLink asks for the definitions, and RustyFunPlayer reads the gallery again if its files changed, so syncing again needs no restart.

The EDI route carries only CubiLink's script integrations. CubiLink stops using EDI while **Live Tracking** is on, and its live tracking does not reach RustyFunPlayer.

## Launching

The play button on a game starts the EDI server, if needed, and then starts the game:

- **Steam** games and non-Steam shortcuts open through `steam://rungameid/…`. Steam keeps its own Proton choice and prefix. Games inside a Steam library and shortcuts in `shortcuts.vdf` are detected automatically.
- Other Windows games use `umu-run` when it is installed. Otherwise they use the newest installed Proton build from Steam or `compatibilitytools.d`, with GE-Proton preferred. On NixOS, RustyFunPlayer starts Proton through `steam-run`. Each game gets its own prefix under `$XDG_DATA_HOME/rustyfunplayer/proton/<game>`.
- Native games start directly from their folder.
- **Shell script** runs the selected script from its own folder. It uses the interpreter on the script's `#!` line, or `/bin/sh` if the script has no `#!` line. **Options** are passed to the script as arguments.

A custom command runs in `/bin/sh` from the game folder. Enter `bash /path/launch.sh` without quotes around the command. Quote paths only when needed, for example `bash "/path/My Game/launch.sh"`. `%command%` becomes the quoted executable path.

## Detecting running games

Connecting to a running game on Linux can remember its launch script. With **Launch with** set to **Automatic** and no script already saved, RustyFunPlayer selects **Shell script** if it finds a single matching `.sh` launcher in the game's live process tree. Use the game's **Launch** button to run that script again. If the shell exited or replaced itself with the game using `exec`, choose the script in the game settings.

While RustyFunPlayer runs, it starts `rustyfunplayer-detect`, a separate process that looks for running games with an EDI gallery. It checks the programs of your own processes every 2 seconds: Windows programs under Wine or Proton, whose `C:` or `Z:` paths it maps through the prefix, and native games. A game counts when its folder, or one of the three folders above its program, holds `EdiConfig.json`, an `Edi` folder with it or with a `Definitions.csv` gallery, or a `Gallery` folder that CubiLink synced its scripts into. A game with CubiLink installed is checked again while it runs, so its card appears once you click **Sync Scripts**. A game's crash handler or launcher counts as the same game, so each game gets one card. This covers Steam, umu-launcher, Lutris and games started by hand.

The detector announces each game to RustyFunPlayer over [Funlink](FUNLINK.md). RustyFunPlayer then shows a card such as "Castle of Temptation is running with EDI support":

- **Play** adds the game to the library if needed, selects it and starts the EDI server on the EDI port set in RustyFunPlayer. A game that announces itself over Funlink can choose the port. If that fails, the card returns so you can try again. **Play** also remembers the game: the next time it runs, it plays without a card while no media source is connected. Its card then waits up to 5 seconds for the game's own announcement, so a game that names its port gets it. **Settings > Funlink** lists these games under **Always connect** with a **Remove** button. Turn off **Connect next time without asking** there to have new games ask each time.
- **Not now** hides the card until the game is started again.
- **Never for this game** hides it for good. **Settings > Funlink** lists these games under **Never ask** with a **Remove** button.

While a media source is connected, only a game you play every time gets a card, which asks to **Switch** from that source, so a running session is never interrupted without asking. The card also does not return after you played or dismissed the game in this launch of it. The detector remembers running games in `$XDG_RUNTIME_DIR/rustyfunplayer-detect.json`, so restarting it keeps these answers until the game is started again.

Turn game cards off with **Settings > Funlink > Detect running EDI games**, or `programs.rustyfunplayer.settings.funlink.detect_games = false;`. RustyFunPlayer then stops its detector and ignores games that a service still announces.

To detect games while RustyFunPlayer is closed, enable the user service with `programs.rustyfunplayer.gameDetection.service.enable = true;`. When no RustyFunPlayer answers, the service shows a desktop notification that opens it. It skips games on the **Never ask** list and stays quiet while game detection is off in the saved settings. RustyFunPlayer opens in its own scope, so restarting the service does not close it. Only one detector runs per user: the one RustyFunPlayer starts exits when the service runs, and a service started while RustyFunPlayer runs waits and takes over when it closes.

Run `rustyfunplayer-detect --once` to print the games it finds as JSON.

## The Handy in HSSP mode

A Handy output in HSSP mode prepares a game's scenes before the game asks for them, as EDI does. It renders every scene of the selected variant with the axis settings, joins them into one script and uploads it once. Each scene then starts with a single play request at its place in that script, without an upload or a setup. Looping scenes repeat in the uploaded script, so the device keeps moving while the loop restarts. The output uploads the script again when the variant, the intensity, the output range or the axis settings change. A script that does not belong to the game is uploaded on its own.

## Device ranges for each game

When **Per integration device range** is on, each EDI game keeps its own output ranges, separate from the other integrations. Switching the playing game while EDI is connected restores that game's ranges. The ranges are saved under `integration_device_ranges` as `edi:<game id>`.

## Declarative settings

NixOS and Home Manager write the native settings keys. For example:

```nix
programs.rustyfunplayer.settings = {
  selected_source = "edi";
  per_integration_device_range = true;
  edi = {
    visible = true;
    auto_connect = true;
    port = 5000;
    selected = "castle";
    games = [{
      id = "castle";
      name = "Castle of Temptation";
      root = "/games/Castle";
      gallery = "/games/Castle/Edi/EdiConfig.json";
      launcher = "script"; # automatic, steam, proton, wine, native, script or command
      script = "launch.sh"; # relative to root, or an absolute path
      variant = "handy1";
    }];
  };
  integration_device_ranges."edi:castle" = [
    { output = { kind = "serial"; index = 0; }; axes.L0 = { minimum = 0.2; maximum = 0.8; }; }
  ];
};
```

## Behavior and verification

The server follows Edi 1.0.4:

- **Routes**: `/Edi/Play/{name}?seek=`, `Stop`, `Pause?untilResume=`, `Resume?AtCurrentTime=`, `Intensity/{max}`, `Definitions`, `Channels`, `Assets`, `Assets/{file}` and `/Devices`.
  - Routes accept GET and POST, ignore case and tolerate a trailing slash.
  - Unknown scenes are ignored.
  - `Definitions` reads the gallery again when its files changed since it was last read. EDI reads it only when it starts.
  - Invalid parameters return ASP.NET's validation responses.
- **Galleries** play.
- **Reactions** interrupt and return to the gallery at its current time.
- **Fillers** run when nothing else plays.
- **Scenes that do not loop** fall back to the filler after their full length, even when they started from a seek.
- **Pauses** keep the scene clock running. A pause until resume holds newly requested scenes.
- **Intensity** lowers the stroke range.
- **Loops**: scenes are cut from their scripts with EDI's loop repair.
- **Scene changes** start where the device is, as in EDI. A new scene, a seek, a loop and a resume move each axis from its current position to the scene's next point, which is skipped when it is nearer than the previous one. The move keeps the script's timing and interpolation. While EDI is the media source, RustyFunPlayer does not synchronize for media events, so the **Synchronization** settings do not soften scene changes. They still apply to setting changes such as offsets.

For verification, the unmodified Edi 1.0.4 ran under Proton on a hidden display with audio disabled. A Windows test client drove both servers through Proton's WinHTTP with the same scripted game session. The sessions used the Post Nut Calamity EDI gallery (119 scenes, two variants) and a synthetic gallery with scenes that do not loop. Results:

- Every HTTP response matched, apart from the random `traceId` and the device name.
- Every scene transition matched Edi's log.
- The motion matched Edi's Recorder device. With each scene aligned to its request time, the median deviation was at most 0.22 % of travel. A position held during a pause differed by up to 4.5 %, because the runs paused a few milliseconds apart.

The trace harness that produced the comparison is an ignored test:

```sh
RFP_EDI_TRACE=/path/to/EdiConfig.json RFP_EDI_TRACE_OUT=/tmp/edi-trace \
  cargo test -p rfp-adapters --lib sources::edi::tests::trace_against_real_games -- --ignored
```

It serves port 5000 for 60 seconds by default and writes `trace.tsv` and `motion.tsv`. Set `RFP_EDI_TRACE_SECONDS` to change the duration.

## Limits

- EDI channels are accepted but every request drives the same playback.
- Device management routes beyond `/Devices` and asset uploads are not implemented. Games do not use them.
- Game launching needs Steam, umu-launcher, a Steam Proton build or Wine for Windows games.
