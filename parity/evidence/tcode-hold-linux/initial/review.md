# Frozen predecessor Hold review

The independent review exercised the Linux ELF with SHA-256 `59cee3a15bcfdfdf454e564ae917fb9ece0c45a47ae748434215ef148c23a110` on private Xvfb display 174 with a kernel PTY and the packaged native C# helper.

The Shortcut editor captured SAME, added Button Hold, painted defaults 1000 ms and −1 ms with OnRelease, and accepted exact edits of 575 ms and 1325 ms. WhileHolding disabled Maximum, and clicking its step button had no effect. Minimum still stepped to 576 ms in that mode. Switching back to OnRelease enabled Maximum, which stepped to 1326 ms. The registered C# action was assigned in the editor. Both values and WhileHolding restored exactly after a normal exit and restart. The independently chosen Hold fired from a real PTY press before release in both processes. The legacy Button Press binding remained intact. [Defaults](hold-defaults.png) · [OnRelease edits](release-values.png) · [Disabled Maximum](disabled-max-step-ignored.png) · [Enabled Minimum](holding-minimum-step-enabled.png) · [Enabled Maximum](release-max-step.png) · [Restart](restored-hold.png) · [Saved settings](gui-saved-shortcuts.json)

**Acceptance HOLD on this predecessor.** The reviewer sent the next SAME press, observed the legacy barrier action, then disconnected Serial via the actual GPUI button. The PTY closed at 51.4 ms. At 593.1 ms the Hold action ran from the retired press. [Timing](stale-disconnect.json) · [Application log](app-first.log.gz) · [Disconnected desktop](serial-disconnected-during-hold.png)

The selector was accessible, with the Invoke type label wrapping across two lines in the compact window. Both processes closed normally. This predecessor evidence remains preserved for the successor retest.
