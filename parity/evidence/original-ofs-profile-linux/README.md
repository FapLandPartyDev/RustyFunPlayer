# Imported OpenFunscripter profile and Serial playback

The native GPUI application imported an original-format ConfigVersion 44 profile
as UID 1000 on x86-64 Linux. It used the saved OFS URI, force-seek setting and
retry interval to attach to the unchanged OpenFunscripter 3.2.0 Linux AppImage.
The application opened the imported Serial port through a kernel PTY and
preserved its baud rate, output range and fixed-update settings. Both sessions
closed normally, produced PTY EOF and saved valid settings. The original
configuration and its private backup remained byte-for-byte identical.
[Build provenance](provenance.json) · [Source hashes](source.sha256)

Closing Serial Advanced Settings had stopped desktop playback updates while
motion continued. GPUI resolved Player's weak visual handle to the most recent
window that read it, which could be the native popup. The desktop playback
watcher, shared source scanner and relevant source lifecycle callbacks now update
their originating window. OFS protocol events that only update state use the
Player entity directly.

The GUI painted the inherited 7-second automatic seek. It then completed five
manual seeks across initial import, automatic reconnect and profile restart.
The timestamp audit matched each exact WebSocket request and the original
peer's single-precision acknowledgement to the painted seek and five successive
exact L0 frames. All 1,431 packets matched the raw capture and remained between
L03200 and L06799. Timed replay of all 8,586 commands through the independent
SR6 emulator reached the exact final target on all six axes.
[Timestamp audit](results.json) · [Validation archive](validation.tar.gz)

The same regression failed on the earlier binary. OFS acknowledged 7 seconds
twice, while the display still showed its initial position. A diagnostic run
also showed that actual L03200 and L06799 could be reached while the playhead
stayed at the left edge. The controls archive preserves both findings and the
first shared-build UI test that linked a stale adapter and accepted port 65536.
A forced compile of both packages from the same worktree passed all 77 UI
tests, four OFS adapter tests and strict Clippy. Rust formatting and Ruff
passed. [Failure controls](controls.tar.gz) · [Archive checksums](SHA256SUMS)

Booted NixOS installation for this revision, physical serial hardware and
matched Windows visuals remain open. The shared media watcher and other source
connection completions still using dynamic Player window lookup require their
own popup lifecycle checks.
