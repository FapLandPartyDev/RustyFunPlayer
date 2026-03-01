# Resumed independent speed/home popup review

Scope: current speed-limit and auto-home popup groups only. Production was read-only; no source edits, builds, VM starts, commits or delegated work. The server restart removed the previous temporary tooling/review directories. This review reconstructs the original selected Windows bundles and inspects restart-surviving native candidate screenshots plus frozen source. No fresh native interaction execution is claimed.

Scoped result: **FAIL / incomplete pending focus-state correction, repeat-button behavior, and resumed native interactions.** The default popup content is now visually close; full application UI/workflow/NixOS/release approval remains FAIL/incomplete. The existing 600×480 default window, missing toolbar controls and other main-layout differences are outside this popup slice and remain open.

## Retained and reconstructed evidence

Original bundles were extracted selectively from `.artifacts/windows-reference-transfer-881/mfp-prior32-complete.tar.xz` and `mfp-additional-native-evidence.tar.xz`, retaining client/window PNGs, manifests, state and raw UIAutomation. Selected original states are `l0-popup-speed` and `l0-auto-home-top4`; the misleading `l0-popup-speed-limit` state is a smart-limit panel and was not substituted. Original windows identify unchanged MFP1.32.1 with pinned native WPF9 and96DPI. Original owned-popup sizes are230×123 and230×186, including5px shadow margins; white content is220×113 and220×176.

Candidate files are copied unchanged from `.artifacts/motion-popup-contiguous-units/{speed,home,speed-focused}.png`, full600×480 native GPUI frames. Their original temporary capture driver/build logs were lost in the restart, so these are retained author captures, not an independently re-executed source-bound runtime approval. Frozen current source and hashes are included. No complete archive or screenshot provenance is fabricated.

## Visual findings fixed before this review

The implementation now uses13px popup and input text, matching original label sizing, and a150px right-aligned speed editor. The earlier12px labels and160px fill had compressed labels and shifted the inside-script switch/input group, so they were avoidable layout differences rather than raster-only deviations. These findings are visibly resolved in the surviving latest captures.

The unwanted component suffix gap/end padding is also corrected. Candidate time/percent values now render `5.00s` and `50%`, with a single explicit space before `units/s`. The independent standard-library PNG probe measured the white gap between the final zero and first unit glyph as4px in the original speed capture and5px in the candidate. The final suffix ink is2px farther right relative to the white card's left edge. Minor font rasterization, approximately pixel-scale baselines, switch/shadow rendering and antialiasing differences remain. These are minor in the default content comparison individually and together; they do not approve untested interactive states.

Both separate original popup groups, labels, +/- columns, enabled/inside-script switches, green enabled icon, inverse speed units, Help glyph and matching explanatory text are present in source/captures. Default dimensions preserve the compact original panel proportions. The help tooltip was exercised by the interrupted review according to its inherited progress report; this resumed review confirms its source and glyph, without claiming a new tooltip interaction run.

## P2 — Focus underline is stale in the retained focused state

`candidate/speed-focused.png` shows the insertion caret inside the numeric value while its underline remains gray (`#757575`) rather than the intended focused primary (`#718792`). Current `motion.rs:numeric_row` still derives the border once from `focus_handle.is_focused(window)` while input focus is rendered separately. The interrupted reviewer had independently observed this persisting45seconds on an earlier13px/150px binary. That duration is historical progress information, not a fresh repeated observation after restart. The latest retained screenshot independently confirms the visible symptom still exists.

Investigate focus notification/render invalidation and verify pointer and keyboard focus/blur on the actual rebuilt application. Preserve input precision and text selection while fixing the underline; don't use rounded text reparsing or a border-color-only test as proof that editing works. The exact internal cause is unproven; merely changing to focus-within may not address stale parent rendering.

## P2 — Ordinary buttons omit original held repeat stepping

Original raw UIAutomation identifies speed controls15/16 and home controls17/18,31/32,45/46 as `RepeatButton` (`PART_NumericUp` / `PART_NumericDown`), with keyboard focusability true. Current `step_button` constructs an ordinary `gpui_component::Button` and registers a single `on_click` in `numeric_row`. The frozen component and foundation button sources contain no held-repeat timer or repeat event handling. A held pointer therefore has no implemented path to repeatedly step the setting before release.

This is a real numeric-editor workflow difference, independent of minor font/style allowances. Microsoft documents that [RepeatButton repeats activation while held](https://learn.microsoft.com/en-us/dotnet/api/system.windows.controls.primitives.repeatbutton?view=windowsdesktop-9.0), governed by its delay/interval. Add the actual held-repeat interaction and verify it stops on release and when the popup closes. Establish original timing through appropriate native evidence where required; this review does not invent an observed repeat rate. Keep keyboard focusability: the original UIA shows these buttons are focusable, so removing them from keyboard traversal is not justified by a guessed WPF convention.

## Remaining validation

The native toolchain, Python image decoder, Xvfb/Openbox and shared libraries previously installed under `/tmp` are absent after restart. The retained executable alone does not establish a working restored desktop environment. No new launch, focus, typed edit, keyboard step, held-repeat, settings restart, emulator or NixOS run was performed by this resumed reviewer. Full popup acceptance needs those resumed interaction checks after the findings are fixed, against the final binary/source. Parent is restoring the environment. Existing useful historical test results keep their original scopes.
