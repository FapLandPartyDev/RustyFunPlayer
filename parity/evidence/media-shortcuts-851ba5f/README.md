# Native media server and Debug Log shortcuts

The independent media server review exercised the sealed build from 851ba5f6ce2b016d009d905175688092a1d16fce under native X11 with a disposable GNOME Secret Service vault and local loopback peers. The app and launcher matched the recorded SHA-256 values. Each test used its own settings and vault.

- Emby, Jellyfin and Plex ran the endpoint, key, discovery, exact-name selection and connection group in order. A held discovery response prevented early selection. The selected sibling stayed unchanged. A new process restored the saved endpoint credential, a missing key stopped the group, and changing endpoints cleared credential and selection before the new peer received any request. [Chain log](chain.log)
- Equal-length secret values painted the same nonempty mask. Keyboard copying preserved the prior clipboard, and copying and pasting the actions emitted unconfigured values. The staged key worked before close and the replacement credential restored from the action slot after removing the card slot. Profile and application logs contained no raw credential. [Editor log](editor.log)
- A real delayed Secret Service reply after a manual endpoint edit was rejected. The next queued refresh made no request. [Stale reply log](stale.log)

The [independent fixture](fixture.py) uses synthetic secrets and isolated loopback addresses. Scope is the exercised shortcut groups and their credential handling. Active-session staging, installed NixOS coverage, physical devices and release review require separate evidence.

The maintained General logging smoke also passed on the sealed build from 7fe425005c92cbe1f7d3c6cd42cd8b5ce2f5b900. It tested levels, diagnostic toggles, rotation, XDG state and restarts. The typed shortcut logged Warn then Fatal exactly once, filtered Info and Off at the Warn threshold, and persisted the action settings. The first scratch attempt waited for the log file before emitting a record eligible to create it. The maintained test triggers the shortcut before waiting for records. [Log smoke](debug-log-native.log) · [Saved log](debug-action.txt) · [Runtime seal](debug-runtime.sha256)

The independent fixture imports its disposable vault helpers from [stale.py](stale.py) and launches the [relay](fixture-relay.py) from the scratch path recorded in the fixture. The pinned host tools and test modules are required to rerun it. Both files are retained as executed.
