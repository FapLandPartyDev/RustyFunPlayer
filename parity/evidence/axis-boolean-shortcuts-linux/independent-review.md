# Independent native axis boolean shortcut review

**Scoped pass** on the executable with SHA256
`2640d287b4d41b0acee161f6201a90d53c95e820ff102695b25e4c98d8abd072`.
The public MIT 1.32.1 shortcut names and labels match. The native editor exposes
a nullable target and a boolean checkbox for targeted settings, and a single
`Lock axes` checkbox for the all-axis setter. At 96 DPI in the reviewed X11
window, the long `Update motion providers without script` label remained
visible on one row, with the target selector and clear control above it.
A native click changed each checkbox and the setting saved as the expected
typed value after normal exit. [Targeted editor](dialog/targeted-long-checked.png) ·
[All-axis editor](dialog/all-locks-checked.png) · [Saved inputs](dialog/settings-receipt.json)

Six real mpv/Serial sessions exercised all nine target flags with both explicit
booleans and checked the saved states after each normal exit. The mixed lock
mask `110000` became `001111`, then explicit true locked all six and explicit
false unlocked all six. Native link assignment selected the L0-driven script
over L1's contrasting direct script, and toggling priority restored the
direct script. The explicit flags and their trailing seek produced the
expected contrasting motion on L0 and L1. Null and unavailable targets left
unrelated settings and later actions intact. Two ordered inversion toggles
left L1's inversion unchanged, and the three provider toggles plus the link
toggle independently persisted. A final launch and close preserved them.
[Phase receipts](native/receipts.json)

An independent real mpv/Serial Polled fixture kept all six axes at a paused
clock across inversion changes. Explicit true and false sent only
`L04100I5000` and `L05899I5000` respectively. Repeating each same value and
changing only locks emitted no additional packets. The following seek
published six fresh exact segments, and restart repeated the same 14
commands. The first Polled capture had 28 commands, below the replay
harness's 31-command minimum, so a third real launch added another 14.
The independent raw audit matched every byte of the fixed and both Polled
captures. Pinned independent SR6 replay accepted 2,094 commands at captured
timing, with all six final targets exact. [Wire audit](wire-audit.json) ·
[Fixed replay](fixed-sr6.log) · [Polled replay](polled-three-sr6.log)

All 15 same-name numeric C# callbacks ran in order on both predecessor and
candidate with the same exact IEEE values. The persisted settings retained
those bits, including signed zero. [Managed receipt](legacy/receipt.json)

Link priority inherits the established Linux link-controller behavior of
preserving a direct script when priority is requested without a link target.
The public 1.32.1 reload path can clear that direct script; equivalence for that
edge on the original runtime remains open. Matched live Windows visuals,
separate provider-generated motion trajectories, physical serial hardware,
and installed NixOS for this revision remain outside the scoped verdict.
