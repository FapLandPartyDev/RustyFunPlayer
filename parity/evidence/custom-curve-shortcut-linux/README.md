# Native Custom Curve Points shortcut

The exact corrected Linux executable `7ec3e2e27de2cc4149bc7efcffbed4342e67090a3e2ab5ea96ab71fe9419ed76` passed independent testing of the original 300×150 graph, Linear one-second draft and 0.5s/50% handle. Review exercised insertion, dragging, last-handle protection, duration clipping, targeted sync, grouped playback and restart with real mpv and Serial. The exact legacy C# negative-zero callback also passed. [Independent review](independent-review.md) · [Evidence and initial failure](independent.tar.gz) · [Native configured graph](curve-configured.png)

The original review reproduced a dormant curve edit retransmitting one Polled script ramp. The pinned SR6 emulator showed a measurable position difference during that ramp. The corrected executable preserved all six initial packets and emitted zero duplicates. Both final independent timed replays passed, totaling 4,752 commands. The maintained parent probe replayed 2,898 commands and verified live motion and the saved curve across restart. [Parent native run](native-final.log) · [Parent replay](native-final-sr6.log)

Original Windows dialog comparison, installed NixOS evidence for this revision and physical serial hardware remain open.
