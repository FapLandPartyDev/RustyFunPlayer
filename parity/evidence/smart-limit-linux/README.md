# Linux Smart limit checkpoint

The native GPUI application exercised the Smart limit editor against live mpv and a kernel PTY. The test dropped an independent constant script for L1 and observed `L15599` before using it as the input axis. Double clicks added and removed a control point. Dragging another point below the plot clamped its output to zero and moved its input left of the scripted L1 value.

In Value mode with target 75%, the 30–70% output mapping emitted `L05999`. Speed mode held exactly that code over 20 sampled frames following a seek from 5 s to 25 s. Clearing the input restored script motion. A normal close wrote the edited curve and restarting restored its shape and Speed mode. The independent SR6 emulator accepted 8,316 recorded TCode commands and all six axes reached exact targets.

The native run used real Linux GPUI, Xvfb, Openbox, pinned Nix libraries, software Vulkan, mpv and a PTY. The 130 workspace tests, Clippy, tooling checks and 52 acceptance-input tests passed. Five native peer-specific tests were ignored by the workspace suite; the GUI and emulator workflow ran separately. Three optimized upstream engine tests passed, including exact finite and signed-zero comparisons and the original NaN variants recorded for individual cases.

`binary.sha256` and `source-hashes.json` identify the executable and changed inputs. Booted NixOS validation for this revision and the complete workflow and release gates remain open.
