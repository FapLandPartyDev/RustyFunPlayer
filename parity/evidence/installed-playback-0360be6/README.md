# Installed NixOS playback review for 0360be6

The registered x86-64 MultiFunPlayer package passed two real playback workflows on NixOS under QEMU as UID 1000. The reviewer verified the exact source and installed ELF, the guest's selective dialout membership, and the unchanged OpenFunScripter 3.2.0 peer outside the guest.

- **mpv → adjacent script → Serial.** Eight visits to Advanced Settings on the second Serial card left the first output live. Each alternate media path produced the expected consecutive L0 commands after a 20-second seek. Seeking back returned the expected low plateau.
- **OpenFunScripter → live script → Serial.** The original-format profile imported and connected automatically. The unchanged editor handled playback and seek, and exact Serial targets repeated through disconnect, reconnect, and restart. The original configuration backup remained byte-identical and mode 0600.
- **Independent SR6 replay.** The raw PTY captures match the timestamped JSONL bytes. The pinned emulator accepted all 483,312 commands at recorded cadence and reached the exact final six-axis target for each run.

Scope is the two FixedUpdate workflows on revision 0360be6. The software guest's measured playback latency does not establish physical real-time timing. Earlier host cache and pre-boot fixture failures are included with the successful receipts.

[Independent measurements](verified.json) · [Complete review, provenance, raw captures and replay](independent-review.tar.gz)
