# Independent native UDP PolledUpdate review

Scoped Linux PASS on ELF SHA256 `600ee1464d503b71e953128f62c8354b882490f95d7e738bb024b6cae63783d3`. The tests used GPUI on local X11 and real mpv with adjacent funscript files. A real loopback UDP socket captured one complete line per datagram. Firmware replays used unchanged TempestTCode commit `762a469ed0e5eed25d56c5ec5cb269c4ddeae8b1`.

| Case | Initial ELF `792e0678` | Bounded ELF `600ee146` |
| --- | --- | --- |
| Loss of first datagram with receiver still at 10000 | `L03200I42498` arrived after the dropped first move. Tempest starts at 10000 and settles at 3200 two milliseconds early for the .016/s hard bound. | `L03200I42500` settles at 3200 in 42500 ms. The exact continuous linear slope and firmware's reported speed both stay within the configured bound. |
| Minimum .55555 | `L05555I2000` decodes to .5555. Pinned firmware replay fails the inward limit of 5556. | `L05556I2000` stays inside the configured range. Pinned replay passes 5556–9555. |
| Source expiry | Held the worker's UDP receive while real mpv moved from the first interval to 4.1 s. Only the fresh `L03200I2000` appeared. | Same. |
| Ordinary native workflow | UI mode picker, 50 ms stretch, pause, seeks, no replay on reconnect and persistence passed. | Same. |
| Incoming gestures | With paused playback, a shortcut button from the configured UDP peer was captured and saved. A malformed packet from a different ephemeral sender did not disconnect the worker. | Same. No extra motion datagram. |

All five bounded wire captures passed replay. The custom motion cases confirmed no wire activity after explicit disconnect, a fresh local port on reconnect, no replay until a new seek, and normal shutdown. The receive-hold shim targets a single local socket by its configured peer port. Dropped-datagram replays omit the captured first packet before firmware interpretation.

A separate inherited DNS setup test injected a 12-second libc resolver stall. The corrected candidate returned to Disconnected after 5.10 seconds and saved settings and exited normally 1.03 seconds after window close. The initial measurement of 4.18 seconds after close still exited before libc returned. The incomplete initial screenshot-based check and both timing receipts are retained.

The standalone native UDP FixedUpdate regression passed on the same exact binary. Its evidence is stored separately under `fixed-bounded/`. This review covers local X11 Linux and pinned host firmware replay. Installed NixOS, physical hardware, Windows, and macOS are separate gates. Production and guest files stayed read-only.
