# Installed NixOS shortcut and companion view

The focused x86-64 NixOS check passed both workflows under UID 1000 with the package `/nix/store/x0k7v6k8fw9q2kf71isl0h5y522k0rqf-multifunplayer-0.1.0`. Independent review matched all 905 application source files to the frozen tree. Its sole application difference from `9a80973` is the bounded native plugin compile deadline raised from 90 to 180 seconds. The packaged .NET 10.0.15 helper and all 32 managed sources match the native helper. Executable SHA-256 `b08b17062a814e779d9e77b25678c2c0e23bb3e882d5b7b4730759970982b781`.

The shortcut workflow captured RESET from the PTY, invoked the unchanged C# numeric action and produced `L0=3200`. It restored the exact persisted argument and disabled state after a process restart. Independent review verified 29,483 complete frames, with exact zero seeks in both mpv IPC sessions. The independent SR6 emulator passed all 176,898 commands. Trace SHA-256 `7dedfadc31e1b09dd6c4051c539346a131ec081f600225c3f7a14ffc781f9d2c`.

The unchanged author C# and XAML loaded in GPUI and copied exact L0 targets `3200` and `6799` to L1. Disconnect stopped forwarding while the source changed, reconnect resumed forwarding, and recompile restored the view to Disconnected. The independent SR6 emulator passed all 127,662 commands. Trace SHA-256 `6d123922a22bd8c2c6cd7c2454be7feee4e2764bc19dca5c9b5e2cde3a6c8575`.

The guest harness recorded both 500 ms transitional paints as unobserved. It still required every steady state and motion assertion, and the separate host test requires the transitional screenshots. The focused guest result is `/nix/store/jwi96jy1mvmvdmz6749g0g6cb6vnany5-vm-test-run-multifunplayer-native`. Full NixOS acceptance for later revisions and native Windows/macOS visual matching remain open.
