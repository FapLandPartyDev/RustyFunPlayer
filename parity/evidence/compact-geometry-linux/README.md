# Compact desktop geometry and native window sizing

Independent X11 geometry review passed on executable SHA-256
`1dcdd00e50985b090dec6d8193550ca1320fe960b1434299464a36c187da3757`.
The clean profile opened at 600×408. The application grew and collapsed
through all states without a manual resize. Its 578-pixel card interiors,
idle row edges, and 600×538 L0-expanded geometry matched the authenticated
1.32.1 Windows captures. MPV expanded to 600×581, including the native
36-pixel IPC endpoint row. A separate prototype test retained a manually
chosen window height.
[Independent report](report.json) · [Window sizes](native-states.json) ·
[Idle](idle-natural.png) · [L0 expanded](l0-expanded-natural.png) ·
[MPV expanded](mpv-expanded-natural.png)

The same executable passed actual mpv playback, play and pause, heatmap
seeks, file drop, script groups, motion controls, Serial output and
restart. The independent SR6 emulator replayed all 37,573 commands.
The negotiated cubic workflow also passed against the original Tempest
parser and motion implementation.
[Fixed Serial replay](mpv-serial-replay.txt) · [Cubic replay](cubic-replay.txt)

The original OpenFunscripter peer and unchanged C# control fixture passed
on the same executable. The SR6 emulator replayed all 20,118 commands.
[OpenFunscripter replay](ofs-serial-replay.txt)

Overall visual parity remains open. The title bar, MPV controls and
endpoint layout, card rendering and missing controls still need work.
The installed NixOS geometry run and other native desktop backends require
separate validation.
[Previous visual failure](prior-failure.json)
