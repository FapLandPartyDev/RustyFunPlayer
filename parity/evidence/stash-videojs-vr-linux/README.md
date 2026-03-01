# Video.js VR and hosted scripts from Stash

The independent review passed unchanged Stash 0.32.0 on Linux with Chromium 157 and the native desktop binary from `1755877` (SHA-256 `0698f8166e05733b193fec2b8ed2c8e301d809ad5af555e213210e66402a1fa4`). Stash indexed a 30-second 320 × 160 VP8 fixture and served the video by HTTP 206. Selecting the original 360 Mono menu entry created the VR canvas. GPUI loaded the scene's hosted script, sought from 2 seconds to 20.034602 seconds, resumed, then paused at 20.77 seconds with that canvas active. [Upstream release](https://github.com/stashapp/stash/releases/tag/v0.32.0) · [Playback receipt](receipt.json) · [Desktop capture](native-stash-vr.png)

The raw Serial bytes matched all 420 timestamped frames. The unchanged SR6 emulator replayed all 2,520 commands at recorded timing and reached six exact final positions. The desktop and fixture processes exited and both fixture ports closed. [Raw bytes](serial-wire.bin) · [Timestamped frames](serial-wire.jsonl)

The five earlier attempts remain in [prior](prior/). This run used software rendering and local Stash. Headset use, a remote authenticated Stash session, installed NixOS, and blob-backed playback remain open. The separate adapter unit test covers recognition of the Stash scene-page URL when the Web backend falls back to it for an opaque media URL.
