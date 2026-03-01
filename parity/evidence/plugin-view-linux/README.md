# Native companion plugin view

The unchanged author `ViewPlugin.cs` and `ViewPlugin.xaml` ran together through .NET 10.0.15 and the Linux GPUI desktop. The fixture runner checks both [pinned source hashes](../plugin-inspection-linux/author-source-check.json) before copying the files into a clean plugin directory.

The X11 run opened the native view, expanded its content, used the author's Play button, and observed all four connection states. While connected, the binding displayed `L0: 0.20000` then `L0: 0.80000`. Real mpv playback drove L0 and the original C# callback drove L1. Both axes reached exact wire values `3200` and `6799` on a kernel serial PTY. The view stopped copying L0 upon disconnection, reset to Disconnected on manual Compile, and let the application close normally. The independent EroScripts SR6 emulator verified 6,894 commands and six exact final targets. The serial trace SHA-256 is `7147232483d56b8179e0c72ca1268e95f1f2818809924aa5a03b6a5983693280`.

The independent desktop review passed this workflow. It compared the inline placement, 36-DIP header and toolbar, 14-DIP bold title, body inset, and light status colors against the original control source. The two-view regression verifies that a click waits for activation and that a fallback view waits for the previous helper to finish closing on reload. The managed integration test separately exercises text updates and the original button through the application protocol.

An earlier test attempted to recompile by replacing the source with identical bytes. The watcher properly skipped that update. The passing run uses the Plugins dialog's Compile control to force recompilation.

Matched Windows captures of the same plugin, the installed NixOS companion-view run, full tab navigation parity, wider declarative XAML, and unmodified community plugin views remain open.
