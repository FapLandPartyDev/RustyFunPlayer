# Native smart-limit curve shortcut

The exact Linux executable `0b0f079484bdc63c7611be919da69c5ed18f8a79b336adda83c56886334bb2fd` passed the original Smart Limit Points action. The shortcut uses the same compact graph as the live editor, with the original 50/50 default point and hover label. The shortcut draft remains separate from live motion. Independent testing exercised point insertion, deletion, drag, clamping, original labels, protected final point, real X11 clipboard and restart. [Independent review](independent-review.md) · [Checksummed evidence](independent.tar.gz) · [Native configured curve](configured-curve.png)

Real mpv and Serial over kernel PTYs verified that editing leaves output untouched and that triggering affects only the configured axes. Independent testing checked grouped targets, Polled ramp preservation, repeat assignments, the original direct editor, malformed clipboard data in the Rust test, and same-name C# negative-zero compatibility. The pinned SR6 emulator accepted all 4,224 fixed and nine Polled commands. The parent probe independently replayed 2,190 commands. Formatting, Clippy and 295 workspace tests passed. [Parent replay](native-drag-first-sr6.log)

Installed verification for this revision, paired original Windows visuals and physical devices remain open.
