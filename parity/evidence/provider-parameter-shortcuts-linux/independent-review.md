# Independent review of common motion-provider shortcuts

**Result: PASS for the 36 reviewed provider actions.** The final ELF SHA-256 was `868b51790d0dc848a61b55d53374c34c3c29f30725f437e1fd60f2ce6644ad8c`. Tested native GPUI/X11 at 96 DPI in the portable Nix userspace, real mpv and kernel Serial PTYs, the native .NET helper, and the pinned SR6 emulator. No production files or installed NixOS guest were modified.

## Workflow and behavior

- Cross-checked the original four provider names and all Speed, Minimum, and Maximum Set, Offset, and Drive registrations. The source matches the original labels, percent display, increments, 1% floor and default for Speed Set, independently bounded endpoints, and relative application to current settings. The actual fresh GPUI editor rendered Speed Set at 1%, persisted a negative 37.5% Minimum Offset after typing before choosing its target, and exposed the axis-only Pattern Maximum Drive editor for an axis gesture. Configurations survived normal restarts.
- The actual TCode shortcut owner exercised all 36 names across Custom Curve, Looping Script, Pattern, and Random. Fresh persisted settings after each real launch verified distinct Sets, Offsets applied against the saved owner state, two ordered offsets to the same property, exact speed floor and endpoint clamps, an absolute raw gesture, and an inverted relative raw gesture. Descending ranges remained intact, for example Custom Curve minimum 1 and maximum 0 after offsets. The dormant target R2 stayed at 5000 throughout those edits and the independent L0 stayed at its original 3200.
- The initial frozen build changed live Pattern Minimum without a target sync in 21 screen observations. Original property notification dispatches a target-specific sync request for changed common properties. The final pin showed targeted sync for both an active Pattern Minimum change and a dormant Pattern Maximum change, with no sync for an identical reapply. The live square waveform crossed into the low half, reached exact code 4400 after the edit, and stayed there with independent L0 at 3200. Deselecting, editing the dormant provider, and reselecting resumed the same low half across fresh frames. The preserved elapsed interval kept the assertion inside that half-cycle.
- A separate Polled Serial session retained all six initial 5000ms packets. Changing a dormant Looping Script speed requested visible sync only for the selected target without retransmitting any of the six ramps. The identical assignment stayed quiet and the setting persisted.
- Same-name legacy C# scalar callbacks preserved bits and order for all 36 names on both the previous and final executables, including both signed zero values. Native typed and axis-gesture settings remained separate from scalar commands.
- The raw PTY audit matched every decoded frame and checked configured position and interval bounds. The pinned independent SR6 emulator replayed 5,982 fixed-rate commands and the six retained-clock Polled moves and reached exact final positions on all six axes. The MIT `@eroscripts/osr-emu` package is pinned by its lockfile to source revision `15a0c58793ebecba599a2c2cd9e2a12166ce6353`.

## Scope limits

This review exercised waveform phase with Pattern and persisted all common properties on all four providers. It did not independently run active Custom Curve, Looping Script or Random trajectories, or drive an active reversed range. It did not repeat physical hardware, matched Windows visual, installed NixOS, external community plugin, or release-wide gates.

## Evidence

- Exact executable and reviewed source in `final-exact.sha256`, `final-pin.log`, `reviewed-source.sha256`, and `reviewed.diff`. Original and managed helper hashes in `reference-helper.sha256`.
- Initial missing-sync evidence in `native-initial/` and the corrected native motion and persisted stages in `native-final/`.
- Fresh GPUI captures and restart receipts in `editor-final/`. Exact legacy dispatch receipts in `legacy-final/receipt.json`.
- Polled sync and raw capture in `polled-final/`, with independent fixed and Polled wire reports `wire-final.json` and `wire-polled-final.json`. Pinned emulator transcripts in `sr6-final.log` and `sr6-polled-final.log`.
