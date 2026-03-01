# Linux adjacent-script checkpoint

The native GPUI application used real mpv IPC and a Linux kernel PTY. Changing media loaded an adjacent funscript. Clear removed the script, Reload found the edited file after Clear, and a change to media with no match cleared the axis. A FIFO delayed an earlier manual read until after that change. The delayed result stayed cleared, and returning to the previous media loaded its adjacent script again.

The workspace suite passed 130 tests with five peer-specific tests ignored. Clippy passed for all targets. The independent EroScripts SR6 emulator replayed the final native capture with recorded timing and accepted 5,287 TCode commands. All six axes reached exact targets.

The final native run used Xvfb, Openbox, software Vulkan and pinned Nix libraries on Linux. The executable SHA-256 is in `binary.sha256`. The source-revision hashes identify the five files in this checkpoint. The [independent review](../../reviews/local-repository-linux.md) ran the workflow before the last ordering corrections and reviewed the final corrections in source. The parent ran the final binary after those corrections.

The fixtures use chapter markers to distinguish script resources and share the same motion curve. Library repositories, script groups, locale-specific tie ordering, a complete linked-axis matrix and booted NixOS validation for this revision remain open.
