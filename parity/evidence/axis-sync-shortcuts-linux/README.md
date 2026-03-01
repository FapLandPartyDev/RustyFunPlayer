# Independent native Sync shortcuts review

Scoped PASS on the frozen selector ELF with SHA256
`b2d8f295b9f176126129e75df8c7637c14826c8b01669979401739c8fa4d2c55`.
The reviewed behavior covers the four original Sync actions, the new target
selector and Clear, and preserved numeric C# registrations for the tested names.

The original registers per-axis start and cancel with a nullable DeviceAxis
setting and an explicit Clear control. The candidate uses the same canonical axis
names, leaves a cleared target inert, and handles both scopes on the playback owner
through the shared sync engine. Older port profiles with explicit numeric values
still route to their C# handler. The original registry reserves an already
registered name, so a new null all-axis action belongs to the native catalog.

Real X11 interaction selected L1 from a six-axis menu. The compact row extends
across its dialog, with an adjacent right-side Clear control. The Clear test
saved a null target on normal exit and verified it after a second native launch.
The previous exact build's collapsed-field capture is retained.

Independent real paused mpv and serial PTY checks exercised all four actions
before and after restart. Starting or canceling one axis changed only that axis's
easing state. Starting both eased both axes, and canceling both immediately sent
their exact target. Wire audit verified all 154,068 raw bytes across 2,568
complete frames. L0 and L1 remained between 3200 and 6799 throughout; the other
four axes remained exactly at 5000. The independent SR6 emulator replayed all
15,408 commands at captured timing and reached exact targets on all six axes.

Both unchanged C# numeric callbacks received exact IEEE -0.0 and 0.5 on the
previous port and final ELF after a real Serial gesture, completed the ordered
barrier, and preserved the actions on exit. Prior evidence records the original
candidate's swallowed cancel callback. Strict Clippy and the numeric
compatibility unit test passed on the candidate changes.

The test uses an X11 virtual display and kernel PTY. Windows pixel comparison,
physical hardware, installed NixOS and full release parity were outside the
scope of this review.

The integrated build also passed the maintained mpv/Serial test across restart.
[Integrated results](integrated-tests.txt) · [Executable digest](integrated-app.sha256) · [Independent traces and fixtures](independent.tar.gz)
