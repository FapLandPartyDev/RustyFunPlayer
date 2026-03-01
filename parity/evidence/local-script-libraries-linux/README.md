# Local script libraries on native Linux

The Script repositories button opens the compact Local repository dialog. It has a repository enable switch, three grouping settings, and the library list with recursion, open, remove and add controls. The app searches the media directory first, then the configured libraries. It deduplicates overlapping pathnames, keeps separate directories in distinct groups and avoids descending linked directory cycles.

The native X11 test selected a library group using real mpv and a kernel serial PTY. It enabled recursion through the dialog while that group was active. The active group stayed selected and the nested candidate appeared. The test chose the nested group and checked that the directory and recursion flag were saved. The native Settings screenshot shows the grouped controls and checked recursion. [Dialog capture](script-library-dialog.png) · [Nested candidate capture](library-recursive-candidates.png)

| Selected scripts | L0 | L2 |
| --- | ---: | ---: |
| Media directory | 3800 | 3200 |
| Library directory | 5799 | 2600 |
| Nested directory | 6599 | 6799 |

Filesystem tests cover conventional preference, basename and multi-axis grouping, malformed files, overlapping library locations, and symbolic-link cycles. The capture uses a seeded directory. The host has no XDG file chooser portal, so interacting with the native Add dialog still needs platform evidence. Indexed libraries, streamed or concurrent repository results, remote repositories and the remaining dialog tabs are open. [Public 1.34.6 reference](https://www.patreon.com/yoooi/posts/multifunplayer-6-152637601)

The independent reviewer passed the implemented Local dialog and found the close spacing and styling differences minor. The native dialog uses a close glyph for Remove and a platform scrollbar style. The reviewer confirmed the three ordered wire targets and saved recursion setting. The grouping toggles also have source and adapter coverage. [Ordered wire audit](wire-audit.json)

The SR6 emulator replayed 35,196 mpv and 3,228 OFS commands at their recorded timing. The unchanged OFS 3.2.0 peer exercised native GPUI, exact serial PTY seeks, play and pause, and restored settings on the same build. The workspace passed 143 tests and Clippy passed with warnings denied. [Source checksums](source-sha256.txt)
