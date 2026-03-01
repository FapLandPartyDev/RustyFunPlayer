# Native source scan ordering and interval

The exact composed native application at 30d4129cf165d62583ef0d3afa8a706fdeb10682 passed the maintained real Internal playback fixture. Both its ELF and launcher matched their sealed hashes. The original behavior reproduced on the exact previous 6ca29b999be15051211caf87cbe004a2f7bde691 executable. The fixture is committed separately as c5e51eae17feb869face813ca86323424f454a88. Both runs used the same Python inputs on isolated X590.

| Application | Missing MPV failure to first painted Internal ownership | Manual disconnect to next MPV failure report | First exact Serial target |
| --- | ---: | ---: | --- |
| 6ca29b99 | 6.025 s | 2.320 s | L06799 |
| 30d4129c | 0.045 s | 6.476 s | L06799 |

The configured interval was six seconds. The second time delta measures the failure report, which includes MPV's 500 ms transport timeout. The application used its real Internal playback engine and a local eight-second Funscript, the GPU-painted source state and a native kernel Serial PTY. Both runs preserved the reconnect and normal application/output shutdown. The original wrapper returned status 0 even with a Python assertion in the baseline log. The structured timing receipt and exact PASS marker determine the fixture verdict. The earlier baseline preflight with zero sync duration is kept separately. The actual profile rejects that out-of-range setting and the maintained driver uses 0.5 s.

The independent two-ready probe added the maintained loopback Whirligig TCP fixture next to the real native Internal playlist. It preserved all three tab labels in startup and ownership screenshots.

| Application and visible order | First owner | Seconds since missing MPV failure | Exact Serial target | Accepted Whirligig sessions |
| --- | --- | ---: | --- | ---: |
| 6ca29b99, MPV / Whirligig / Internal | Internal | 5.558 | L06799 | 0 |
| 30d4129c, MPV / Whirligig / Internal | Whirligig | 0.062 | L03200 | 1 |
| 30d4129c, MPV / Internal / Whirligig after a visible menu append | Internal | 0.135 | L06799 | 0 |

All 29,226 TCode commands matched the raw PTY bytes and the independent SR6 emulator replayed each capture at its observed timing. The audit verified ordered six-axis frames, monotonic timestamps and range limits. The wire data retains interval suffixes emitted by the native settings. This scope covers startup fallback, tab priority, restart interval after manual disconnection, reattach and normal close. The pending explicit shortcut versus in-flight automatic attempt and installed NixOS runs still require their replays.
