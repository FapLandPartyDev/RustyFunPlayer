# Native Linux matrix for 09fcd1e

Ten scoped native workflows passed on sealed commit 09fcd1efa2125a25b7064088e55c9f0d8f02e08d. Nine passed their first run. Script-drop timed out before finding the main window and passed one retry using the same fixture and executable, with a passive X11 observer. The initial matrix exit remains 1. The startup timeout cause is undetermined.

| Workflow | Result and checks |
| --- | --- |
| Settings migration | Desktop v1, original General, and original Internal profiles passed initial launch and restart, exact source backups, imported controls and the configured widths. |
| Original outputs | Imported indexed and ordered Serial, UDP, TCP and File settings. Verified exact private backup, safety arming, whole-frame TCP playback and restart, and exact migrated CSV values. |
| Static repository | Live discovery, static index creation, stale snapshot isolation, explicit rebuild, restart reuse, and missing-index recovery produced the intended exact Serial plateaus. |
| Script drop | Actual Xdnd batch and single-file gestures handled invalid/unavailable axes, assigned the correct scripts and preserved unrelated axes. Explicit PASS on the instrumented retry. |
| File recording | The folder path fallback worked without a desktop portal. Funscript and CSV output finalized across stop/shutdown and retained settings after a clean Serial PTY close. Both recorded files have 158 independently checked samples. |
| Indexed TCP and Pipe | Both native peers observed separate axis ranges. Removing a live target stopped only that peer, a re-added target reused a fresh index, and both targets worked again after restart. |
| Fixed UDP | Observed actual loopback datagrams through device/offloaded timing changes, axis enablement, exact playback targets and persisted endpoint settings. |
| Polled TCP and Pipe | Each connected and reconnected peer emitted the expected three frames, with exact 2050 ms moves, no periodic paused output, and no duplicated reconnect frames. Timing settings persisted. |

The application ELF and launcher matched their recorded SHA-256 digests. All 3,351 recorded production source inputs independently matched the exact Git blobs. The maintained test fixtures came from the exact commit via Git archive. The matrix ran sequentially on X610–619 under Xvfb, Openbox and the native GPUI executable. X613 was free before its only retry. All owned display locks and sockets cleared. Actual mpv, TCP and UDP loopback sockets, Unix-domain Pipe sockets, and kernel Serial PTYs supplied playback and wire evidence. The complete first-run matrix, retry trace, fixture, two final recording files, raw captures and screenshots are preserved.

The wire audit independently rebuilt raw Serial bytes from the JSON lines, checked chronological frame order and exact sampled values, and validated both PolledUpdate sequences as L06799I2050, L03200I2050, L06799I2050. The audit's initial check incorrectly rejected I0 for immediate initialization commands. The corrected signed interval range admits valid I0. The pinned, unchanged EroScripts SR6 emulator accepted 59,599 timed commands in 11 captures and reached every tested final target.

Scope is the native Linux X11 development build with local protocol peers. These receipts do not establish installed NixOS, aarch64, physical device, or full visual parity.
