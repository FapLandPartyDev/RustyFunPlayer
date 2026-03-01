# Independent Linux review for native Emby and Jellyfin

**Scoped pass for both desktop workflows.** One native Linux X11 executable connected to unchanged Jellyfin 12.4.0 and Emby 4.10.2.0 servers with separate synthetic WebSocket playback clients. Each run discovered and selected its registered client, loaded the local script, sent Unpause, Seek and Pause to the server, restored the masked key in a fresh process, and closed both Serial PTY sessions normally.

| Build or input | Identity |
|---|---|
| Build checkout base | `c70d5e7a87d18132f6f65d2b983eb496adbabb6f` |
| Frozen `media-server-final-app` SHA-256 | `3ab8c0319c2fc3f75801e4d7418021aec1e4eb89def3a70f09a45fd6bf7838f8` |
| Executed desktop driver SHA-256 | `ed1faab263958c693e96c18c65c0faa3adb4cd429abead5d8122d19dbf56e010` |
| Jellyfin release archive SHA-256 | `29831bfda5699018d1d3058085c6b837fb31da34b5eab3c98259aa12da80375f` |
| Emby release archive SHA-256 | `80c8666fc6f6143558c235c57932189a3f0b3f899b44519fc4621dd7dea16e32` |

The launchers target the same frozen executable. Jellyfin's pass is retained in `native-gui-final`. Emby's pass uses the fresh restart and continuously refreshed playback peer in `final-native-restarted.Iuw5YngU`. Earlier attempts preserved the failed conditions encountered during the fixture work. Jellyfin initially lacked duration in the server's indexed item, and a later attempt rejected an already-visible masked key because the antialiased pixels did not meet its single-color threshold. Emby's earlier idle client no longer advertised playback. The final runs used actual indexed duration, a corrected mask assertion, and fresh live playback reporting.

## Commands, motion, and restart

- Both independent peer logs record Unpause at zero ticks, Seek at exactly `199826989` ticks while playing, and Pause at that position. The settings extracts carry `saved_key=true`. The harness checks the entire persisted settings file excludes the fixture key. I also checked each retained extract for the key without printing it. Fresh-process captures show the masked field followed by a restored authenticated connection and script cursor.
- I matched the raw binary to every JSONL packet byte-for-byte. All 778 complete frames have monotonic timestamps and each configured axis exactly once in L0, L1, L2, R0, R1, R2 order. All values meet the fixture's bounds of 3000–6999 for L0 and 2000–7999 for other axes. Both runs reach `L03200` before the seek and `L06799` after the seek and in the reopened process.
- I replayed both complete traces and all four sessions independently at their captured timing. Each reached the exact final targets on all six axes. The split points are the unique largest inter-frame gaps of 3.072076516 seconds for Jellyfin and 0.559610147 seconds for Emby, consistent with the harness's two Serial closures per source. [Replay log](sr6-replay.log) · [Pinned EroScripts SR6 emulator](https://github.com/Eroscripts/osr-emu/tree/15a0c58793ebecba599a2c2cd9e2a12166ce6353)

| Server | Frames | Commands | Raw bytes | Commands in first and reopened sessions |
|---|---:|---:|---:|---:|
| Jellyfin | 583 | 3,498 | 34,968 | 2,226 and 1,272 |
| Emby | 195 | 1,170 | 11,688 | 918 and 252 |

| Retained input | SHA-256 |
|---|---|
| Jellyfin `serial-wire.bin` | `879708e53ca9170518209f70a7edbbfc13fd217480998be2ee2bb53791eb33ee` |
| Jellyfin `serial-wire.jsonl` | `7dad593de52bf19827ae083d544233fb39a56bdb4d7949a78af31c588b992ac0` |
| Emby `serial-wire.bin` | `170de989c438c285352ac47e22f78c84d6510c3d6c15cc85e2ccdf4ec8ecb12f` |
| Emby `serial-wire.jsonl` | `1a102306edb58b52ab6c204fc638325a7d68903f9bdf45f95c771801dd09639b` |

## Source and remaining boundaries

The desktop binds a control to the item in its presentation snapshot. The playback owner checks both source generation and item revision. Transport admission and the writer check the current item and control capability again. The revision changes on a replacement item ID even when the path is unchanged. Explicit loss of playback position stops extrapolation and position recovery forces a seek. Device validation rejects unknown selections and keeps a registered idle client distinct. Credential storage is keyed by adapter, profile and normalized endpoint. Endpoint and credential edits retire old discovery and vault-load results.

The final workspace log passed the item-owner, stale transport, position loss, stop reset, and Android alias tests. The alias implementation uses the documented Android device and user identifier and prefers a valid playback clock over a path-only observation. The real server tests used a synthetic playback client, so native Android and Android TV remain open. [Original Android issue](https://github.com/Yoooi0/MultiFunPlayer/issues/189)

The connected and restored screenshots are fully painted through the native Serial footer. Matched original Windows captures and installed NixOS testing remain open. Plugin-originated playback controls still bind the source connection at admission and do not carry the desktop's presented item revision. The replay uses a PTY and emulator. Physical controller timing requires separate evidence.
