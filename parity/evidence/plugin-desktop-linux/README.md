# Headless plugins in the native GPUI desktop

On native x86-64 Linux, the desktop discovered a source plugin in the app's `Plugins` directory and another in a direct child directory. The GPUI title button used the original PowerPlug glyph. The centered status dialog showed separate running and faulted states and offered the Compile action. Its glyphs were taken from the authenticated original icon assembly. The independent reviewer compared the implemented dialog with the retained baseline XAML. A matched original Windows runtime capture of this dialog remains open.

Actual X11 input opened the dialog, recompiled a running plugin, recovered a broken source via Compile, dismissed the dialog and closed the app. The managed log showed the original configured value `12`, the recompiled instance loaded `13`, and the orderly application shutdown persisted `14`. The recovered plugin stored `1` on shutdown. The desktop used the exact helper and .NET runtime from the earlier NixOS package checkpoint. [NixOS helper evidence](../plugin-host-nixos/README.md)

The independent review identified a race between a buffered Compile command and app shutdown. The final owner signals stop separately, closes accepted running helpers, and checks the stop signal before loading a replacement. The final native smoke passed after that change. Workspace tests and Clippy with warnings denied passed. [Status capture](plugin-status.png) · [Recovery capture](plugin-recovered.png) · [Source checksums](source-sha256.txt)

This checkpoint covers headless discovery at startup and manual Compile. Automatic filesystem watching, interactive plugin views, application callbacks and unchanged EroScripts workflows remain open. The installed GPUI package needs its own booted NixOS run for this workflow.
