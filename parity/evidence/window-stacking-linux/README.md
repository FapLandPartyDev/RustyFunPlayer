# Always on top on X11

The General preference asks the window manager to keep the main window above ordinary windows. It applies live and restores on startup. Settings keeps an explicit association with the window that opened it so it remains usable when another application had focus. [Window manager protocol](https://specifications.freedesktop.org/wm/latest/ar01s05.html)

The independent Openbox review bound the exact ELF `72e24ea45bd8d4ef8652bf61182835fbc2341547e1858d4062964e770e6a5ee8`. A separate managed window fully overlapped the main client by 14,000 pixels. Its relative stacking changed on enable and disable. The review restored both the position and stacking after a normal restart. It forced the other window to hold focus before opening Settings and verified the order was peer, main, then Settings. Turning both preferences off cleared the saved position and recentered after restart. [Independent report](reviewed/report.json) · [Enabled](reviewed/stacking-enabled.png) · [Disabled](reviewed/stacking-disabled.png) · [Position regression](reviewed/positions.json)

An earlier build saved the preference but let the main window obscure its Settings after external focus. The test failure and affected state are preserved. [Previous failure](initial/disabled-checkbox-timeout.log.gz) · [Previous capture](initial/settings-obstructed.png)

The narrow General row uses the original label and compact checkbox. The full General tab, non-Openbox and installed NixOS runtime coverage remain open. Desktop-controlled stacking is displayed as unavailable in the native Wayland session.
