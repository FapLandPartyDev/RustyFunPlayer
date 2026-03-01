# Native Add Output chooser

Independent scoped review passed on the X11 build with ELF SHA-256 `f3800fbd91560bc95a0dd529b723f3d76200ea8744e9e80629f78fc88d167ec7`. The frozen patch and all five changed sources matched the reviewed build. The paired reference is the unchanged Windows public 1.32.1 release at 96 DPI. [Original Serial and Add Output captures](../../../reference/windows-1.32.1/native-serial-outputs) · [Paired comparison](comparison.png) · [Independent evidence](review.tar.gz)

| Layout | Client size | Menu bounds |
| --- | ---: | ---: |
| Original horizontal | 1200×316 | x562, y0, 87×307 |
| Linux horizontal | 1200×316 | x563, y8, 87×307 |
| Linux vertical | 600×480 | x505, y165, 87×307 |

In each native layout, all eight original buttons appeared in the same order. Up and Down held at the boundaries. Tab and Shift+Tab wrapped between the first and last buttons. Escape dismissed the menu and returned focus to the Serial path input, where further typing persisted without another pointer click. Pointer and arrow/Return selection added distinct Serial targets and preserved the first target's settings.

The maintained native tests exercised indexed Serial and UDP and TCP connections through the chooser. The SR6 emulator independently replayed 1,260 Fixed and 36 Polled commands from the indexed Serial streams, 2,836 UDP commands and 3,606 TCP commands at the captured timing. Strict workspace Clippy passed. [Maintained captures, traces and logs](maintained.tar.gz)

The first focus check found an arrow-key escape from the chooser. The second ruled out that regression but found that Tab and Shift+Tab could still reach the parent. Both failed candidates are retained. Duplicate instances of other output types, coupled expansion between different types, and installed testing of this revision remain open. [Arrow failure](arrow-failure.tar.gz) · [Tab failure](tab-failure.tar.gz) · [Checksums](SHA256SUMS)
