# TCP and Pipe timed TCode on native Linux

Scoped independent review passed on ELF
`9a10a9b4640a856b7fc472a95e295127ddaff24600f83146e4d2f8d3e3d500a1`.

The native Update settings selected PolledUpdate and saved 50 ms of additional
duration. The TCP and Pipe fixtures used real mpv with a three-move sequence
across two connections. Both sent exact 6,799, 3,200 and 6,799 stroke codes
with I2050. A fresh connection was silent until a new observed segment. The
pinned Tempest firmware accepted both recordings. Existing TCP/Pipe FixedUpdate
and negotiated Serial cubic regression fixtures passed on the same build.

The independent .NET 10.0.15 read-only `NamedPipeServerStream` peer also
received the exact moves, closed while idle, auto-reconnected, and saw clean
EOF on tab removal. An independent TCP first-write gate verified that a seek,
axis disable and range adjustment withdraw queued motion before its first
byte. The first implementation did send the old command after an axis
disable. The corrected implementation was silent until permissible motion
resumed. In the narrowed range test the next exact command was L02642I2050.

The TCP speed test started and reconnected from an unknown device position.
The independent Tempest replay from 0, 5,000 and 10,000 stayed within 3,000
units per second. Physical controller timing beyond local I/O, prolonged
network buffering, installed NixOS and other OS runtime evidence remain open.
