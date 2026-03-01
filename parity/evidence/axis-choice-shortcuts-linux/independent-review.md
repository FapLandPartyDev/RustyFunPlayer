# Independent review of native axis choice shortcuts

**Result: PASS for the six reviewed axis choice shortcuts.** The final Linux ELF SHA-256 was `fd608fcb1e87119dca1d25e9da9ab52181d690c1391965790d6e3e7c6b1bb81e`. Tests used native GPUI on X11 at 96 DPI in the portable Nix userspace, genuine mpv, kernel Serial PTYs, the native .NET helper, and the pinned SR6 emulator. No production files or installed NixOS guest were modified.

## Workflow and behavior

- Reviewed `Axis::InterpolationType::Set`, `Axis::SmartLimitInputAxis::Set`, `Axis::SmartLimitMode::Set`, `Axis::LinkAxis::Set`, `Axis::MotionProvider::Set`, and `Axis::UpdateMotionProviderWithAxis::Set` against the original 1.32.1 registrations and setting builder. The actual GPUI dialogs exposed both original field labels and their supported item lists. Fresh Interpolation showed Linear independent of the per-axis Pchip preference and fresh Smart Limit Mode showed Value. Input, Link, and provider choices started empty. Link correctly presents Source axis first and Target axis second.
- Native GPUI catalog assignment and both selection orders preserved exact axis and choice pairs after normal exit and restart. Screenshots show the actual dropdowns for all six actions and their untouched defaults. Runtime paths exercised self, unavailable, and missing targets with later commands still running.
- Exact fixed-rate motion from real mpv and Serial covered L0 Step=3200 and default Linear=5000 while L1 continued at 6799. Smart Limit Value produced L1=4700, Speed returned L1 to 6799, and Pattern drove the separate empty R0 to 6799. Script, provider, and input choices survived restart. The clear workflow removed the two inputs and the link while preserving exact L0/L1 output.
- The initial frozen executable rejected a profile containing an unrecognized provider name. The corrected executable loaded that same action shape, selected a real Pattern first, and invoking the persisted unrecognized name cleared the active provider to None. The ordinary empty provider choice also cleared on the initial workflow.
- Linking empty L2 to L0 produced 3200. Clearing the active linked resource and changing both axes to Linear left L2 at 3200 while L0 moved to 5000. Reapplying the same L2-to-L0 target restored L2 to 5000 through repository reload. The subsequent cycle and self/unavailable requests preserved the safe configured graph and unrelated output.
- Polled Serial showed re-synchronization on both explicit input actions, including reapplying an unchanged selection. Changes and clears emitted only the precise single-axis packet. Smart Limit changed L1 to `L14700I5000` and cleared back to `L16799I5000`. Provider input change and clear refreshed only `L26799I5000`. Each identical reapply displayed sync feedback with zero duplicated serial packets. All unrelated retained ramps were preserved.
- All six pre-existing same-name scalar C# actions kept callback order and exact persisted and dispatched binary64 bits on the predecessor and final executable, including signed zero.
- Raw-versus-decoded PTY checks covered 598 fixed-rate frames and the ten original Polled packets. The pinned SR6 firmware replayed all 3,588 fixed-rate commands and all ten Polled moves. Both captures stayed within the configured ranges and all six emulator axes settled at the expected final targets. The MIT `@eroscripts/osr-emu` pin is source revision `15a0c58793ebecba599a2c2cd9e2a12166ce6353`.

## Scope limits

This review did not independently induce a live media-source replacement during the Link owner/repository handoff. It covered real same-source reapplication and cycle safety. It did not reproduce a physical hardware run, a matched final Windows visual capture, an installed NixOS test, or the full release acceptance suite.

## Evidence

- Candidate and source identification in `final-exact.sha256`, `final-pin.log`, `reviewed-source.sha256`, and `reviewed.diff`.
- Native GUI states and restart receipts in `editor-final/`. Managed bitwise receipts in `legacy-final/receipt.json`.
- Fixed-rate and Polled traces, screenshots, and persisted settings in `native-final/` and `polled-final/`, with decoder reports `wire-final.json` and `wire-polled-final.json`.
- Pinned firmware replay transcripts in `sr6-final.log` and `sr6-polled-final.log`. Initial workflows and the unavailable-provider regression are retained separately.
