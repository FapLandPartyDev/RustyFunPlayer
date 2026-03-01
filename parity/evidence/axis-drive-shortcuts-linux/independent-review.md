# Independent review of native value and gap shortcuts

**Result: PASS for the five reviewed shortcuts.** The final Linux ELF SHA-256 was `5cdc89cf4d565a53a422c17e9ca5d7bb05f1d76a0d13a04f628734b300cf94b9`. This review ran native GPUI on X11 at 96 DPI in the portable Nix userspace, genuine mpv, kernel PTYs, the existing native .NET helper, and the pinned SR6 emulator. No production files or installed NixOS guest were modified.

## Behavior and workflow

- Reviewed `Axis::Value::Set`, `Axis::Value::Offset`, `Axis::Value::Drive`, `Axis::MotionProviderBlend::Drive`, and `Script::SkipGap` against the 1.32.1 registrations and implementations. Numeric labels, percent and seconds units, bounds and intervals, transition append semantics, provider selection rules, and the gap threshold agree with the original source. The original gap implementation uses the earliest qualifying keyframe across all axes after its empty-collection guard.
- Real GPUI catalog assignment and configuration persisted the target plus both original transition fields through a normal exit and restart. The Set and Offset cases kept exact 0.625/-0.375 with 1.375 seconds after editing the fields before choosing L1. A fresh targetless SkipGap kept 2.00 seconds. The rendered Target help contains both original guidance lines. The initial build lacked that tooltip.
- Real TCode button input produced the ordered timed R0 transition to 7399. The protected scripted L0 stayed at 3200 while the move ran, and clearing the L0 script in an ordered same-source action sequence then made the axis eligible for a transition to 6199. A separate L2 transition with its 0.08 units/s speed limiter enabled held at 5483 rather than reaching the unrestricted target. Configured serial ranges were checked across the full wire.
- Real TCode axis samples exercised absolute R0 Drive to 6499 and inverted relative Drive to 5000. Absolute and inverted relative blend drove the live script-plus-provider L1 output to 6799 and 4999. The final exact relative blend value was saved. Missing targets left subsequent output running.
- On paused mpv, the default threshold held position at 6 seconds when exactly 2 seconds separated it from the first gap boundary. With L1 selected and a minimum of 1 second, the owner sought to the earlier L0 boundary at 8 seconds instead of the later L1 boundary. The 2-second default also sought to 8 seconds from 5 seconds.
- A real managed plugin invoked the original `Axis::Value::Set` absolute transition and produced exact R0=4400. The separate legacy collision fixture verified all five same-name scalar action callbacks in order against the previous and final executables, with exact stored and dispatched binary64 bits including signed zero. The source diff leaves the explicit managed generation check in place while allowing native axis actions through the source-independent queue.
- The initial frozen build reproduced the standalone no-media defect with only L2=5000 after an eligible input. After the ordinary Serial connection safety sync settled, the exact final build produced L2=7249 on Set and L2=3500 from a raw absolute Drive sample with no media source connected.
- The raw-versus-decoded PTY audit verified 611 attached and 176 standalone frames. The pinned independent SR6 firmware replayed their full traces of 3,666 and 1,056 commands. Both sessions kept all six channels within the configured limits and all six emulator axes settled at the expected final targets. `@eroscripts/osr-emu` is pinned to source commit `15a0c58793ebecba599a2c2cd9e2a12166ce6353` by the lockfile.

## Scope limits

This review used timed Set/Offset buttons and absolute and inverted relative axis gestures, plus real script and provider gating. It did not run every shortcut gesture mode, test polled serial or physical hardware, simulate live replacement of the managed source independently, or rerun attached community plugins. The installed NixOS, matched Windows visual, and full release gates are tracked separately. Earlier fixture errors and the initially overlapping clear/transition synchronization window are preserved separately from the passing exact-build evidence.

## Evidence

- Binary provenance in `final-exact.sha256` and `final-pin.log`.
- Native connected screenshots, profile and exact wire in `native-final/`. Independent summary `wire-final.json` and replay `sr6-final.log`.
- Standalone failure and corrected behavior in `standalone-initial/` and `standalone-final/`. Independent summary `wire-standalone-final.json` and replay `sr6-standalone-final.log`.
- Fresh two-field editor, restored gap tooltip and restart in `editor-final/`. Bitwise managed comparison in `legacy-final/receipt.json`.
