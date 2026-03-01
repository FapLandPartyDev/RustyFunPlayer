# Native Serial PolledUpdate on Linux

The native GPUI test selected PolledUpdate in the Serial toolbar, edited its
additional duration, and connected a kernel PTY. Real mpv loaded all six
axis scripts. At 2× playback speed, each 10-second segment used
`I5025` with the added 25 ms. L0 inversion and 50% scale changed the encoded
stroke targets. The desktop remained quiet between polled events and restored
the selected mode and time after restart. The independent SR6 emulator replayed
all 36 commands at their recorded timing.
[Desktop result](desktop.txt) · [Capture](serial-wire.jsonl) · [Replay](emulator.txt)

The independently reviewed executable SHA-256 is
`c7033b22c69ed6a4408e3b893ddfb05ec7fd24d5b6202c0356f01c6ea2de820b`.
The popup displays the original two-decimal timing error and the persisted
additional duration. [Connected](update-type.png) · [Restored](update-type-restored.png)

- A provisional build based limits on the desktop engine's sampled position.
  The independent continuous Step test measured target jumps of 598–602
  codes against a budget of 199.98. The corrected design tracks the serial
  ramp per axis and bounds the next code from both the predicted position
  and the previous target. It rounds inward and uses the encoded interval.
  On the final build, the same test measured 199-code steps in both directions.
  [First failure](initial-speed-failure.json) · [Final speed test](speed-review.json)
- SmartLimit Speed at zero holds the preceding serial target when the
  independent source axis changes. Full speed resumes on a later event.
  [SmartLimit test](smart_skip-review.json)
- Connection startup, reconnect and held serial reads discard events from
  older media. A separately reproduced unflagged seek no longer leaks an
  earlier event from the same segment.
  [Backlog test](backlog-review.json) · [First seek failure](initial-jump-failure.json) · [Final seek test](inferred_seek-review.json)
- A single-keyframe script produced no undefined command. A configured
  zero-duration Home used the minimum positive one-millisecond interval.
  [Degenerate duration test](duration-review.json)

The tests use the command trajectory after the first serial write. They do
not measure the starting physical position or hardware scheduling. Firmware
v0.4 gradients, the other PolledUpdate outputs, private release comparisons,
matched Windows visuals and booted NixOS for this scope remain open.
