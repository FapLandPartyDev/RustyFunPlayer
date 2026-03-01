# Observed source clock for Serial PolledUpdate

Scoped independent Linux pass on ELF SHA-256
`c844429c7e396ccfedea1ab22868ae64a56fa91dc730d161039dac175b455844`.

Real mpv played the same six-segment script with negotiated PCHIP and Makima,
Step, a TCode v0.3 peer and a silent peer. All five runs recorded the source
position and serial wire on the same monotonic clock. Each produced exactly six
moves in the corresponding observed source intervals. The pinned Tempest
firmware accepted all frames in their recorded timing and bounds.

The independent reviewer repeated negotiated and fallback operation against
real mpv. Controlled IPC and PTY cases then checked the first position arriving
before the path, two observed segments after a stall, 25 ms same-segment
rounding, media replacement, a write held beyond the original segment,
inferred and explicit seeks, and zero-duration auto-home. The Speed SmartLimit
kept exact wire code 5023 across two consecutive holds, and Value SmartLimit
sent exact code 5000. The earlier failures retain the source and wire receipts
for suppressed valid segments, stale replacement/queued moves, bypassed
SmartLimit, duplicate rounding correction and a one-code drift on a hold.

Installed NixOS for this exact correction, physical controller timing and
other PolledUpdate outputs remain open.
