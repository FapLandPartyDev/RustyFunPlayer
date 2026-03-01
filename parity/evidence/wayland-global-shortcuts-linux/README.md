# Native Wayland global shortcuts

Opt-in portal bindings use a stable desktop registration identity and a separate input source. The settings editor shows assigned triggers, denial, and the desktop configuration control when the portal exposes it. Each replacement closes its previous session and clears its held state. Current bindings survive a desktop process restart.

The locked Cargo candidate with binary SHA-256 `3932b170aa0d608d1cf8f92aac850bf86f4dbd0156f3e7896f91d948c9f101e1` passed the native GPUI workflow under Weston with an independent D-Bus portal peer. The run exercised actual Settings Apply and Configure, focus changes, press and release dispatch, repeated and stale events, stable IDs, denial, and cleanup. A protocol probe also exercised unsupported and denied states. The same binary passed the maintained Linux X11 and focused Wayland keyboard workflows. [Validation archive](validation.tar.gz)

The same binary passed GlobalShortcuts v1 against KDE’s real portal backend under nested KWin Wayland 6.3.6. KDE assigned Ctrl+F9 while a separate Wayland window held focus. Synthetic press and release started and paused real mpv playback, applied an offset of 11, and emitted exactly one activation and deactivation at each portal layer. The app closed the session on exit. The run used private Xvfb input with repeat disabled. [KDE receipt](kde/receipt.json) · [D-Bus trace](kde/dbus.log)

The Nix application and native delivery archive carry the same Desktop Entry ID. Desktop-file validation, packaging tests, Actionlint, Nix formatting and Ruff passed. Physical keys, other desktop backends, a real v2 portal configuration UI, and the integrated release review remain open.
