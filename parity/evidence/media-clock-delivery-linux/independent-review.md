# Independent Serial first-byte review

Scoped Linux PASS on ELF SHA256 `eafae5165e00de81a9d45aed9bb220c47bd6d4740c07ba7636c790204d25ae7b`. The evidence uses the exact GPUI desktop, a deterministic local mpv protocol peer, a real kernel PTY, and recorded frames replayed against unchanged TempestTCode firmware source `762a469ed0e5eed25d56c5ec5cb269c4ddeae8b1`.

- `predecessor-expiry/` on `0dd0d9c44961fdb625b2f00381f5ce7600d5c9e2f059cc58776efe15a6eaaf84` transmitted the expired `L06199I2000` before the fresh `L03800I2000` after first-byte EAGAIN.
- `smooth/` retained the valid first move during a newer raw 0.2 s observation in the same interval. `expiry/` and `seek/` sent only the fresh 4.1 s move. `partial/` accepted two bytes before pressure, completed that line, and sent the fresh line intact.
- `correction/` retained a queued [4,6) move after a smooth estimated-position correction. `inferred/` withdrew an unflagged paused 12→16 same-interval seek. `gui/` reached the wire in 25.35 ms while the GPUI OS main thread was frozen and suppressed an expired held interval.
- `range-paced/` committed a staged 55% upper limit while first-byte EAGAIN was active. Release at 110.77 ms kept the connection live and skipped the old move. A fresh move mapped to `L03500I2000`. Saved configuration retained maximum 0.55.
- `disable-paced/` unchecked L0 during first-byte EAGAIN. Release at 116.75 ms kept the connection live and skipped the old move. Re-enabling L0 allowed the fresh `L03800I2000`.
- `disable/`, `disable-rerun/`, and `range/` preserve incomplete field fixture runs. The first used an exact paint color to check re-enable. The second exceeded the critical gate deadline while tests competed. The initial range run did not confirm edit commit before pressure release. The paced runs staged visible text and committed with Return/Tab, or confirmed the new checkbox state, on one display at a time. The interposer paced EAGAIN by 0.5 milliseconds in those runs.

Each successful directory preserves the raw bytes, parsed frames, peer timeline, fixture results, and firmware replay. The accepted prefix case verifies line framing after partial progress. This local gate covers no physical hardware, installed NixOS, Windows, or macOS. Production and guest state were read-only.
