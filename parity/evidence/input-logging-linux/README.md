# Native input logging preferences

RawInput and XInput have separate, opt-in logging switches. At Trace level, the native Linux backends record accepted keyboard, pointer and controller gestures in the existing application log. The settings survive restart. [Public feature notes](https://www.patreon.com/yoooi/posts/multifunplayer-122740969)

Independent X11 testing enabled both switches and captured real keyboard and pointer traces. After restart the switches showed their saved values. Turning them off left the same input gestures absent from subsequent log output. The first checkbox test timed out while waiting for its visual state. A retry on the same binary used a settled pointer click and passed. [X11 first session](x11/first-input.txt) · [Earlier failure](prior/checkbox-paint.log.gz)

The booted NixOS diagnostic produced 2,950 Trace records while enabled, including keyboard, pointer and two virtual kernel controllers. It produced zero input Trace records after disabling the switches, while typed C# actions, independent repeat, exact axis samples and unplug cancellation still worked. [Native witness](report.json) · [Guest log](nixos.log.gz)

The diagnostic used a frozen executable and the packaged native helper. Current release packaging, exact raw Windows payload formatting and matched final-version Input visuals remain open.
