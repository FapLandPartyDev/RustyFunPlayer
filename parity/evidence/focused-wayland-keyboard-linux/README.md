# Focused native Wayland keyboard shortcuts

The native Wayland keyboard feeds the same persisted shortcuts used on X11. The independent Weston review verified separate left and right Control, reuse of held chord members, release ordering, repeat, switching focus to another native client and returning, and capture of right Control+F8 in Settings across restart. Stored chord `65477,65508` was unchanged after restart. The same reviewed executable passed the X11 global-input regression.

A separate review fixture forwarded a real Weston connection and injected keyboard lifecycle notifications. The older build kept repeating after repeat was disabled and dispatched a pending Hold after keyboard capability disappeared. The corrected build followed the live repeat rate, stopped on disable, retired the Hold and restored input after Weston supplied a new keyboard. The archived tests also preserve the earlier screenshot and compositor placement failures. [Independent report](review.json) · [Checksummed review artifacts](independent-evidence.tar.gz)

The integrated executable also passed the maintained Weston and X11 regressions. The locked workspace suite passed 279 tests, with 16 opt-in oracle cases ignored at their declared defaults. Formatting, strict workspace Clippy and verification of all 31 vendored files passed. [Integrated executable digest](integrated-app.sha256) · [Restarted editor](shortcut-settings-restart.png)

The focused host work used Weston 16.0.0. Other compositors, physical keyboard capability loss, global Wayland shortcuts, pointer input and this exact installed NixOS build remain to be verified.
