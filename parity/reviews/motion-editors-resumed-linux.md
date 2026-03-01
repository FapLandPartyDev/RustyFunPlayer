# Resumed independent Rust component review

Result: the inspected shutdown/persistence slice and tested basic numeric editor behavior pass within the scope below. Complete popup interaction parity remains **FAIL / incomplete**. Full workflow, close visual parity, current native NixOS, plugins and release are not approved.

Production files were read only. Experiments and recovered tooling are under this artifact directory. No production changes, commits or subagents were made. The cancelled review's temporary files did not survive the server restart; this report does not reconstruct unobserved success from them.

## Native numeric editor checks

A private copy of the retained native executable was tested with source-independent settings and actual X11 mouse/keyboard actions. Its SHA-256 is `b5f7baeefc8dcf469d4d24d581bb4039bc7efdffe36aa52c71988796d17c005c`. The original build log was lost during restart, so this black-box result identifies that executable, rather than claiming a fresh build of the current source.

The test used actual normal application close and startup, with isolated configuration. Non-round speed `2.3456789`, delay `5.123456789`, duration `3.98765`, and home target `0.2` survived untouched focus/blur exactly. After restart, keyboard Up increased speed by `0.1` and delay by `0.5`; Down reduced duration by `0.5`, retaining the raw values rather than reparsing their rounded display. A further actual restart followed by clicking speed Plus and delay Minus preserved the expected arithmetic values exactly when closed. Saved settings, screenshots, the executable hash, probe and results are retained here.

`precision-result.json` and `precision-run-buttons.log` record the final result. Earlier environment/probe failures are separate logs: unavailable GLIBC symbol version, a missing parent DISPLAY, and XKB's host shell inheriting incompatible library paths. These were harness failures, not application failures. The final probe completed successfully and cleaned up its owned Xvfb, Openbox and app processes.

Runtime recovery uses existing Nix-store Python/Xlib/Pillow, Xvfb/Openbox and Mesa software rendering under PRoot. This runs a native Linux executable without Wine. It does not establish a booted NixOS result, physical serial behavior, packaging compatibility, or a fresh source build. The app alone receives its recovered library path and an explicit glibc 2.44 loader; passing that path to Xvfb makes its host-shell XKB subprocess fail. `runtime.json` records the initial loader discovery; `precision_probe.py` records the final glibc 2.44 substitution.

## Remaining interaction findings

**P2: hold-to-repeat and focused mouse-wheel stepping are absent.** Original MFP pins MahApps.Metro 2.4.9. Its NumericUpDown uses RepeatButton controls for Plus/Minus, with a 500 ms initial delay, and handles focused wheel stepping by default. The current motion editor uses ordinary Button.on_click and its NumberInput wrapper has no wheel or repeat handler. A held click therefore lacks the original repeat workflow, and a focused wheel does not perform the original numeric step. These are actual missing control workflows, not a request to clone irrelevant CLR details. Basic click/keyboard success cannot approve full popup interaction parity. Complete these workflows or retain the popup requirement as unfinished.

The exact official control source is retained as `NumericUpDown-2.4.9.cs`: [pinned MahApps source](https://raw.githubusercontent.com/MahApps/MahApps.Metro/2.4.9/src/MahApps.Metro/Controls/NumericUpDown.cs). Relevant methods are ChangeValueBy, SetValueTo and OnPreviewMouseWheel, and the RepeatButton template parts. The original MFP XAML binds the home target to a normalized value with interval 0.01.

The separate UI reviewer observed the old popup's focus underline staying gray despite a caret; parent has introduced a reactive MotionPopup render view to fix overlay invalidation. That source change was not part of this executable test and remains unverified here. No focus-fix approval is implied by this report.

## Non-blocking numeric observation

For a home target seeded to `0.2`, a single Up in the port stores `0.21` (`0x1.ae147ae147ae1p-3`). The original control source performs normalized `0.2 + 0.01`, yielding `0x1.ae147ae147ae2p-3`, whereas the port steps the displayed percent then divides by 100. This follows a real input action, but no motion-wire, visible application or real-plugin difference was demonstrated. Under the revised observable-behavior policy, this one-ULP observation alone is not treated as a new component blocker. Existing exact engine tests must remain intact. If a real wire or plugin dependency exposes it, step the normalized model value directly.

## Shutdown and settings source assessment

The owner Barrier publishes earlier admitted actions before acknowledging completion. SavedDesktop stops and joins the serial worker first, drains accepted motion/settings controls, reads the final owner snapshot, and joins the playback owner outside GPUI. The current producers stop admission with view release. This is sound for the inspected flow, and the meaningful queued-control close/restoration unit test covers dropped completion handles rather than assuming UI snapshots were current.

An ordinary serial unplug/read/write error becomes SerialWorkerStatus::Failed and the serial thread returns normally; it does not make SerialWorker.shutdown return Err. Its Err path is a thread panic. Therefore an unplug-at-close data-loss bug was not demonstrated by the early-return hypothesis. No additional speculative failure-policy requirement is imposed here.

The main entry point validates finite motion settings before starting the owner. New typed motion persistence preserves inactive map entries and derives saved active values from the owner. Existing serial range checks and atomic storage remain useful passing code. Source review found no new blocker in this subset. Reload/media-read invalidation remains partial lifecycle work, explicitly outside a complete workflow acceptance claim.

The parent is restoring compilation and testing the current focus change separately. `source-hashes.json` is a source-review snapshot; current source may continue changing. No claim is made that these hashes identify the retained pre-restart executable.
