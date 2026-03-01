# Delayed source connections across Serial Advanced dismissal

The native GPUI application passed both delayed MPC response orderings. The
first HTTP reply was released either while the separate Serial Advanced popup
was open or immediately after Escape. Each connection reached the dashboard,
painted its later 20-second position and delivered exact L03200 and L06799
through a Linux kernel PTY. When the loopback peer returned HTTP 503, the
dashboard painted red Disconnected and cleared the playhead in 115 ms and
141 ms. The test profile disables auto-home. Serial kept exact L06799 after
disconnect and closed with complete frames.
[Timing and output results](results.json) · [Validation archive](validation.tar.gz)

The frozen earlier executable reproduced both failures against the same
shared connection callbacks. Releasing the response while the popup was open
left the closed popup attached to source teardown. The dashboard stayed
Connected through HTTP 503. Releasing the response just after Escape left
the app Connecting. A separate local VLC API 4 fixture reproduced the stale
Connected state for the VLC completion. The no-popup calibration correctly
retired MPC and retained its configured exact Serial output.
[Preserved negative controls](controls.tar.gz)

The TCP, VLC, Internal, media-server and Web connection completions now carry
the desktop window captured when the task begins. They share the handoff to
the media observer, whose disconnect callback requires that window.

The fixed application also passed the local VLC API 4 overlap test with an
isolated Secret Service vault, the maintained MPC Endpoint shortcut workflow,
and the Internal playlist and Serial shortcuts. The vault used a synthetic
test password. The archive keeps the earlier VLC playlist-fixture error and the
run that reached all lifecycle states before encountering the missing vault
on exit. Independent timed SR6 replay accepted 19,770 commands from the five
passing cases and reached the exact target on all six axes.

Both current first-party crates were linked with warnings denied against
frozen dependencies whose source inputs are unchanged. The validation applies
to this isolated native binary. Canonical integrated Cargo and installed
NixOS, physical Serial, and overlap testing for the media-server and Web
callbacks remain open. [Build provenance](provenance.json) ·
[Source hashes](source.sha256) · [Archive checksums](SHA256SUMS)
