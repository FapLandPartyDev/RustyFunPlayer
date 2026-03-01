# A–B loop restart acknowledgment

The independent Linux review passed on executable SHA-256
`bc6a37aa25b15a2f10a5430598dcd574689e932a093df17868415114b47281ca`.
Real mpv passed standard and 6.0–6.5-second loops, Auto-skip, chapter
repeat, automatic clearing after an out-of-range seek, and explicit Clear.
[Real mpv wire](real-mpv-wire.jsonl) · [Subsecond mpv wire](real-narrow-wire.jsonl) ·
[Active loop](active-loop.png)

Controlled mpv IPC observations repeated a rounded paused position at B.
The port waited through all four observations, resynchronized its paused
clock when the peer returned to A, and issued exactly one new seek when
playback crossed B again. Clear canceled a pending restart.
[Paused result](subsecond-result.json) · [Controlled wire](subsecond-wire.json)

A separate controlled playback case delayed an old B-side progress
observation until after the restart request. The predecessor misidentified
that sample and sent an extra seek. The corrected build waited for an
actual return to the A side or a valid seek observation inside the loop.
[Predecessor failure](predecessor-result.json) · [Failed trace](predecessor-wire.json) ·
[Corrected result](delayed-result.json) · [Corrected trace](delayed-wire.json)

The previous installed NixOS checkpoint recorded 69 requests to seek to A
during its failed AB exercise. Verification of this correction in a new
installed guest remains open.
[Installed failure](../serial-polled-f599c2e-nixos/README.md)
