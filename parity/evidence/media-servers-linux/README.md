# Native Emby and Jellyfin desktop checkpoint

The same native Rust/GPUI executable controlled unchanged Jellyfin 12.4.0 and Emby 4.10.2.0 servers through their documented HTTP APIs. Both runs discovered a registered playback client, loaded its local script, sent Unpause, Seek and Pause, then restored the selected client and masked API key in a fresh process. The independent review verified the exact command order and matching Serial positions before and after the seek. [Independent review](independent-linux-review.md) · [Jellyfin commands](jellyfin-received-controls.jsonl) · [Emby commands](emby-received-controls.jsonl)

The isolated fixtures reported a real indexed 30-second video to the servers. Both runs sent seek position `199826989` ticks. The captured wire changed from `L03200` to `L06799` inside the configured limits. Split and complete replays accepted all 4,668 commands through the independent SR6 emulator. [Replay log](sr6-replay.log)

- Jellyfin [connected](jellyfin-server-connected.png), [restored key](jellyfin-server-restored-key.png), [restored playback](jellyfin-server-restarted.png).
- Emby [connected](emby-server-connected.png), [restored key](emby-server-restored-key.png), [restored playback](emby-server-restarted.png).

The final source passed 222 Rust tests, with 15 environment-specific tests ignored in that run. Workspace Clippy passed with warnings denied. The same Linux executable passed the real-mpv Serial regression and the native Internal playlist regression. [Workspace tests](media-server-final-workspace.log) · [Clippy](media-server-final-clippy.log) · [mpv regression](mpv-regression.log) · [Internal regression](internal-regression.log)

Earlier attempts and their failure conditions are summarized in the independent review. The successful workflow used the real servers with controlled WebSocket playback clients and a kernel Serial PTY. Original matched UI, a deployed HTTPS endpoint, installed NixOS for these sources, native Android and TV clients, physical device behavior, and plugin-originated item-bound controls remain open.
