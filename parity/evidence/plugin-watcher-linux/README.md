# Automatic plugin reload on native Linux

The native GPUI workflow used a symlinked XDG configuration directory and the packaged .NET 10.0.15 helper runtime. It opened the Plugins dialog, used Compile on an existing plugin, recovered a faulted plugin after an atomic source save, and discovered a new uppercase `.CS` file without restarting the app. It removed and restored that file while its previous instance was inside `OnClose`. The test confirmed the settings file was still absent when the source was restored. The replacement then read the persisted value `1`, and normal app shutdown saved `2`.

The original two fixture plugins saved `14` and `1` after orderly close. The watcher coalesces editor events and compares source and companion XAML revisions. The independent review checked the canonical path filter, prevention of stale row updates and the join before replacement, and passed the scoped Linux workflow. Real mpv and the unchanged OFS 3.2.0 peer also passed the serial checks on this build. The independent SR6 emulator accepted 35,425 mpv commands and 8,598 OFS commands. [Native logs](desktop-results.txt) · [Source checksums](source-sha256.txt)

The fixture tests headless source files. It does not exercise companion view rendering, application callbacks or watcher behavior on Windows and macOS.
