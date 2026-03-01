# Media-clock delivery and Serial first-byte admission

Scoped independent Linux review passed on ELF
`eafae5165e00de81a9d45aed9bb220c47bd6d4740c07ba7636c790204d25ae7b`.
The earlier installed guest missed moves despite complete raw mpv
observations. Its exact failure is retained under
[installed Serial timing](../serial-cubic-95c8565-nixos/README.md).

Native media-clock updates now reach the playback owner before GPUI
notification. Resource changes retain the ordered application barrier.
The independent test blocked the real GPUI main thread and observed a
current move at the kernel PTY within 25.35 ms. A blocked Serial reader
then resumed with only the current interval. Ordinary same-interval
clock correction preserves an unwritten move. A genuine paused seek
within a long interval withdraws it.

First-byte backpressure tests independently verified expiry, seek, live
axis disable and range narrowing. A partially transmitted line finished
intact. Starting a stale line was reproduced on the preceding candidate.
The pinned Tempest firmware accepted the successful wire captures.
Actual real mpv also passed the exact six-move matrix across five
firmware and interpolation cases. Workspace tests passed 202 cases with
15 runtime-specific cases skipped by the ordinary test command.

The GUI fixture now retries the transient X11 image race during resize
and spaces the two native click events in the SmartLimit edit. The
temporary independently replayed diagnostic fixture and both earlier
failures stay in the evidence. The real OpenFunscripter and unchanged
C# workflow also passed and replayed 20,436 commands.

Windows writes reject a final fractional millisecond rather than pass
a zero timeout to the device. That platform-specific branch was added
after the Linux capture, and Windows execution remains unverified.
[Win32 communications timeout contract](https://learn.microsoft.com/en-us/windows/win32/api/winbase/ns-winbase-commtimeouts)

Installed NixOS, prolonged presentation backpressure and physical
controller timing remain open for this correction.
