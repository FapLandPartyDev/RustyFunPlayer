# Serial TCode v0.4 with native mpv

Independent Linux workflow review passed on executable SHA-256
`639ca37c3c4b37350ec2cd60e600ad74d20ffb12d22ca50e6d217fced4168231`.
The user enabled cubic moves through GPUI and the setting survived shutdown.
The connection sent one D1 query. A fragmented reply arriving inside the
negotiation window enabled cubic motion after the first linear move. An old
version, a silent peer and a late reply used linear interval commands. A
seek superseded during negotiation contributed no motion.
[Independent handshake](independent/final-handshake-synchronized/results.json) ·
[Late reply](independent/final-handshake-late/results.json) ·
[Disconnected settings](cubic-checked.png) · [Connected settings](cubic-connected.png)

Real mpv drove PCHIP and Makima through a Linux PTY. Each capture contained
six moves, including five gradients. Step produced six linear moves. The
original pinned Tempest TCode v0.4 parser and axis implementation verified
every command and final target. A separate speed-limited PCHIP run covered
20,184 firmware samples within the 3,000–7,000 position range and below the
2,000 position-code-per-second limit.
[PCHIP](matrix/v04-pchip/firmware.txt) · [Makima](matrix/v04-makima/firmware.txt) ·
[Step](matrix/v04-step/firmware.txt) · [Sample extrema](sample-extrema.json)

The initial candidate exceeded the 400-code/s startup limit from the
device's normal center. An active prior move also caused overshoot. The
corrected connection uses a linear first move and sets its duration from the
worst possible starting position. The pinned firmware passed starts from
both endpoints and the center, plus a pre-existing move inside the range.
The first correction still produced overshoot in a deliberately retimed
24/25ms replay. The final build's 1,200-baud timing model kept that move
linear. The unchanged firmware stayed at or below 6,879 in the actual
capture and all three synthetic 24/25/26ms replays.
[Failed startup and timing traces](initial-failures) ·
[Corrected startup replay](independent/final-start-v04/replay.txt) ·
[Corrected timing replay](independent/final-timing-1200/replay.txt)

The scoped pass covers the modeled Linux PTY and host-compiled firmware.
The same executable also passed the original OpenFunscripter peer and the
native C# media-control regression. The independent SR6 emulator accepted
all 21,702 legacy commands from that run and all 36 commands from the
separate six-axis linear PolledUpdate regression.
Physical controller timing, longer stalled UART/USB delivery, installed
NixOS and cross-platform runtime, other PolledUpdate outputs and matched
private-release visuals remain open.
