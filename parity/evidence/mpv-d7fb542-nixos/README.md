# Installed mpv and Serial at d7fb542

**Scoped PASS.** The installed package ran as UID 1000 on booted x86-64 NixOS using QEMU software emulation. Independent review matched all 917 package source files to commit `d7fb542` and verified the installed executable. The run exercised real mpv controls, exact seeks, script drop and reload, recursive libraries and group changes, motion controls, joined serial reconnect, and a fresh application restoring its settings. [Independent review](report.json)

The independent SR6 emulator replayed 89,507 frames and 537,042 commands at their recorded arrival gaps. All six final targets matched. The captured serial bytes matched the JSONL, and the 837-byte mpv command stream matched all sixteen expected commands. [Replay console](independent-emulator.log) · [Capture checks](independent-capture-validation.json)

Auto-home reached its expected target in this guest. The observed pause-to-target interval was 10.404 seconds, so configured one-second latency and physical-device timing remain open. A later shortcut fixture in the same run encountered a stale X11 window handle. The complete guest suite and matched original visuals remain open.
