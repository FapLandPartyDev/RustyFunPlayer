# Unavailable Looping Script shortcut

The public 1.32.1 shortcut assigns the new file path. The reader returns an empty result for a missing file, so the provider clears the script and stops advancing its last value. The shortcut runner proceeds to the next action. This comparison uses the pinned Windows source. [Provider](../../../reference/upstream/Source/MultiFunPlayer/MotionProvider/ViewModels/LoopingScriptMotionProvider.cs#L29) · [Reader](../../../reference/upstream/Source/MultiFunPlayer/Script/IScriptReader.cs#L54) · [Shortcut runner](../../../reference/upstream/Source/MultiFunPlayer/Shortcut/IShortcutActionRunner.cs#L138)

The sealed `e2546df` Linux executable reproduced the bug on real mpv and kernel Serial under X11. The missing-file shortcut skipped the next seek. During the final 2.996 seconds, L0 and L1 stayed at `3200` while the old R1 loop continued alternating between `3200` and `6799`.

The rebuilt x86-64 Ubuntu Release executable passed the same workflow. The next action sought to 20 seconds and drove L0 and L1 to `6799`. R1 held exactly `6799` in 126 recorded frames over 1.278 seconds. Restart opened the persisted unavailable path with R1 at its neutral `5000`. A valid replacement then drove L0, L1 and R1 to `3200`. The raw PTY bytes match the timestamped capture, and the pinned SR6 emulator replayed all 5,982 commands at recorded cadence and reached all six final targets. All 93 core tests passed, including an exact zero sample retained after switching providers.

The archive records the exact executable hashes, source patch, fixture, raw wire captures, persisted settings and test logs. Its initial-attempts directory keeps the run with a skipped source patch and the subsequent run with an incorrect restart assertion. The final build compared all 3,262 tracked Cargo and Rust inputs byte for byte before compiling.

Installed NixOS execution and physical-device testing for this revision remain open. The Linux release gate still reports 2,205 missing or unverified requirements.

[Regression archive](runtime.tar.gz) · [SHA-256](SHA256SUMS) · [Maintained fixture](../../../tools/gui/smoke_provider_shortcuts_x11.py)
