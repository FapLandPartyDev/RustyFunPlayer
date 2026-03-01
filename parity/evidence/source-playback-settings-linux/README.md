# Native MPV arguments and OFS URI shortcuts

MPV Arguments Set keeps the exact text in its settings field. It applies on a future launch and preserves the running peer. OFS URI Set updates the editable WebSocket destination. A connection already using an earlier address can complete without replacing the newer saved address. Invalid or non-WebSocket destinations leave the saved destination intact.

The maintained real mpv workflow launched the precise quoted Unicode filename after restart and emitted exact L0 6799 through a kernel serial PTY. The unchanged native OpenFunscripter 3.2.0 accepted the URI selected by TCode, restored it on restart, and drove L0 3200 and 6799 on exact seeks. The compact MPV IPC settings test also passed. The evidence preserves the initial X11 startup timeout and the unchanged-binary OFS retry.

Independent testing verified whitespace, Unicode, exact launch arguments and unaffected playback on the prior peer. A held OFS handshake proved that connection completion on the older peer preserved the newer URI, including the path and query. Both independent workflows reproducibly drove the live Serial PTY. SR6 replay accepted 26,538 maintained and 15,750 independent timed commands. The Rust workspace, strict Clippy, Ruff, workflow lint and Nix formatting passed. The maintained MPV and Plex CI cases now exercise typed settings and automatic connection.

Install testing of this revision and matched Windows shortcut states remain open. [Independent review](INDEPENDENT.md) · [Independent raw evidence](independent.tar.gz) · [Maintained validation](validation.tar.gz)
