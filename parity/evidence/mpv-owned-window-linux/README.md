# Native media playback after closing Serial Advanced Settings

The native GPUI app preserved real mpv and Serial playback across eight
Advanced Settings dismissals. Serial 0 stayed connected to a Linux kernel PTY
while the popup edited disconnected Serial 1. The test straddled Escape with
real mpv play and pause commands, switched the audio file, and sought to
20 seconds. The next filename, script and playhead painted for each visit.
The two files drove distinct exact L0 plateaus, 6199 and 6799. The app also
painted mpv's normal disconnect and closed the PTY cleanly.
[Raw timing and results](results.json) · [Build provenance](provenance.json)

The earlier binary failed twice. The peer reached `second.wav` and 20.0
seconds while the app stayed connected on its last `first.wav` frame. Its
mpv observer closed early and Serial emitted 2,540 further L03200 frames. The
earlier binary and the integrated base have a byte-identical shared watcher
source. A separate calibration used the real file replacement without opening
the popup and reached both expected Serial values.
[Preserved controls](controls.tar.gz) · [Source hashes](source.sha256)

The shared watcher now uses the Player entity for media state and script
updates. mpv connection completion and source shutdown use the window
captured at task creation. The original protocol records every exact seek
value. The validation includes an initial audit failure caused by assuming
that a later query would always see exactly 20.0. The successful audit checks
the initial 20.0 notification and the exact subsequent position when mpv
advances the decoded audio frame.

Maintained native mpv Auto-connect with the Arguments shortcut and the
Internal playlist, repository, and Serial shortcuts passed on the same
candidate. Independent SR6 replay accepted 34,410 timed commands from the
owned-window workflow and 13,668 from those two maintained cases, reaching
the exact target on all six axes in each replay. All 80 UI tests, strict
Clippy, Rust formatting and Ruff passed.
[Native traces and quality logs](validation.tar.gz) · [Checksums](SHA256SUMS)

This checkpoint covers UID 1000 on native x86-64 Linux. Installed NixOS for
this revision, physical Serial hardware and matched Windows visual states
remain outside its evidence. The other source completion callbacks that
derive their window from Player still need overlap tests.
