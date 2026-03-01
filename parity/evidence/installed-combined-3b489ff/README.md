# Installed X11 and Web checks at 3b489ff

Independent review verified 1,002 application source paths, 35 helper paths, and 31 GUI drivers against Git `3b489ffd5f8b1e843a55d093fef46199a31ca02b`. The installed guest used package `/nix/store/463d5x3zjfvx631f70is3a0k00ky6j8r-multifunplayer-0.1.0` and ELF SHA-256 `90a858e2d3b7b7d15ff7f1612e6a21dd94f7ad49671b2de3dc99b967ff17845f`. The test ran the installed wrapper as UID 1000. [Guest excerpt](guest-excerpt.log.gz)

X11 restored the saved position at (121, 175) after restart and recentered at (340, 315) after disabling persistence. The overlapping Openbox peer confirmed actual window order before and after the stacking setting changed. The four captured General states show the matching checkmarks. [Position receipt](x11/positions.json) · [Enabled](x11/stacking-enabled.png) · [Disabled](x11/stacking-disabled.png)

Chromium explicitly paused at 37.740228 seconds in a 120-second clip, resumed, then navigated to a second host. The raw Serial bytes matched 6,985 timestamped frames. The unchanged SR6 emulator replayed 41,910 commands at their original timing and reached exact targets on six axes, including the L0 progression 3200 → 6799 → 4400. [Browser observations](web/browser-observations.json) · [Paused](web/paused.png) · [Wire](web/serial-wire.jsonl.gz) · [Replay](web/sr6-replay.txt)

The subsequent installed native mpv smoke passed rendering, connection, play, pause, heatmap, file drop, grouped scripts and marker seeks. It completed in 1,798.99 seconds on the same package. [Completion log](mpv-completion.log.gz)

The integrated suite exited 1. The local read-only store image produced a boot registration error when Nix created `.links`. The separate C# shortcut test reached the restarted action and then timed out waiting for an independent mpv query. Cleanup also timed out. [Shortcut state](shortcut-failure/shortcut-action-reenabled.png) · [Restart log](shortcut-failure/app-restarted.log.gz) · [Guest failure excerpt](guest-excerpt.log.gz)
