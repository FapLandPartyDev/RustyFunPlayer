# Native static script-library indexes

The GPUI workflow created an index using real local library files and kept a newly added script outside indexed searches until the user rebuilt it. Playback through mpv and a kernel Serial PTY moved to exact `L06799` after rebuilding. A second launch loaded the saved index. A third launch recovered from a missing index through **Use live search** and persisted the live setting. Each process exited normally and closed its Serial session. [Index contents](index.json) · [Index actions](index-menu.png) · [Missing-index recovery](missing-index-menu.png)

The independently reviewed application SHA-256 is `28977019216d14f68129bc9db2f2fea732e351395a473acb863eecf710cf7083`. The independent SR6 emulator accepted 3,942 commands across 657 complete frames and verified all six final targets. The reviewer matched the JSONL to the raw serial bytes. [Wire trace](serial-wire.jsonl)

Tests also compare indexed and live group and candidate order, verify case-insensitive names and path spelling across restart, and preserve a valid index after a failed or cancelled rebuild. The finished workspace run passed 209 tests with 15 separately gated tests ignored by default. A previous concurrent run hit the elapsed-time assertion in the unchanged serial deadline test. That test then passed three isolated reruns and the final workspace run.

An earlier build exposed the recovery action only when a cache existed. Its successor added recovery but rendered a blank database button. The final build shows the embedded Material Design database outline with the same placement as the public index control. [Creation control](indexed-library.png) · [Icon provenance](../../../reference/material-icons-4.7.0/static-index-original-source.json) · [Public 1.34.5 behavior](https://www.patreon.com/yoooi/posts/multifunplayer-6-152637601)

Installed NixOS and loaded remote or very large library measurements remain open for this checkpoint.
