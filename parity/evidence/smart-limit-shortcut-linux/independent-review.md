# Independent review of the Smart Limit Points shortcut

**Result: PASS for `Axis::SmartLimitPoints::Set`.** Tested exact final ELF SHA-256 `0b0f079484bdc63c7611be919da69c5ed18f8a79b336adda83c56886334bb2fd` on native GPUI/X11 at 96 DPI in a portable Nix userspace, real mpv, kernel Serial PTYs, and the native .NET helper. No production files or installed NixOS guest were modified.

## Graph and shortcut workflow

- Compared the registration, original 175px editor, 125px plot, and point popup behavior with 1.32.1. The fresh shortcut displayed its original single (50,50) point and Points(1) summary with no synthetic scrubber. The settled plot stayed identical across idle captures and the actual hover showed `50%, 50%`. The original standalone template has no finite live input and the final Linux shortcut likewise has no scrubber.
- The editor protected the only point. Double-click added points and removed an additional point. A dragged point crossed the first point and moved to the upper-right clamped bound, and the other point clamped to the lower-left bound. All edits happened before assigning a target. The serialized curve contained exactly `(0,0),(100,100)` in input order, and the configured action showed Points(2).
- Actual GPUI Copy actions and Paste actions cloned the curve into a separate binding. Changing the copied target from L0 to L2 kept the original L0 association. Pasting the L2 action back into the first binding created a two-axis group. Both shortcut definitions and the engine-applied curves survived normal exit and restart. The repository validation test also passed for bounds and ordered clipboard points, including rejection of an empty or reversed curve.

## Playback and regression

- Real fixed-rate Serial stayed at L0/L1/L2 codes 6799/5599/6199 throughout graph and clipboard editing. The copied binding changed only L2 to 4760 when fired. The two-action group changed L0 to 5359 and retained L2 at 4760, with L1 still at 5599. The three otherwise inactive axes remained at 5000.
- In Polled mode the real initial six ramps were followed by only `L04700I5000` for the first edit and only `L06799I5000` plus `L24100I5000` for the grouped actions. Reapplying the same curve or using missing and unavailable targets produced no packets. Unrelated retained ramps stayed untouched.
- The existing direct smart-limit graph workflow passed after applying its original 30%–70% L0 output range. Direct graph interaction still handled add/remove/drag, reached exact mapped Value code 5999, then held 5999 across the independent seek in Speed mode while the curve factor was zero. Clearing the live limiter resumed motion.
- An unchanged synthetic C# plugin registered a same-name numeric callback on the previous and candidate executables. Exact negative-zero bits and persisted scalar shape matched, and the native structured payload remained distinct.
- Raw/decoded PTY audits verified configured range bounds for fixed, Polled, and direct-editor traces. The pinned MIT `@eroscripts/osr-emu` SR6 firmware replayed all 4,224 fixed-rate commands and all nine captured Polled moves. Every firmware axis settled to its expected final target. The lockfile pins source revision `15a0c58793ebecba599a2c2cd9e2a12166ce6353`.

## Scope limits

The review covered real mouse graph edits, positive OS clipboard transfer, fixed and Polled Serial, and the established direct native editor workflow. Malformed clipboard input was covered by the repository validation test. This review did not independently drive malformed clipboard content through the OS, compare a matching original Windows screenshot, run physical hardware, or repeat the separate installed NixOS and full-release gates. Fixture calibration attempts remain in separate evidence directories.

## Evidence

- Final binary, source and reference provenance in `final-exact.sha256`, `final-pin.log`, `reviewed-source.sha256`, and `reference-helper.sha256`.
- Runtime and settings evidence in `native-final-copy/`, `polled-final/`, `direct-final-ranged/`, and `legacy-final/`.
- Raw-wire reports in `wire-native-final.json`, `wire-polled-final.json`, and `wire-direct-final.json`. Pinned firmware outputs in `sr6-native-final.log` and `sr6-polled-final.log`.
