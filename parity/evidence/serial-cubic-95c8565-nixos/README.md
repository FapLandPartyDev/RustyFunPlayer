# Installed Serial source-clock failure on 95c8565

The booted NixOS package ran as UID 1000. Negotiated cubic and v0.3 fallback
both failed the exact six-move gate. The captured ELF SHA-256 was
`37dbeaf1c3726a62d47c0b6b033bcc5ab857ebb6dacdbebba94153c98da3e19f`.
The version query succeeded in each run. Real mpv supplied about 30 clock
observations in every expected interval. The cubic run missed two moves and
delivered one after the corresponding observed interval. The fallback run
also missed two moves and delivered one more than two seconds late.

The trace timestamps record the paired mpv IPC observation and PTY read.
They establish what reached the peer and when, with missing internal
scheduling stages. The independent reviewer separately reproduced a cause
on the installed ELF by blocking the Serial read while ordinary clock
correction discarded the pending move in the same observed interval.

The overall guest result is FAIL. Compact painting and linear Serial passed
as separate subtests. This evidence remains attached to the failed
predecessor when a newer package is tested.

Independent review matched all 942 package files and 22 GUI fixtures to the
frozen source. The six [compact captures](compact/paint.json) are fully
painted, including the lower edges that were blank in the prior run. Expanded
MPV retains the 36-pixel IPC row difference. The exact 36-command linear
TCode stream repeated the six-axis target groups with I5025 across restart.
Its independent SR6 replay passed.
