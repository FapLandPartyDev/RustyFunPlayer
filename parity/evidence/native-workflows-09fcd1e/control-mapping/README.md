# Serial Advanced and Media Source evidence map

This review-only map binds existing interactions and screenshots to the original 1.32.1 XAML IDs and native source at exact developer build `30d4129cf165d62583ef0d3afa8a706fdeb10682`, ELF `584c178d832df9eee6838310e0800bd68fc0b1ad11e5cce66e9d8ad330564385`. It changes no source, acceptance manifest or release verdict. The eventual packaged subject needs a separately bound execution receipt. [Full mapping](CONTROL-MAP.json) · [Control index TSV](CONTROL-MAP.tsv) · [Exact developer review](../30d4129-visual-independent.nagoaIgA/REVIEW.md)

The **64** retained IDs divide into **14 with direct interactive evidence**, **48 with visible structural evidence**, and **2 with source anchors only**. Direct interaction means the listed branch was exercised; it does not certify every state of that control. The mapping gives the original file and element path, the original and native source lines, checksummed screenshots, fixture lines, observations and remaining branches. It re-derives the XAML IDs from the pinned view tree and validates the exact original view hashes, scope and all 41 linked artifacts. [Verification](verification.log)

## Direct Serial evidence

Each identifier below is relative to `OutputTarget/Views/SerialOutputTarget.xaml`. The before capture uses the original pair's initial 9600/Even profile. The GUI edit fixture uses ordinary X11 pointer input and keystrokes. It saved the exact edited Serial/0 record on normal close with Serial/1 still at 19200/Odd. The separate Advanced popup fixture verifies focus and anchoring, dismissing with the gear, Escape, outside pointer and parent close. For Serial/1 that fixture reopens the popup after the 38400 baud / 721 ms read timeout edits and checks the values when saving. [Initial and changed captures](../30d4129-visual-independent.nagoaIgA/serial-retained) · [Saved record](../30d4129-visual-independent.nagoaIgA/serial-retained/serial-receipt.json) · [Popup fixture](../30d4129-visual-independent.nagoaIgA/source/tools/gui/smoke_serial_advanced_x11.py)

| Leaf ID | Actual GUI edit and saved value |
| --- | --- |
| `ComboBox-aa07f21d5f` | Typed baud 38400 in native input and committed it. Standard-rate dropdown selection remains untested. |
| `ComboBox-4c6ffac248` | Opened the parity list with the pointer, selected Odd with the keyboard. |
| `ComboBox-1a1671d86f` | Opened the stop-bit list with the pointer, selected Two with the keyboard. |
| `NumericUpDown-64a5a27396` | Typed and committed 7 data bits. |
| `ComboBox-b96eb9b631` | Opened the flow-control list with the pointer, selected XOnXOff with the keyboard. |
| `ToggleButton-dbf08d0f72` | Switched DTR off. |
| `ToggleButton-e70b5c837f` | Switched RTS off with XOnXOff. |
| `NumericUpDown-18ef4a26b1` | Typed and committed read timeout −1 ms. |
| `NumericUpDown-f3386c5e86` | Typed and committed write timeout 777 ms. |
| `PopupBox-9f502f969d` | Opened, focused, reopened and dismissed the owned X11 Advanced popup on both indexed cards. |

Each of the nine label and row pairs has its own structural entry and measured text bounds. A native Preserve DTR/RTS edit is separately visible in the full capture and saved record; it has no original XAML ID. All nine were tested disconnected. Readback from the saved profile does not replace a fresh-process restore of all nine, device I/O, enabling/disabling guards, rejected settings, a complete choice/boundary matrix, or Wayland tests.

### Serial crop provenance

The two full screenshots stay preserved as 175×318 Windows and 175×276 Linux. The original full capture is byte-identical to `output-serial-0-fields.png` in the authenticated Windows archive. For equal-size retained control comparison, crop Windows `[0,6,175,249]` and Linux `[0,0,175,243]` using exclusive bottom/right bounds. Both resulting 175×243 captures preserve the original RGB pixels and all nine common controls, including the full Write timeout underlines at original row 248 and Linux row 238. The excluded Windows buffer controls and the native Preserve pins row remain visible in the full canvases. Use the individual viewport PNGs as the equal-size comparison inputs, with both full screenshots and crop receipts retained. [Raw and cropped hashes, bounds and original archive identity](SERIAL-VIEWPORT-PROVENANCE.json) · [Full comparison](../30d4129-visual-independent.nagoaIgA/pairs/serial-settings/windows-linux.png) · [Retained viewport comparison](../30d4129-visual-independent.nagoaIgA/pairs/serial-settings/windows-linux-retained-viewport.png)

## Direct Media Source evidence

IDs below are relative to `UI/Controls/Views/MediaSourceView.xaml`.

| Leaf or action ID | Directly observed |
| --- | --- |
| `NonReloadingTabControl-a6f7ab3603` | Pointer tab focus, session append, left neighbor when removing the active tab, inactive removal retaining selection, canonical cold order, and reveal with seven tabs. Home, End, Left, Right, Ctrl+Tab and reverse Ctrl+Tab work, including wrap. |
| `PopupBox-546dd66440` | Plus stays at the same pixels before and after overflow, opens the actual checked source chooser with the pointer, and admits normal keyboard selection. |
| `Button-b80f8a01e7` | Menu selections add and remove test sources. Pointer removal of selected Emby with an overflowed strip writes `emby.visible=false` and selected Whirligig. |
| `Button-e108e2d364` | Gear stays at the same pixels before and after overflow; pointer opens the fully painted Media source settings panel and Escape closes it. |

The paired resting capture shows original and native tab labels and plus/gear glyphs. The open chooser and gear captures are native interaction evidence. The gear screenshot proves the title, close X, help badge, Scan delay 2500 ms and Scan interval 5000 ms are visible. This run did not click the close X, edit either numeric field, or display the help tooltip text and line break, so those remain structural or source-only entries. The source tab run used disconnected sources; it does not cover connected removal, busy menu guards, scan priority, or a matched crowded Windows view. [Exact source fixture](../30d4129-visual-independent.nagoaIgA/source_tabs_settled.py) · [Result](../30d4129-visual-independent.nagoaIgA/source-tabs-settled.log) · [Chooser](../30d4129-visual-independent.nagoaIgA/source-tabs-settled/overflow-plus-pointer-hover.png) · [Gear](../30d4129-visual-independent.nagoaIgA/source-tabs-settled/overflow-gear-open.png)
