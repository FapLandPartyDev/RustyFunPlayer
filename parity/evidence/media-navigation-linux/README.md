# Auto-skip and AB loop on native Linux

Independent review ran the GPUI application under X11 with real mpv and an
ordered IPC peer. The reviewed executable SHA-256 is
`44129b186e256f0ca2f01396ced8bfd6fda2b2d3aa442627beff7a2fc1b84c4b`.

- Real playback sought to 6.0000 seconds for a script starting at 8 seconds.
  Replacing the media with another 30-second file kept mpv's duration unchanged
  and applied the new script's offset. Disable and disconnect canceled pending
  seeks. A single reconnect click worked after backend EOF.
  [Exact results](independent-results.json)
- Either event order, duration before path and path before duration, started
  Auto-skip. The additional protocol replay supplied a replacement path without
  a fresh duration. The initial implementation canceled the timer on the first
  order and missed replacement. The corrected implementation arms it on an
  accepted resource as well as on duration.
  [Ordered replay](event-order-results.json)
- Typing `-2.26` snapped to `-2.3`. The focused wheel stepped to `-2.2`, and
  the unfocused wheel left it unchanged. The field and menu show a single
  decimal place and retain the saved setting.
  [Focused field](focused-offset.png)
- A and B can be set in either order. Completing a loop seeks to A, playing
  across B repeats from A, Repeat chapter selects the current chapter, and
  Clear or seeking beyond the loop clears it. The native test verifies real
  mpv position and exact seek bytes independently of the GUI's chapter tooltip.
  [Active loop](active-ab.png) · [Exact IPC trace](real-mpv-loop-wire.jsonl)

The lifecycle candidate before the numeric wheel refinement passed the existing
real mpv/serial and OFS/serial workflows. The independent SR6 emulator accepted
38,527 mpv and 17,394 OFS commands. The final candidate passed Clippy with warnings
denied and all 185 workspace tests.
[mpv replay](mpv-final-emulator.log) · [OFS replay](ofs-regression-emulator.log)

Matched final-version visuals, private 1.34.6 AB-loop refinements, and the
installed NixOS run remain open. The public release post does not specify the
details of the AB-loop refinements.
[Release announcement](https://www.patreon.com/yoooi/posts/multifunplayer-6-152637601)

The booted NixOS rerun reached Set end, then timed out waiting for the menu to
paint after moving the pointer off the trigger. The maintained desktop test
now waits for the menu surface while the pointer remains on the button.
[Guest failure](nixos-menu-open-failure.txt) · [Captured state](nixos-menu-open-failure.png) · [IPC](nixos-menu-open-failure-wire.jsonl)
