# Built-in media shortcuts on native Linux

The Settings catalog includes the original media seek, play/pause and A–B loop actions. The desktop sends them through the playback owner without starting a plugin. The owner evaluates A–B loop cycling in queue order, including a single shortcut that clears and then sets a new start. [Runtime hashes](reviewed/runtime.sha256) · [Ordered loop receipt](reviewed/loop-final/loop-result.json)

The reviewed GPUI workflow assigned the percent action, typed 75%, and saved 0.75. Real mpv received exact 22.5000 and 6.2500 seek commands followed by resume and pause. The paused script produced the expected L0 codes 6799 and 3200. The unchanged SR6 emulator replayed 9,672 commands from the maintained test and all commands in both independent traces at recorded timing. [Configured action](reviewed/media-percent-configured.png) · [mpv commands](reviewed/mpv-wire.jsonl) · [Independent wire verification](reviewed/final-wire-verification.json) · [Emulator](reviewed/sr6.log)

The existing unchanged C# sample still assigned an action, edited its argument, controlled mpv through Serial, and restored the saved binding across restart. An earlier same-build run timed out during a plugin position callback. The isolated retry passed, and the intermittent timeout remains open. The successor also passed all 266 workspace tests with 16 external tests ignored and strict Clippy, Ruff and Actionlint. [C# retry](reviewed/managed-final-retest.log) · [C# emulator](reviewed/managed-final-retest-sr6.log) · [Earlier timeout](reviewed/managed-final/app.log) · [Workspace tests](reviewed/workspace.log.gz)

The initial review rejected percent entry and chained loop ordering. The two corrected behaviors passed independent runs against the successor ELF. The maintained packaged NixOS check includes this new fixture. Installed evidence for this revision, remaining shortcut families and complete matched shortcut UI states remain open. [Initial review](initial/review.md)

[Independent review and replay receipts](reviewed/independent-review.md)
