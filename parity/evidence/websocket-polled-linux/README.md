# Independent native WebSocket PolledUpdate review

Scoped local Linux motion PASS on ELF SHA256 `1376662ca55a3b23da9fecb31cab2373c739fa58d82ebf063ff75797090488bb`. The final tests used real mpv and the exact GPUI desktop on X11, with ordinary local WebSocket peer reads. Replays used the unchanged Tempest TCode v0.4 source at `762a469ed0e5eed25d56c5ec5cb269c4ddeae8b1`.

- `held-initial/` ran the exact predecessor `c56b800ac0c1386dee509435eef39771b6a19d4e157a76e0a6ec0af44df5eb33`. The peer waited 2.920 s, then applied `L07399I2000` and `L06200I300` less than 0.1 ms apart. The firmware replay began at in-range position 1000 and reported speed 1733 at relative 0 ms, above the configured limit 400. The same commands passed when the peer drained the first message promptly and received the second 2.525 s later (`drained-initial/`).
- `held-final/` repeated the delayed-read scenario. Messages were consumed 0.044 ms apart after the first waited 2.918 s. The second message is `L01400I2150`. The replay passed from in-range position 1000 and both physical endpoints, 0 and 10000.
- `peer-close-final/` verified Pong while quiet, echoed peer Close status 1001 and its reason, clean Disconnected, fresh connection, no replay, a new seek producing the expected move, app Close status 1000, and app exit 0.
- `native-plain-final/` and `native-tls-final/` passed the standard real-mpv native UI workflow with exact masked timed messages, Ping/Pong, 50 ms adjustment, reconnect and persistence. Trusted TLS used a local certificate supplied to the application through its native trust path.

`kernel-initial/` and `direct-initial/` preserve the earlier predecessor first-byte stale failure from the prior audit. The kernel witness recorded real backpressure before the first motion byte and then captured stale `L06799I2000` followed by current `L03200I2000`. Those interposers were used only for the prior predecessor audit. The exact final check used ordinary local peer protocol and deliberately delayed reads.

This receipt covers local X11 Linux and pinned firmware simulation. Installed NixOS, physical hardware, Windows and macOS remain separate gates. Production and guest state stayed read-only.
