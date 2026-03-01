# Matched 96 DPI review for 30d4129

I independently ran the native Linux desktop from exact source `30d4129cf165d62583ef0d3afa8a706fdeb10682` and ELF `584c178d832df9eee6838310e0800bd68fc0b1ad11e5cce66e9d8ad330564385` in isolated Xvfb/Openbox sessions. The Windows captures are the earlier authenticated 1.32.1 Release captures from the real Windows runtime. Each original client PNG was checked against its existing archive-member receipt. No paired image was rescaled. [Runtime hashes](runtime.sha256) · [Original provenance](original-verified/references.json) · [Matched state index](matched-index.json)

**PASS for the 14 required Linux matched visual states and the scoped native interactions exercised here.** Thirteen complete content dimensions match literally. The four Settings panels and three motion panels are measured inside the original transparent margins. The native motion crops are exact pixels from preserved full captures. The Serial Advanced exception retains two full canvases and a separate lossless comparable viewport. Thirteen native captures are byte-identical to those freshly reviewed on `ec3e6ca`; the loaded-script capture differs only in the Linux temporary directory string. The final Smart Limit retake matched both live readouts, 37% and ±82%.

| State | Original and native content size |
| --- | --- |
| Main idle | 600×408 |
| Horizontal MPV and L0 | 1200×410 |
| Expanded MPV | 600×545 |
| Loaded script and axis | 600×601 |
| L0 controls | 600×538 |
| Smart Limit | 215×413 |
| Speed Limit | 220×113 |
| Auto Home | 220×176 |
| Expanded Axis Values | 600×601 |
| Serial Advanced | Full Windows 175×318, full Linux 175×276. Both retained-row viewports 175×243. |
| General Settings | 500×275 |
| Device Settings | 627×730 |
| RawInput Settings | 500×280 |
| Shortcut Settings | 590×496 |

The visible differences are typography and antialiasing, shadows, small label positions, icon details, normal platform window controls, the native version label and the loaded script's Linux path. The native loaded-file state has a short toolbar readout and clear mark. The underlying file row, commands and geometry remain available at the same size. The source-strip overflow diagnostic below is separate from the matched Windows states. [Side-by-side captures](pairs) · [Loaded script](pairs/loaded-script-axis/windows-linux.png)

## Serial Advanced

Both full captures show every control, including the two Windows-only driver buffer rows in the original and native virtual-port Preserve DTR/RTS after the nine retained rows. Every retained label is present and in the same order; the visible native label tops differ by 2–6 pixels. Both 175×243 viewports contain the nine full controls and the entire Write timeout underline. Windows uses rectangle `[0,6,175,249]` and Linux `[0,0,175,243]`. Pixel checks verified the bottom underlines at raw rows 248 and 238 and reloading the cropped PNGs reproduced the source pixels exactly. [Full pair](pairs/serial-settings/windows-linux.png) · [Retained pair](pairs/serial-settings/windows-linux-retained-viewport.png) · [Crop receipts](pairs/serial-settings/retained-viewport.json) · [Measured label bounds](serial-geometry.json)

The normal UI edited 38400 baud, Odd parity, Two stop bits, seven data bits, XOnXOff, both DTR/RTS off, read timeout −1 ms, write timeout 777 ms and native Preserve pins. The sibling kept its independent 19200 baud settings. The maintained independent popup test also passed anchor, focus, dismissal and persisted edits. No real device was used. [Retained settings actions](serial-retained.log) · [Native popup smoke](serial.log)

## Other exercised controls

The Device test exercised preset selection, visible axis states and scrolling. The gamepad settings test exercised Input logging and restart. The Shortcut Settings fixture preserved action ordering, disabled state and signed zero through clipboard and persistence. Real mpv and one kernel Serial PTY stayed active while rotating the main window. The 520 six-axis frames match every captured byte and the recorded-cadence SR6 replay accepted all 3,120 commands, including exact L0 3200 and 6799. [Device](device.log) · [Input](input.log) · [Shortcut Settings](shortcuts.log) · [Orientation](orientation.log) · [Native TCode trace check](orientation-wire-audit.json)

The single-row source strip preserved the exact plus/gear pixels at the same coordinates before and after horizontal overflow. The 600-pixel runtime added sources in session order, selected the nearby predecessor after removal, restored canonical order after restart, and kept the active rightmost tab visible with seven sources. Keyboard input exercised Home, End, Left, Right, Ctrl+Tab, Ctrl+Shift+Tab and wrap across both ends. The gear opened the fully painted Media source settings panel with 2500 ms Scan delay and 5000 ms Scan interval, then Escape closed it. The plus opened the checked source chooser while scrolled; clicking the actual Emby row removed it and persisted Whirligig as the selected neighbor. [Source interaction fixture](source_tabs_settled.py) · [Result](source-tabs-settled.log) · [Fully painted gear dialog](source-tabs-settled/overflow-gear-open.png) · [Pointer selection](source-tabs-settled/overflow-plus-pointer-hover.png)

## Scope and retained diagnostics

Two early source-menu attempts failed on pixel-based row hover or close expectations. Those runs remain in the record. The successful fixture uses the menu's ordinary Down/Return selection, then independently opens the menu and selects the overflow Emby row with a normal pointer. An early gear capture caught the modal dimming layer before content, and is kept separately. The final source witness requires the painted dialog body. The Smart Limit exercise retains its earlier off-phase images. [Initial source test](source-tabs.log) · [Source retry](source-tabs-retry.log) · [First matched-size index](matched-index-first.json)

This review covers the exact Linux native developer runtime, authenticated 96 DPI states, and the interactions above. It does not approve complete per-control functional coverage, an installed package, physical hardware, AArch64 or overall release acceptance.
