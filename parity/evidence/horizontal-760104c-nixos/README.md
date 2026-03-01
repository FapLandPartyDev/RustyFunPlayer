# Installed horizontal workspace on NixOS

Independent review passed the installed `760104c` orientation and live-motion
checkpoint on booted NixOS as UID 1000. Source, package and all 22 installed
fixtures were verified. The only source overlay selected the orientation
subtest without changing the application or exercised fixture. The ELF
SHA-256 was `a6c99d59c5c640c71fca0d6f260144ec301af9afee03aebdd192d6c332377192`.

The matched MPV and expanded L0 workspace was fully painted at 1200×410.
The 580-pixel cards and 31-pixel footer agree with the authenticated original
1.32.1 capture. Vertical and horizontal state, collapse and restart all
passed. Real mpv playback and the kernel PTY stayed active during rotation.
The horizontal heatmap issued one exact seek to 15 seconds. The independent
SR6 emulator accepted all 22,722 TCode commands at the original timing.

See the [full audit](report.json), [matched GPUI capture](horizontal-mpv-and-l0.png)
and [original capture](horizontal-original-1.32.1.png). The earlier
[compact paint failure](../ab-f1f1bf6-nixos/compact-report.json) and remaining
General controls and visual scope are open.
