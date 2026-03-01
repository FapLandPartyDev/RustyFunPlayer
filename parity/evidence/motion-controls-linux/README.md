# Native Linux motion controls checkpoint

Built the current Rust/GPUI executable with the recovered Nix toolchain. Ran it in isolated X11 sessions on Linux with the packaged runtime libraries, native mpv 0.42.0 and a kernel PTY. The release and booted NixOS gates remain open.

The focused probe checked focus before editing, an unfocused scroll followed by a focused wheel step, a held button, outside release, normalized target stepping and persisted raw values. A separate reviewer repeated the probe and checked that closing and reopening a popup cancels the hold.

The serial run exercised the GPUI controls, live mpv playback, script drop, editing output ranges, inversion, a zero-speed freeze, pause with edited auto-home settings, disconnect/reconnect and saved settings after restart. L0 held one exact code across 22 observed frames while inversion requested a different position. It reached the exact home target 1.042 seconds after pause, with a 0.5-second delay and a 0.5-second movement. All 4,206 captured commands passed the independent SR6 emulator.

The original repeat delay is 500 ms. The port uses a fixed 33 ms repeat interval. The initial native launch needed the runtime library paths that the Nix package wrapper normally supplies. An earlier popup render approach left the input stuck, so the final implementation renders the controls directly in the overlay and reads focus when painting the underline. The final source and binary hashes are recorded here. Current script reload uses the selected file and still needs repository search and link handling.
