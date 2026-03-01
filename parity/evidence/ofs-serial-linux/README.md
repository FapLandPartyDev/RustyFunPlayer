# Headless OFS playback on native Linux

The unchanged OFS Linux application streamed a synthetic project over its real WebSocket server. The production bridge parsed the script, matched it to L0, and applied it to the shared playback owner with the original script origin and exact keyframes. A native serial worker emitted six-axis TCode on a kernel PTY. The test observed at least 12 complete frames at stroke code 3200 and 12 more at 6799 after a second seek, on the same connection.

The test used Step interpolation and configured the output range to 20–80%. It disabled sync smoothing, auto-home and motion providers for deterministic targets. The independent SR6 emulator accepted all 156 native commands and reached all six final values. [Independent review](../../reviews/ofs-serial-linux.md)

This proves the OFS input-to-serial path through the engine and the native output worker. GPUI controls, default continuous motion behavior, broader timing and lifecycle coverage, and current NixOS remain separate.
