# Installed media clock and timed TCode retest

An independent audit passed the four selected workflows in a booted x86-64 NixOS guest. The installed package ran as UID 1000 with real mpv. The reviewed package source differs from `7765737` only in the later Windows-only sub-millisecond Serial timeout guard and the equivalent lift of its timeout variable. All 2,720 frozen source hashes, 950 Nix package inputs and 23 installed GUI fixtures matched.

- Negotiated Serial v0.4 and v0.3 fallback each sent one version query and exactly six expected moves. All twelve moves aligned with the correct observed mpv intervals. The v0.4 capture contains five cubic trailers. Raw PTY captures exactly match the recorded lines.
- TCP and Pipe each sent the three expected timed commands through seek and reconnect, with clean end-of-stream. The guest TCP screenshot captured the earlier `0` edit paint. The actual `I2050` commands and persistence assertions independently establish the `50` millisecond adjustment.
- The pinned TempestTCode emulator accepted all eighteen motion commands and 119,130 samples at their recorded timing.

The focused guest skipped compact and linear Serial. The cubic fixture confirms the observed motion and normal application exit, with a dedicated serial end-of-stream assertion still open. Physical controllers and the full release gate remain open. The earlier missed-move run remains part of the record. [Previous observed-clock failure](../serial-cubic-95c8565-nixos/README.md)

[Independent audit and provenance](report.json) · [Timing checks](wire-audit.json) · [VM log](guest.txt)
