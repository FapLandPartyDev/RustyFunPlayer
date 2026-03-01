# Native Wayland window sizes and Settings

The earlier native Weston run reserved the client shadow inside the requested window size. Its visible main window was 560×368 and its General Settings window was 460×235. The Shortcut tab and the last General control were clipped. [Earlier screenshot](prior/clipped-settings.png) · [Earlier protocol trace](prior/wayland-protocol.log.gz)

The corrected build includes the shadow in its outer size request. In native Weston, independent review verified a 600×408 visible main window and 500×275 General Settings. Actual pointer clicks switched through Input at 500×280, Shortcut at 590×496, and back to General. The dialog used the main Wayland toplevel as its parent. The restored JSON logging checkbox could be selected and its setting survived a normal close. [Wayland receipt](wayland/receipt.json) · [Settings capture](wayland/general.png) · [Full Shortcut capture](wayland/shortcuts.png)

The same build passed the native X11 geometry and close checks. The General screenshot was byte-identical to the earlier accepted X11 reference. Live mpv and Serial stayed active through X11 orientation changes, and unchanged SR6 replay accepted all 3,120 commands. [X11 receipt](x11/receipt.json) · [Playback replay](x11/sr6.txt)

For one Weston placement, the widened Shortcut panel extended slightly past the 1000-pixel test output. The compositor governs placement. Other Wayland compositors, DPI and tiling configurations remain open.
