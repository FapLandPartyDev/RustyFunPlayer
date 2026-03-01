# Independent native axis-toggle shortcut review

Scoped PASS on exact Linux executable SHA256
`2a4be3ed33d15bc96c101966993147a37a24586ad03408667451355250064a41`.
The five names and the nullable Target axis match the public MIT action
registrations in `ScriptViewModel.cs`. The existing owner operations supply the
lock, inversion, speed-limit, auto-home, and in-script auto-home changes. The
target must resolve to an axis configured for the current device. The owner
reads each current value when processing the action, which preserves order in a
sequence that toggles the same value twice.

Native X11 runs through real mpv and a Serial PTY passed the maintained fixture
and a separate extension. Inversion changed only the targeted L0 output, and
L1 persisted the four requested settings on normal exit. The extension
verified a null target, an unavailable target, two consecutive toggles, their
ordered seek, and the unchanged L0 speed-limit and auto-home settings. Both
JSONL traces reconstruct their raw bytes exactly. Every frame is newline
terminated with six ordered commands. All values stay inside 3200–6799, and
the unused four axes stay at 5000. Pinned independent SR6 replay accepted
2,496 commands at captured timing and reached the exact final six-axis
targets in both runs. [Wire audit](wire-audit.json)

All five same-name legacy numeric C# callbacks executed in order on both the
predecessor and candidate. The values retained exact IEEE bits, including
negative zero, in the callbacks and persisted settings. The first independent
fixture omitted a required persisted binding field and is preserved alongside
the corrected run. [Managed receipt](legacy-corrected/receipt.json)

This scope checks the action routes, resulting inversion motion, setting
changes, and compatibility with the exercised legacy bindings. It leaves
matched Windows visuals, speed-limit and home trajectories beyond their
existing owner tests, and installed NixOS testing of this revision open.

The same executable passed the real OpenFunscripter peer workflow, including native C# media controls, Serial, and restored settings after restart. The SR6 replay passed all 11,352 commands. All 280 active Rust workspace tests passed, with 16 opt-in cases ignored. [OpenFunscripter results](ofs-regression.txt) · [OpenFunscripter trace and captures](ofs-regression.tar.gz) · [Workspace tests](workspace-tests.txt) · [Independent review artifacts](independent.tar.gz)
