# Installed TCode gesture retirement and restart

The shared-store NixOS guest registered and ran the exact `e49e138` application and native C# helper as UID 1000. The focused test used the maintained `da66c3f` fixture with independent first-session Hold retirement and restarted Axis Offset retirement. Both Serial and UDP passed threshold, release, click, hold, typed Drive and typed Offset, including signed zero and exact saved settings. [Package and fixture provenance](source.txt) · [Registered Nix result](result.txt) · [Guest lifecycle](guest.log.gz)

| Transport | Hold disconnect observed | Hold minimum | Restarted Offset armed to disconnect |
| --- | ---: | ---: | ---: |
| Serial | 7.301978882 s | 8 s | 12.082355437 s |
| UDP | 7.318940535 s | 8 s | 9.867999702 s |

Neither transport delivered the retired Hold action during the observed wait through its deadline. Neither delivered another Offset action in the 450 ms after the disconnected state became visible. Both restarted with the same 80 shortcuts. UDP negotiated fresh loopback ports and did not retain outgoing datagrams. [Independent Serial checks](serial/review.txt) · [Independent UDP checks](udp/review.txt)

The Serial fixture captured 36,013 frames. Both the binary record and timed JSONL trace represent the same 216,078 commands. The unchanged SR6 emulator accepted every command at its original timing, reached the exact targets on all six axes and returned exit 0 on direct replay. The first replay wrapper reported exit 143 after printing the same result. [Raw Serial bytes](serial/serial-wire.bin.gz) · [Timed trace](serial/serial-wire.jsonl.gz) · [Direct replay](serial/replay.txt) · [First replay](serial/replay-output-before-signal.txt)

The [earlier four-second fixture run](../installed-plugin-e49e138/README.md) remains historical evidence. This result covers the focused installed package and gesture workflow.
