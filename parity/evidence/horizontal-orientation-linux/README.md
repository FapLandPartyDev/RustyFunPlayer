# Horizontal workspace and live playback

Independent review passed the native orientation workflow on executable
SHA-256 `9063166f4d18bd7e1f2d1f7b32d102d39ca8b1e3d4e11d2f2848d9aa755610f6`.
General Settings switched orientation, restored it across restart and
preserved which source and axis panels were expanded. Both orientations
fit a 1,280-pixel-wide X11 desktop.
[Independent report](independent-review.json) · [Earlier measurements](initial-review.json)

With MPV present and L0 expanded, the 1.32.1 reference and Rust both used a
1,200×410 client, 580-pixel card widths, the same vertical edges, and a
31-pixel space below Axis Values. The empty horizontal state fitted to
1,200×316 and collapsed back to the 600×408 vertical idle.
[Matched desktop](horizontal-mpv-and-l0.png) · [Returned vertical](vertical.png)

On the same executable, real mpv and Serial stayed connected while the
workspace rotated. Clicking the horizontal heatmap sent the exact 15-second
seek and moved L0 from 3200 to 6799. The external SR6 emulator replayed all
commands in the serial capture.
[Live playback](horizontal-playing.png) · [Exact mpv IPC](mpv-wire.jsonl) · [Replay](replay.txt)

Complete General Settings, the title bar, other visual differences,
installed NixOS and other desktop backends remain open.
