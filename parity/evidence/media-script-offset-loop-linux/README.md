# Script offset and loop endpoint shortcuts on native Linux

Four built-in actions now expose absolute and relative script offset and separate numeric A–B loop endpoints. With real mpv and a native Serial PTY, the independent review verified that setting an offset changes the synchronized script plateau and a relative adjustment restores it. A fractional `-15.125` setting survived restart and selected the expected script position before any new input. [Independent review](reviewed/review.md) · [Restart receipt](reviewed/restore-receipt.json)

Setting the second endpoint sends an exact `7.5000` seek to mpv. The maintained fixture resumes playback and requires another exact seek when it crosses the endpoint. The original fixture timed out on a decoded paused position near 7.31 seconds. Standalone mpv reproduced that discrepancy after the same play and pause sequence. The decoded timestamp check allows 0.3 seconds, while the wire and TCode checks remain exact. [Native wire](mpv-wire.jsonl) · [Standalone decoded positions](reviewed/direct-sequence-mpv.json) · [Earlier attempts](prior/)

Unchanged SR6 replay accepted all 10,596 commands from the maintained fixture. It also accepted the independent initial and restart traces, 11,454 and 11,304 commands respectively. Wider media action families, matched original transition timing, and installed NixOS on this revision remain open. [Replay](emulator.txt)

The integrated build on the controller milestone also passed the maintained real mpv and Serial workflow, native Input settings and restart, and Clippy with warnings denied. Independent SR6 firmware replay accepted its 11,814 commands. [Integrated binary hashes](integrated/runtime.sha256) · [Integrated wire](integrated/mpv-wire.jsonl) · [Replay](integrated/sr6.txt)
