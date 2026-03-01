# Indexed output range Offset and Drive shortcuts

The native shortcut catalog exposes Minimum, Maximum, Middle, and Size Set, Offset, and Drive for each Serial, File, TCP, UDP, WebSocket, and Pipe instance. Drive accepts absolute and relative gestures. Action summaries and controls retain the axis, amount, and applicable limits.

The calculation follows MFP 1.32.1 for admissible bounds. A candidate beyond the configured range limits or too narrow for the existing one-percent minimum leaves both endpoints intact whenever the original calculation would produce invalid bounds. Every accepted change updates the selected output and leaves its siblings independent.

The maintained Linux X11 fixture exercised a real mpv input, an indexed TCP pair, and a kernel Serial PTY, including all four Offset operations, both Drive modes, invalid limits, an invalid zero span, and saved settings. The pinned SR6 emulator replayed 51,702 recorded commands and confirmed all six final axis positions on each of the three transports. The focused unit tests and all 78 UI unit tests passed.

A separate GPUI run opened the indexed Middle Offset dialog, stepped the offset and minimum limit, and checked both exact saved values after closing the application. [Shortcut editor evidence](shortcut-editor.tar.gz)

Handy and Buttplug range actions, original Windows comparisons for the new controls, and installed NixOS validation for this revision remain open. [Validation archive](validation.tar.gz)
