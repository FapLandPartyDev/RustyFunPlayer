# Independent review of provider-specific shortcuts

**Result: PASS for the eight reviewed shortcuts.** The final Linux ELF SHA-256 was `6057630fd3d7c85d7d82d5f72d21d849d404f6a8c243ec470ef43fbaf2e3d506`. Tests used native GPUI/X11 at 96 DPI in the portable Nix userspace, genuine mpv, kernel Serial PTYs, the native .NET helper, and the pinned SR6 emulator. No production files or installed NixOS guest were modified.

## Workflow and behavior

- Cross-checked the original Pattern choice, Looping Script interpolation and file actions, and Custom Curve interpolation, duration, looping Set and Toggle, and Reset. The original definitions, enum defaults, numeric duration bounds, and target labels match. A fresh actual GPUI Reset showed checked Request sync, and choosing its axis before any edit persisted true. A fresh duration chose and persisted 1.00 seconds, the original coerced minimum.
- Actual GPUI path configuration preserved the typed relative path with a target chosen in either order. The clear button visibly erased the path before a subsequent entry, while retaining the selected target. The fresh settings restarted with the same exact payloads. The original WPF string template exposes this clear action.
- In real mpv and Serial, the selected Looping Script provider replaced its existing 20% file with an 80% file. The next grouped shortcut read two different local scripts and ended with the last relative file at 60% and Step interpolation. L1 emitted exact codes 3200, 6799, and 5599 at the respective plateaus. A malformed replacement reported an error while keeping the last good 5599. L0 held at 3200 during all operations.
- The initial frozen build saved the selected provider source as a relative string. The corrected build persisted its absolute provider file, aligned with the original FileInfo FullName serializer, and left the typed shortcut text relative. Restarting from another working directory restored the correct 60% active file and exact L1 code 5599.
- Reset(false) on an active Custom Curve restarted at exact L2 code 3200 without a sync indication. Reset(true) requested sync and restarted at the same exact code. The grouped inactive-provider actions persisted Square, Makima, 6.25 seconds, and the expected result of ordered loop Set(false) then Toggle. The existing direct Curve Reset route retains its no-requested-sync setting.
- The same-name legacy numeric C# collision test preserved exact dispatched order and binary64 values for all eight names on both the predecessor and candidate. Native typed shortcuts remained distinct from historical scalar handlers.
- The independent raw PTY audit matched recorded bytes and checked position and interval bounds. The pinned MIT SR6 emulator replayed 911 frames and 5,466 fixed-rate commands and reached the expected final positions on every axis. The lockfile pins `@eroscripts/osr-emu` to revision `15a0c58793ebecba599a2c2cd9e2a12166ce6353`.

## Scope limits

The tied runtime exercises cover active Looping Script and Custom Curve, and persisted Pattern and inactive curve configuration. They do not independently exercise all shape choices in live motion, apply this checkpoint to Polled Serial, simulate simultaneous loads from multiple input devices, or repeat physical hardware, matched Windows visual, installed NixOS, community plugin, and release-wide gates. Malformed replacement follows the existing native loader's last-good-file behavior. Fixture selection and subpixel screenshot calibration attempts are preserved alongside the successful exact-build evidence.

## Evidence

- Exact binary and source manifests in `final-exact.sha256`, `reviewed-source.sha256`, and `reviewed.diff`.
- Initial and corrected file paths, live waveform and restart in `native-initial/` and `native-final/`.
- Actual editor captures and restart receipts in `editor-validated/`. Legacy callback proof in `legacy-final/receipt.json`.
- Raw wire report `wire-final.json` and pinned emulator transcript `sr6-final.log`.
