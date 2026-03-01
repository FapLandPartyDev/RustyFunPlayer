# Cancellable native Serial port discovery

Independent Linux workflow review passed on ELF SHA-256
`c98a517b9ec154365494689971c4061d8a1ce7dd7fa1bce81bf3f012a9946303`.
A test interposer blocked the helper's actual serial-directory enumeration.
The reviewer checked process exit and reaping through `/proc`.
The helper enumerated ports normally without the interposer.

| Workflow | Independent observation |
| --- | --- |
| Remove the Serial tab | Blocked process reaped within 0.325 seconds |
| Add Serial and close the main window | New process started, then reaped within 0.171 seconds of closure |
| Connect during a scan | Opened an actual kernel PTY and reaped the helper within 0.064 seconds |
| Leave the blocked scan running | Reaped at the configured 10-second deadline |

The earlier abort-based implementation killed the child but left it visible as
a zombie after removal, connection and deadline. The preceding receipts are
included. The replacement owns one discovery worker and explicitly waits for
the cancelled child before replacing the scan or joining shutdown.

The full native mpv smoke and real OpenFunscripter plus unmodified C# plugin
workflow passed on the same application. The independent SR6 emulator
accepted [39,752 mpv commands](mpv-replay.txt) and
[17,406 OpenFunscripter commands](ofs-replay.txt). Workspace tests include
a regression that requires the cancelled Linux process to be reaped before
the discovery task completes.

Installed NixOS and native Windows/macOS runtime tests remain open.
