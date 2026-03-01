# C# media path callback on native Linux

A source fixture published the original `MediaChangePathMessage` from `OnLaunch`. The callback used a separate authenticated loopback connection. The desktop acknowledged admission to the connected mpv client's command queue. The existing mpv writer retained responsibility for encoding and I/O.

The native helper tests issued calls during both launch and shutdown and observed exact nullable UTF-16, including a lone `U+D800`. The native GPUI test used actual mpv, an adjacent script and a serial PTY. It captured one exact plugin-originated `loadfile` command and observed `L2` at `6799` after the change. The full playback regression passed on the same build. The independent SR6 emulator accepted 38,947 commands at their recorded timing.

The independent reviewer checked callback authentication, startup validation, admission ordering and the exact wire observation. Native Linux publication of this message to mpv passed. Incoming plugin subscriptions, other application messages, unchanged EroScripts plugin workflows and WPF-backed views remain open.
