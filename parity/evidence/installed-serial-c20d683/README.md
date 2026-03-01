# Installed NixOS Serial and Advanced popup

The exact stock AGPL `c20d683` package passed the per-output connection shortcuts through Serial, two independent Serial targets through mpv, and the native X11 Advanced popup. The guest ran as UID 1000. The test verified removal and index reuse, separate Serial settings across restart, the native popup's fixed dimensions, keyboard and pointer dismissal, and shutdown while the popup held focus.

The independent reviewer matched 41 artifacts to the registered NixOS result and checked the package and license bytes and all 198 package checks. The pinned SR6 emulator replayed 296,442 timed commands across five streams and reached the exact final targets on all six axes. Three raw PTY logs matched the timestamped records byte for byte.

The guest used software QEMU and emulated serial ports. Physical timing, Wayland popup behavior and broader release acceptance remain open. [Independent report, captures and replay receipts](verification.tar.gz)
