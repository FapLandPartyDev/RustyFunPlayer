# Native Stash and XBVR script playback

Unchanged Linux Stash 0.32.0 and XBVR 0.4.40 each served a synthetic video with a hosted funscript to real mpv. Native GPUI matched the script and sent exact Serial positions at 2 and 20 seconds. Each workflow restarted with the saved repository settings. The independent review replayed all 2,202 commands against pinned SR6 firmware, including each of the four sessions separately. [Stash release](https://github.com/stashapp/stash/releases/tag/v0.32.0) · [XBVR release](https://github.com/xbapps/xbvr/releases/tag/0.4.40)

- **Stash** resolved the stream's scene through GraphQL and downloaded the hosted script. The checked fixtures cover standard direct and transcoded URL forms, endpoint checks, and API-key boundaries. [Reviewed trace](stash/serial-wire.jsonl) · [Desktop after restart](stash/hosted-seek-1.png)
- **XBVR** resolved the video to its real scene and matched the selected script. [Reviewed trace](xbvr/serial-wire.jsonl) · [Desktop after restart](xbvr/hosted-seek-1.png)

The integrated source adds root-relative route parsing tests for mounts whose prefixes contain route names. The integrated build passed 238 workspace tests and Clippy with warnings denied. Its exact Stash and static-index desktop workflows reached their expected Serial output and saved state. The Stash launcher exited during teardown after the workflow printed its pass. The XBVR integrated rerun initially timed out on the server readiness check. Earlier direct passes bind the executable recorded in `reviewed-application.sha256`. [Integrated Stash trace](integrated-stash/serial-wire.jsonl) · [Static index result](static-regression/result.txt)

The repository dialog exposes independent Local, Stash and XBVR tabs. Lookups run concurrently and retire with the media. Incremental local results, authenticated Stash restart, alternate match modes, installed NixOS and matched original visuals remain open.
