# Indexed output minimum and maximum shortcuts

The native Shortcut editor exposes the original per-output Minimum and Maximum Set commands for Serial, TCP, UDP, WebSocket, Pipe and File. The commands target a specific configured axis and output instance, update its live bounds and slider, and preserve a minimum span of one percentage point.

The maintained test changed two TCP ranges through Serial input and changed the Serial target's own range during real mpv playback. Simultaneous targets retained their independent limits. The expanded trace replay verified 18,642 exact timed TCode commands. Manual and automatic connection shortcut regressions also passed. All 310 Rust workspace tests passed.

Independent review assigned both actions in native Settings, verified their percentages and labels, and measured exact movement at two UDP peers. It verified the upper clamp, an unavailable axis, the unaffected sibling and cold restart. Middle, Size, Offset, Drive and the remaining target and managed action workflows remain open. [Independent findings](INDEPENDENT.md) · [Capture and build archive](validation.tar.gz)
