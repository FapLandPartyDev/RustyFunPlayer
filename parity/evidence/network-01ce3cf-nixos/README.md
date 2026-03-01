# Installed TCP and UDP FixedUpdate on NixOS

The independent review passed application commit `01ce3cf` in a booted x86-64 NixOS guest. Both workflows ran as UID 1000 through the installed package. The reviewer matched 938 frozen application inputs to Git and 917 package sources to the frozen inputs. The unwrapped executable SHA-256 is `abb32c517160820791d3bf6b742d1829bb6c220be5b597c2dfcf8a51b27ad6f7`. [Review](report.json) · [Source binding](source-binding.json)

Real mpv supplied motion to both transports. TCP reached L0 targets `3200`, `6799` and `3200` across two connections. Closing the receiver's write side triggered automatic reconnect and normal app shutdown closed the second stream. UDP sent exact L0 values, omitted the disabled axis and stopped sending after manual disconnect. Its fixture observed both offloaded and transmitted duration fields and checked bounded interval values. Both fixtures checked saved settings. [TCP](tcp-reconnected.png) · [UDP](udp-timing-stretched.png)

The independent SR6 emulator accepted 12,750 TCP commands in 2,125 frames and 21,817 UDP commands in 3,978 datagrams. The traces retain received packets and timing in JSONL. [TCP replay](independent-emulator-tcp.txt) · [UDP replay](independent-emulator-udp.txt) · [TCP trace](tcp-wire.jsonl.gz) · [UDP trace](udp-wire.jsonl.gz)

This checkpoint covers the two focused workflows. Restart persistence, exact timing under load, generalized network failures, later app revisions, physical devices, matched Windows visuals and the full guest suite remain open. [Guest log](nixos-focused.log.gz) · [Test selection](test-selection-only.diff) · [Checksums](SHA256SUMS)
