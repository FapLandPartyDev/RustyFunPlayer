# Installed NixOS source and credential checks at e2546df

The official twelve-case suite ran the registered x86-64 package at `e2546df31525a14e9d2e6ca16960a9d1f98b77f0` inside NixOS as UID 1000. Eleven cases passed and the aggregate exited 1. Independent review verified the installed executable, the 3,405 filtered package inputs, the 73 staged GUI fixture files and the guest results. [Independent summary](independent-verification.json) · [Case results](case-verification.json) · [Guest logs, captures and fixture provenance](independent-runtime.tar.gz)

Passing cases included real mpv auto-start and Unicode arguments, eight owned-popup cycles, persisted Unix socket settings, Internal playlists and shortcuts, static library build and rebuild, real VLC playback and credential restoration, the Plex account and Companion workflow, the Zoom, MPC and Whirligig protocol fixtures, and media-path rules. Ten passing PTY captures contained **817,506 commands** and matched their raw streams byte for byte.

Eight selected captures passed **586,368 commands** through SR6 at their recorded cadence and reached the exact final targets on all six axes. [Selected replay receipts](selected-wire-replays.json)

The Chromium case reached browser handshake, then timed out waiting for observable playable media. The fixture collected zero video observations and Serial had yet to connect. Its temporary profile cleanup later reported `ENOTEMPTY`. The failure and artifacts remain part of the official outcome. The same browser version passed a separate native host diagnostic using test-only browser launch flags. [Chromium host diagnostic](../web-e2546df-linux/README.md)

## Focused Chromium retry

The exact package passed the original Chromium workflow in a fresh NixOS guest with a local EROFS store image. The retry selected only the Web case and kept the original browser launcher, clip, fixtures and deadlines. The browser reported an initial playable state at two seconds, a seek, explicit play and pause, and a replacement video at `localhost`. The raw capture matched the timestamped frames and produced exact L0 values of 3200, 6799 and 4400. The pause and navigation screenshots match byte for byte. Browser telemetry and fresh Serial output establish the replacement transition. [Independent retry evidence](web-store-image-runtime.tar.gz) · [Timed wire replay](web-store-image-replay.json)
