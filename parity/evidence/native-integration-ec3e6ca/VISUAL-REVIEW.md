# Independent retained-state review of ec3e6ca

All 14 required states were captured and compared against the authenticated Windows 1.32.1 reference. **Thirteen match the measured content dimensions and have only minor visual differences in the reviewed states.** The retained Serial Advanced rows pass the visual and editability review. Its 42-pixel full-panel height difference still leaves the literal matched-size check open.

The exact source is `ec3e6ca339c97482840d4dccd964d0a4e3242959` and ELF `0deb15390eb2318c1f8df117c55a162bc884b9dce38c7f33a780c12512443c92`. The launcher and ELF passed their sealed hashes. Captures use an isolated native X11 desktop at configured 96 DPI with the light theme and the TCode-0.3 preset. The raw reference PNGs and exact original Funscript match their sealed digests. Nine candidate captures are byte-identical to the already reviewed 0360be6 native captures. The five changed captures were visually reviewed again.

| Required state | Original and Linux measured dimensions | Review |
|---|---|---|
| Main idle | 600×408 each | Same compact work area and control positions. The X11 system frame is drawn by Openbox. |
| Main horizontal | 1200×410 each | Same left source and right axis layout with MPV disconnected and L0 expanded. |
| MPV expanded | 600×545 each | Two original fields and compact right-side actions. The native socket configuration occupies the Windows downloader position. |
| Loaded script | 600×601 each | The exact Funscript loads over native drag-and-drop. The Linux media bar also shows its filename, and the file row offers a clear control. |
| L0 controls expanded | 600×538 each | File, Offset, Scale and the L0 toolbar retain their original order and placement. |
| Smart Limit | 215×413 each | Graph, axes, mode, target and the matched animated 37% and ±82% readout are present. |
| Speed Limit | 220×113 each | Same disabled state, input, steppers, reciprocal readout and Help. |
| Auto Home | 220×176 each | Same switches, delay, duration and target. |
| Axis Values | 600×601 each | Two rows retain the original 16-pixel pitch, six labels and ten-pixel bars. |
| Serial Advanced | 175×318 and 175×276 | All nine retained controls appear in original order. The separate review below covers full extent, content and editing. |
| Settings General | 500×275 each | All eight controls are present in original order. |
| Settings Device | 627×730 each | Original two notices, precision, preset controls and ten visible rows through A1. A2 is accessible by native scrolling. Preset switching, row editing and reopen passed. |
| Settings Input | 500×280 each | Five RawInput fields remain at their original placement. The existing Linux Logging checkbox occupies the unused lower sidebar. XInput is 500×228 with its three original fields. |
| Settings Shortcut | 590×496 each | Original Capture and Add grouping, list and bottom tabs. Native clipboard actions use unused footer space. Copy and paste preserve disabled actions, ordering and signed zero. |

Other visible differences are limited to type, shadows, separators, scrollbar treatment, icon weights or tones, the release title and platform window controls. The archived comparison preserves the complete content without resampling. For owned Settings and motion panels it removes only the measured original transparent margins, and the native motion crops match their raw app pixels exactly.

## Serial Advanced

The full original and native canvases are preserved uncropped. Native label tops are 2–6 pixels above the matching original labels. All nine retained rows are present and in the original order. `serial-geometry.json` records the inclusive label bands for the nine rows and the platform-specific rows.

A live, disconnected native card accepted 38400 baud, Odd parity, Two stop bits, seven data bits, XOnXOff, both DTR and RTS off, a read timeout of -1 ms and a write timeout of 777 ms through their real controls. Preserve DTR/RTS also edited and persisted. The sibling kept 19200 baud and its independent settings. No physical port was configured in this edit test. The separately maintained Serial fixture passed its real popup focus, anchor, indexed edits and all dismissal paths.

The two omitted original rows are Read buffer size and Write buffer size. They belong to the explicitly excluded Windows driver buffer controls. Linux offers Preserve DTR/RTS in this panel. These differences explain the unequal full canvas. This review passes the retained Serial content and interaction scope while keeping the literal canvas-size check open.

## Input and original profile

The relocated Logging checkbox passed using real Tab and Space in RawInput and a real pointer click in XInput. Both enabled preferences survived process restart and both could be turned off again. The fixture observed the corresponding keyboard and mouse logging changes and preserved an ordinary edit of the XInput right-thumb dead zone. Native mouse buttons, signed motion, scroll, zone editing and restart passed on the same executable in the separate mouse smoke.

Two offline launches consumed the byte-authenticated `native-initial/saved-config.json` copied to an otherwise empty profile. The first run imported the default light horizontal view with MPV visible and disconnected, L0 expanded and no output membership. Both windows painted at 1200×410. The process verified that IPv4, IPv6 and packet sockets were denied before starting the app. The original profile stayed unchanged and one archive with the identical SHA256 and mode 0600 survived restart. `profile/receipt.json` records the observed typed preferences and archive identity.

## Receipt details

All runtime phases in `verified-phases.tsv` have explicit successful end-of-test receipts. Native orientation kept real mpv and a kernel Serial PTY active through rotation and an exact seek. Independent SR6 replay accepted 3,252 timed commands across six axes.

The initial dedicated axis recorder timed out with L0 still collapsed after an early X11 click. The maintained compact test was already successful on the same ELF. The dedicated retry waited for complete window paint before and after the click, then captured the complete L0, motion, Axis Values and script surfaces. Both attempts are preserved. An initial optional managed mouse run timed out while invoking its release action through the .NET helper. The unchanged fixture passed on retry. `wrapper-exits.tsv` preserves the runner exit statuses for the first attempts. The Xvfb wrapper masked those two Python failures, so the explicit logs and raw artifacts are the authoritative receipts.

The source and runtime pins, matched pairs, phase results, Serial row geometry and genuine-profile proof are indexed in this directory. This is an independent native developer-build review of the stated states and workflows. Installed package, architecture, physical device and release approval are separate gates.
