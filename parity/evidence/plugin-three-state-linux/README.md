# Three-state managed companion checkboxes on Linux

The native helper and GPUI companion view preserve WPF's three-state click sequence for a direct writable nullable C# Boolean. A two-state checkbox bound to the same value skips the mixed state on its own clicks. Pointer and Space use the same action, and both controls draw the value returned by the C# getter after the setter runs. The original two-state helper request stays compatible.

Independent native testing covered both activation methods, shared repaint, a setter that discarded null, and invalid mode or binding requests. The unchanged author's companion ran with real mpv and a Linux serial PTY. The independent SR6 emulator accepted 19,284 exact timed commands. The Rust workspace and strict Clippy passed, as did the native .NET Release build and helper protocol checks. The archives retain the failed initial coordinate probes and the corrective fixture change.

Installed NixOS testing for this revision, matched Windows companion styling, non-nullable three-state bindings, and arbitrary WPF views remain open. [Independent review](INDEPENDENT.md) · [Independent raw evidence](independent.tar.gz) · [Maintained validation](validation.tar.gz)
