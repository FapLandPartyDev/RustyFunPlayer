# Independent MPV compact card and Unix IPC review

**Scoped pass** on exact GPUI ELF `b807fd1d332a40b65ab4736d9f5349d40257ce2411b56a5b7e9378a829fcd8cb`. Both runtime hashes and all five source hashes matched the frozen base-plus-patch reconstruction. The review used private files and X11 displays.

## Paired native visual result

The original uses a two-row Executable and Arguments body with two right-hand 24-unit mini actions (`reference/upstream/Source/MultiFunPlayer/MediaSource/Views/MpvMediaSource.xaml:89–151`). The settled expanded Linux and Windows frames both measure **600×545 at 96 DPI**. The former 36-pixel Linux height excess is gone. Both right-hand buttons use the original measured (113,135,146) accent and black glyph pixels. Inner regions have 5.583 maximum-to-minimum luminance contrast in both frames. The empty Linux Executable field matches the original's empty visible state. Authenticated original SHA-256 is `e354616173287a855851792e42927b07d03c29c5ed4c9cd52b7265bd9ca97f77`.

The native underline starts and width match within one pixel. Its vertical positions are y156 and y190 versus original y160 and y195, and its stroke is (138,138,138) versus original (118,118,118). Font rendering, shadows, caption and minor control treatments still differ. The first mini action deliberately uses an IPC cog for the native Unix socket instead of the original Windows bootstrapper download icon. The card retains Set path and the native launch argument input. The paired judgment is limited to this default-theme MPV pane. See `final/native-expanded.png`, `windows-original.png`, `geometry.json` and `final/comparisons.json`.

## Native endpoint edit and persistence

A fresh profile initially referenced a healthy real mpv on one socket. A second independently started, paused real mpv used a different media and a different Unix socket containing spaces. Native edits changed Arguments and supplied that second socket in the centered IPC dialog after a settled blue focus border. Auto-start and Auto-connect were disabled to isolate the manual workflow.

Play and Pause from the native dashboard affected only the newly selected external peer. The previous peer remained paused, so incorrectly attaching to the previous endpoint could not satisfy the test. The IPC action remained disabled while the connection was active. Both apps exited normally, and the intended socket, exact argument text, expanded state and two disabled automatic flags saved correctly. Cold restart displayed the same compact card and restored endpoint, and the same real Play/Pause checks passed while both external processes still ran. See `final/`.

## Initial negative and limits

Initial exact ELF `24095b9811dafcb303cbf129858e7958054726bdc36f6522999d0539843b77f8` restored the height but placed near-black glyphs on near-black mini-action fills. Both measured contrast ratios were 1.104, obscuring the controls. Its settled comparison is retained in `initial/` and `initial-retry/`. The first two-peer fixture used the standard 30-second readiness default for its deliberately 17-second decoy and sent text before a focus witness. The revised fixture passed on the same initial ELF and on the final ELF. Both initial attempts remain recorded.

This review covers the default-theme compact pane and the real mpv Unix-socket workflow. Additional palettes, the separate native file chooser, installed NixOS, and overall visual acceptance remain outside this review.
