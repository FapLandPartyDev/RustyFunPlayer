# Independent review of the Custom Curve Points shortcut

**Result: PASS for `MotionProvider::Custom Curve::Points::Set`.** Exact final Linux ELF SHA-256 `7ec3e2e27de2cc4149bc7efcffbed4342e67090a3e2ab5ea96ab71fe9419ed76`. Tested native GPUI/X11 at 96 DPI in portable Nix userspace, genuine mpv, kernel Serial PTYs, the native .NET helper, and pinned SR6 firmware. No production files or installed NixOS guest were modified.

## Native draft and playback

- Compared the published original registration, default value factory, and compact graph template. The genuine fresh GPUI editor showed the 300×150 plot, unset target, Linear, one second, and the point at 0.5 seconds and 50%. Hover showed the original coordinate units and the sole point could not be removed by double-click.
- Double-click added and deleted points, and dragging clamped a point to exactly (0,1). Extending 4 seconds to 12 preserved the late point despite typing the intermediate prefix 1. Committing 1 second then pruned that late point and kept the in-range point. Selecting the target after editing preserved the draft through save and restart.
- The real PTY capture stayed at L0/L1/L2 codes 3200/6799/6199 throughout editing. The first trigger applied the new curve to L1=7999 with no sync and no bystander changes. Grouping different bindings drove L1/L2 to 3800/5599, with the independent scripted L0 still at 3200. A duration-only change requested target sync and the existing looping/sync-on-end settings were retained.
- The same-name legacy scalar callback preserved the exact negative-zero representation and callback order before and after the feature. The native curve setting retained its separate structured shape.

## Polled finding and final retest

- Initial SHA `9a6e98935b235d07e6a9b05d6c6fb075fc6d000f773bb368a8c09e06a0a4a15a` sent an unnecessary duplicate `L16799I5000` when only points in a dormant curve changed. The actual duplicate reached the PTY 610.08ms after the original command. In two independent pinned SR6 instances, the undisturbed ramp reached 0.6799 while the duplicate trace was still at 0.6703 at the same observation time. Both ultimately reached the same final target.
- The final exact build preserved all six in-flight Polled ramps byte-for-byte. Both changed and equal same-shape points requests produced zero extra packets and no sync. The duration/interpolation change requested sync for its target with zero extra ramp packets. The existing direct editor retains its projection invalidation path.
- Independent raw checks matched 791 fixed-rate frames and the six original Polled packets and checked configured axis ranges and interval bounds. The MIT `@eroscripts/osr-emu` firmware replayed all 4,746 fixed-rate commands and the six retained-clock moves. All six firmware axes reached exact final targets. The package is pinned to source revision `15a0c58793ebecba599a2c2cd9e2a12166ce6353`.

## Scope limits

The Polled test used an existing script ramp with the edited Custom Curve dormant. It did not map active custom provider output to Polled commands. This review did not repeat the direct editor’s full interaction suite, a matched Windows screenshot, physical hardware, installed NixOS, or release-wide acceptance.

## Evidence

- Final binary and source pin in `final-exact.sha256`, `final-pin.log`, `reviewed-final-source.sha256`, and `reviewed-final.diff`.
- Exact native editor, raw Serial, and saved settings in `native-final/`. Legacy bitwise proof in `legacy-final/receipt.json`.
- Initial and corrected Polled evidence in `polled-first/` and `polled-final/`. The confirmed emulator timing difference is in `initial-ramp-impact.log`.
- Independent wire reports `wire-final.json` and `wire-polled-final.json`, with pinned emulator outputs `sr6-final.log` and `sr6-polled-final.log`.
