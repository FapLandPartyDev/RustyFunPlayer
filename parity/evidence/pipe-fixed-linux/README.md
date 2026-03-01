# Native Pipe FixedUpdate

**Scoped PASS on Linux X11.** Real mpv playback drove exact TCode to a read-only Unix endpoint, then reconnected after peer loss and restored the edited pipe name and Auto-connect after restart. The independent SR6 emulator accepted 3,726 commands. The native TCP and trusted IPv6 WebSocket regressions ran on the same executable. [Native results](native.json)

The independent review exercised an actual .NET 10.0.15 `NamedPipeServerStream` with `PipeDirection.In`. It accepted 376 complete frames and observed exact commands `L03200` and `L06799`. The client detected full peer closure during dirty-only silence. The first frame after reconnection was `L06799\n`. Removing the live target delivered EOF, stopped subsequent scans for that instance, and preserved the other transport settings. [Independent result](dotnet-peer-review.json)

On Linux and macOS the client uses the server's .NET Unix socket naming convention. A simple name resolves under `TMPDIR` or `/tmp` with the `CoreFxPipe_` prefix, and an absolute socket path can be entered directly. Windows uses the existing local Win32 pipe namespace, with bounded writes and handling for a full buffer. The adapter and native socket tests pass cross-target Clippy for `x86_64-pc-windows-msvc`. [Unix pipe implementation](https://github.com/dotnet/runtime/blob/v9.0.0/src/libraries/System.IO.Pipes/src/System/IO/Pipes/PipeStream.Unix.cs) · [Win32 pipe wait modes](https://learn.microsoft.com/en-us/windows/win32/ipc/named-pipe-type-read-and-wait-modes)

Windows and macOS runtime, Windows quiet-disconnect detection, installed NixOS execution, matched visuals, Pipe shortcuts and properties, PolledUpdate, and additional target instances remain open.
