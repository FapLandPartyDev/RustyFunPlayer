# Disable one assigned shortcut action

MultiFunPlayer 1.33.4 adds per-action disabling while retaining the assignment. The native Shortcut tab puts a compact switch alongside each assigned action. Disabling a row preserves its configured arguments and position. Dispatch skips disabled rows and preserves the order of enabled rows. Configurations written before the flag was added load with it enabled. [Author release notes](https://www.patreon.com/yoooi/posts/multifunplayer-122740969)

The native Linux fixture assigned the author's unchanged numeric C# action to a physical-kernel PTY button frame. It stored the exact value `6.25`, observed the action seek real mpv to zero, then disabled the action and closed the app. After restart, the same button press let real mpv cross the saved threshold. Re-enabling the assignment restored the exact zero seek and `L0=3200` TCode. The final persisted value was still `6.25`.

The independent reviewer reproduced the trace from 4,441 frames and checked one exact seek in each enabled session. The independent SR6 emulator accepted all 26,646 serial commands and verified six exact targets. The trace SHA-256 is `cfb531921d112462af5a0ccd3ad8bd8bd0f964bd73ff07e14cafc519dac4e7b0`.

The live fixture covers one assignment. The independent source review verified that a row changes only its own flag and retains its siblings. Exact switch placement in the newer Windows UI and this revision on installed NixOS remain open.
