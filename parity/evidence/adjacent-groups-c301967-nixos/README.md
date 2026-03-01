# Adjacent script groups in booted NixOS

The installed `c301967` package completed the flake's native runtime check on x86-64 NixOS under QEMU and X11 with lavapipe. The test ran as the ordinary `mfp-test` user, UID 1000. The module granted that user dialout membership and excluded the unrelated user. The independent audit matched all 877 package inputs and the three test driver files to the scoped Git commit by content and mode. [Source and wire audit](audit.json)

The native GPUI, real mpv and kernel PTY test exercised nine distinct transitions for initial groups, independent replacement, edited reload, cross-axis switching, switching back, and mouse and keyboard restoration after Clear. The test also verified playback and limits, output reconnect, persistence and normal shutdown. The captured 55,527 frames and 333,162 commands matched the reconstructed raw bytes. The independent SR6 emulator replayed the entire capture over 634.71 seconds and reached all six exact final targets. [Guest capture](repository-groups-menu.png) · [Emulator receipt](emulator.txt)

The software-emulated guest completed the test in about 953 seconds. The nominal one-second auto-home observation took 6.32 seconds in that environment. The receipt establishes the exact eventual target under guest load. Physical device timing and later code revisions remain open for native hardware validation.
