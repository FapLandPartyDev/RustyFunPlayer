# Independent native X11 keyboard shortcut review

**Nominal global workflow PASS. Keyboard milestone HOLD on two verified behavioral defects.** The reviewed Linux ELF SHA-256 is `7433ca0b11da8414102a04b8a7e870bc8c1d3e69d39eed4b93b220f727b1d87c`. The detached production baseline is `6681348` with the keyboard-specific change. The review used private Xvfb/Openbox and the native C# helper.

The maintained XTest workflow passed independently. MFP dispatched Left Control+A and Right Control+A distinctly while an unrelated X11 window held focus. Left Control remained held across distinct A and B chords, and the release binding fired only on release. Settings suppressed ordinary actions, captured and assigned a new chord, and restored the saved records after normal restart. Separate maintained Serial and UDP gesture regressions passed. The independent edge test also witnessed zero actions after an early release and one after a normal timed Hold. [Nominal transcript](replay.txt) · [Captured chord](keyboard-captured-menu.png) · [Persisted bindings](saved-shortcuts.json) · [First desktop log](app-first.log.gz) · [Restarted desktop log](app-restarted.log.gz)

## Held modifier lost during Settings close

A separate test held left Control, used the actual Settings window, then sent A after the window-manager close. An independent server keymap query confirmed Control was still physically held, and the unrelated window still held focus for the second chord. The application dispatched the action bound to bare A instead of Control+A. The monitor starts a fresh pressed-key map at an editor epoch and does not seed the physical key state. [Keyboard state and action order](../independent-edges-retry.bXI6tPU2/held-through-close.json) · [C# log](../independent-edges-retry.bXI6tPU2/app.log.gz)

## Handle repeating receives no server repeats

The reviewer explicitly enabled global and per-key X autorepeat. The unrelated focused client received 37 F10 core KeyPress and 37 KeyRelease events over one 2.1-second hold. A second XI2.1 observer on the root window received just the initial RawKeyPress and final RawKeyRelease, both with flags zero. The assigned Press action with Handle repeating enabled ran once. The non-repeating F11 binding correctly ran once. These observations rule out an XI repeat flag decode error as the cause under this server. [Raw and core input receipt](../independent-raw-repeat.QfduV2TP/repeat-receipt.json)

Input-kind and output-generation checks isolate keyboard events from Serial and UDP descriptors. A closed XInput socket clears the keyboard's pending state when observed, but retry currently waits for a different activity epoch. The raw event mask does not subscribe to device hierarchy changes, and physical device hotplug remains unverified. This review covers X11's base keyboard mapping. Active non-base layouts, Wayland, mouse/gamepad, installed NixOS for this candidate, and matched original visuals remain open.

Earlier independent scratch attempts are preserved. The first runner invocation needed Bash because the script lacked execute permission. A subsequent edge fixture needed a readiness probe because its first chord arrived before the C# catalog was ready. No production files were edited.
