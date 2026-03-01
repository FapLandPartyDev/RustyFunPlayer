# Compact Input settings and native controller shortcuts

Independent matched-state review passed the default RawInput and XInput settings views at 500 × 280 and 500 × 228. Keyboard and pointer entry both saved the same exact right-thumb value. The review exercised keyboard focus through the pointer height field, numeric limits, and retention of the Input page and selected backend when reopening Settings. [Integrated review](compact/integrated-review.json) · [Numeric controls review](compact/controls-review.json) · [RawInput](compact/raw-default.png) · [XInput](compact/gamepad-default.png)

A separate booted NixOS test used Linux uinput and evdev with the native C# helper. Two controllers repeated independently. The right stick emitted exact absolute values of 2/3 and 1/2. A connected Hold completed, and a second armed Hold stopped when the controller was unplugged before its deadline. Both passes survived a normal application restart. This run used a frozen diagnostic executable wrapped with the Nix package's dependencies. [Independent kernel review](kernel/report.json) · [Kernel observations](kernel/observations.json)

Earlier numeric precision, held-input, device mapping and unplug timing failures remain under [prior](prior/). Physical-controller variants, stick-direction buttons, broader axis calibration, and installed release validation remain open.
