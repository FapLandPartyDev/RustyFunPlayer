# Independent matched visual review of 0360be6

**Verdict: the full matched-state visual gate remains open.** All 14 required Linux baseline states have current paired captures. Twelve match the literal content dimensions and retain the required controls for the tested states. Input Settings and Serial Advanced still have full-surface size differences. Package and release acceptance remain separate.

The candidate is commit `0360be6e7b242d91f08cf4c94e5a43facbec2dcf` and ELF `9220e1bcfeab4c0f6dbd7d90a2aca2f08d6afbb2a00e212a6f29c2accd43090b`. All captures use the same sealed launcher, native Xvfb/Openbox at configured 96 DPI, the default light theme and the TCode-0.3 device. The source for maintained GUI tests was extracted from that exact commit. The authentic public Windows 1.32.1 screenshots and original Funscript passed their stored hashes. Original hashes and capture provenance are in `original-verified/references.json`.

| State | Original and Linux content geometry | Assessment |
|---|---|---|
| Main idle | 600×408 each | Same compact work area and control group placement. Openbox supplies the system frame outside the app client. Window-frame extents and allowed actions are recorded in `settings/desktop.json`. |
| Main horizontal | 1200×410 each | Same left source and right axis layout with disconnected MPV and L0 expanded. Orientation restoration and live transition ran separately. |
| MPV expanded | 600×545 each | Two native fields and compact right-side controls align. The native IPC gear replaces the Windows MPV downloader. |
| Loaded script | 600×601 each | The byte-identical Funscript loads through real XDND. The Linux media bar also displays its filename, and the Linux file row offers a clear control. Both retain the original compact bounds. |
| L0 controls | 600×538 each | File, Offset, Scale and the axis controls retain their placement. The native underline weights, icon tones and visible focus differ slightly. |
| Smart Limit | 215×413 each | Same controls, graph shape, mode and target. At the captured 37% animated input, the final sample is one percentage point apart in range readout. A second native sample on this exact ELF has the original 37% and ±82%. |
| Speed Limit | 220×113 each | Same disabled switch, numeric field and steppers, reciprocal readout and Help. |
| Auto Home | 220×176 each | Same enabled and inside-script flags, delay, duration and target. |
| Axis Values | 600×601 each | Two ten-pixel bars in the original 16-pixel row pitch with six axis labels. |
| Serial Advanced | 175×318 and 175×276 | The retained baud, parity, stop/data bits, handshake, DTR/RTS and timeouts are visible in the original order. The original two Windows driver-buffer fields are explicitly outside the retained Linux policy. Native adds Preserve DTR/RTS. The full panels differ by 42 px. |
| Settings General | 500×275 each | All eight original settings are visible in the same order. Minor typography, checkbox, arrow and underline differences. |
| Settings Device | 627×730 each | Both notices, TCode precision, preset controls and the ten initially visible axis rows through A1 occupy the original positions. Minor icon, type, separator and scrollbar differences. Native scroll reveals A2, and normal toggling and preset selection passed. |
| Settings Input | 500×280 and 500×306 | Both sidebar choices and all five RawInput controls align. The native Enable logging checkbox adds a 26-pixel body row after the mouse axis update rate. This is an exact geometry blocker in the current candidate. |
| Settings Shortcut | 590×496 each | Capture is beside Gesture and Add beside Shortcut, with the original list and Actions/Settings region. The three supplemental clipboard controls use free footer space. Clipboard operations and persistence passed. |

The exact run exercised native compact expansion, General orientation and persistence, actual MPV and Serial with a deliberate horizontal seek, original file drop, all three motion popovers and Escape, the four owned Settings views, RawInput/XInput navigation, indexed Serial Advanced editing and dismissal, Device scrolling, presets and axis toggling, and Shortcut clipboard round-trip. Independent SR6 replay accepted 3,078 exact timed commands. These are the executed interactions within the paired-state review.

`matched-index.json` links every raw candidate and original hash, measured panel bounds and the relevant retained inventory/workflow IDs. `pairs/` contains 1:1 side-by-side comparison images. The only derived evidence is an exact crop of transparent original owned-window padding, or of the measured native motion popover inside its app window. No pixels were stretched to create an equal-size pair. The two failed size states retain the full visible bodies.

The first axis capture reached the requested X11 geometry before the lower app pixels painted. Its affected images were rejected and retained in `axis-first/` and `pairs-first/`. A subsequent attempt failed during Openbox startup. The final sentinel and footer paint checks captured complete surfaces and are retained in `capture_axis.py`. The diagnostic preflight directory contains older builds and is historical only.
