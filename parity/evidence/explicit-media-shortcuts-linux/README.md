# Explicit media control and Auto Skip

Independent functional review passed on native ELF SHA-256 `c6c6661b09e7adb9478ad05e54e11eace72d44f17cbac2f8a8c352a4705aa1a0`. The original public 1.32.1 action and scheduling code informed the tests. [Independent report and all raw traces](review.tar.gz) · [Maintained regressions and isolated patch](maintained.tar.gz)

- Repeated Play/Pause matching the observed state produced no duplicate command. Unicode paths, including literal quote and backslash characters on Unix, reached real mpv and loaded their adjacent scripts. Triggering an unset path left playback connected. The managed C# route retained its existing command encoding and passed real mpv regression tests.
- A grouped Internal Load, Speed and Play started the first item of an idle playlist. Selecting an existing item preserved the list, Previous returned to the first item, and an unrelated path replaced the playlist. The separate paused and playing motion targets appeared on real PTYs.
- Auto Skip used exact positive and negative shortcut offsets, including the stored positive value after restart. Disabling before a later load suppressed its skip. Disabling after a skip was already scheduled preserved it. Typed manual input displayed and snapped to tenths. The exact outgoing seeks included 9.2530, 7.8750, 3.0000 and 5.7000 seconds.

The reviewer replayed all eight PTY captures at their recorded timing. The pinned SR6 emulator accepted 25,218 commands and reached the exact final targets on all six axes. The isolated build passed strict workspace Clippy and 304 workspace tests, with 16 opt-in tests ignored. Early failures in popup sizing, grouped Internal Play, unset mpv paths and a migration test based on the previous offset rule are preserved.

Exact comparative media editor layout, empty-item Web navigation at runtime, installed testing of this revision and third-party plugin coverage remain open. [Checksums](SHA256SUMS)
