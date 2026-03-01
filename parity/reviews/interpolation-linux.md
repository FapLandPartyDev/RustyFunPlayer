# Independent interpolation popup review

**Scoped PASS for the reviewed interpolation popup and recorded native interactions.** No blocker was found in this slice. This is not complete UI, mpv→serial milestone, current booted NixOS, plugin, cross-platform or release approval.

Production was read-only. I inspected original captured/XAML evidence, independently ran the native popup and reviewed the parent's separate wire/restoration artifacts. No production edits, commits or subagents. Sources and executable remained byte-identical across the independent tests; before/after manifests and frozen source are retained.

## Binding and original reference

Final tested executable SHA256: `6f56f014834ed6dc3745216c872bd66ff1bcd1b53b4fd1747eb96bd10edb2c5e`.

The genuine original popup is `l0-interpolation-top4` from the additional native Windows capture bundle. Its copied client/window PNGs, raw UIAutomation, state and authenticated manifest are retained under `reference/`. It records unchanged MFP1.32.1 with pinned WPF9 at96DPI, light theme, Pchip selected and a190×166 owned popup. Misnamed prior32 panels are not substituted. Original source references are `ScriptView.xaml`, `InterpolationPreview.xaml(.cs)` and the original four-value `InterpolationType` enum.

## Visual and source comparison

The candidate preserves the original separate toolbar icon/popup,160×80 checker plot, eight evenly spaced keyframe dots,50% endpoints, compact Type selector and Linear/Pchip/Makima/Step choices in their original order. Explicit plot coordinates use the same downward Y direction as the original preview. Both call the playback interpolator to draw the sampled curve. The sampled preview follows the original per-segment0.01 stepping and excludes the final segment endpoint as the original does; the visible last endpoint dot is therefore not mistaken for an omitted Step segment.

Original and candidate default content are close. The candidate white card is approximately5px taller, mostly blank lower padding; typography/baselines, round corners, shadows, checker/background rendering and dropdown styling have small native rendering/spacing differences. The shared checker helper preserves the original10px cells and4px/8px phase; its8.0 argument is the vertical offset, not a different cell size. Those deviations are minor individually and together in this reviewed panel. No control is missing from the original interpolation popup. Its original selector has no clear button, and the candidate correctly supplies none.

The preview generates a new random example on mouse down. The Rust generator has the same visible family of eight-point level runs but uses different level weighting/random sourcing than `Random.Shared`; no identical random seed sequence or statistical RNG compatibility is claimed. This disposable presentation example is not a script or a playback value. Under the revised user-visible compatibility policy, that difference does not block this component; the interpolation formulas and actual playback remain exact obligations.

## Independently executed native interactions

The final private driver is `native/check-final.py`, with `native/final.log`, screenshots and saved settings under `native/final-runtime/`. It ran the actual application with owned Xvfb/Openbox, isolated XDG settings and software Vulkan through the recovered Nix-library/PRoot environment. This is native Linux ELF execution, not Wine and not a booted NixOS test.

I opened the default Pchip popup, clicked its plot and observed a new set of keyframes/curve while the interpolation type stayed unchanged. I then selected each of the four menu entries through a painted hovered item. Independent screenshots show Linear, Pchip, Makima and Step with the same regenerated keyframe positions and the appropriate changed curve geometry. Changing the type therefore refreshes the curve without incorrectly regenerating its example. Normal application close returned0 and saved exact `interpolation: "step"`.

Two earlier private attempts timed out on a closed-menu pixel predicate that sampled the popup's shadow: the photographed attempt had already selected Linear and closed the menu correctly, but that pixel was244 instead of the assumed background245. The final driver samples below the shadow and explicitly waits for the painted item before clicking. All attempts remain retained; no application failure is inferred from those harness errors. Keyboard selection of Step is supported by the separate parent workflow below; I do not relabel my pointer-driven all-options run as four independent keyboard tests.

## Parent workflow evidence inspected

The parent's `.artifacts/interpolation-reviewed` run passed actual GPUI→mpv→script→kernel PTY serial playback. It observes a non-Step moving stroke before selection, then selects Step through the menu and requires exact L03000 on the wire. It saves the preference and restarts the real application, with `interpolation-restored.png` showing Step restored. The final default/regenerated/Step/restored screenshots and relevant logs/settings are hash-bound in `parent-evidence-hashes.json`.

I inspected these separate execution artifacts rather than claiming to have independently rerun the whole media/serial workflow. The parent's emulator and behavioral checks retain their own provenance. My fresh native run establishes the popup interactions and all four visible choices above.

## Remaining scope

This review does not establish all focused/menu states against separately captured Windows equivalents, other themes/DPI/native platforms, every locale/accessibility path or exhaustive preview RNG behavior. It does not replace backend numerical differential tests, persistence migration, reliable I/O checks or native NixOS validation.

The full main layout, remaining retained controls/features, remaining motion UI, broader workflows, OpenFunscripter, plugin execution/views, current NixOS checkpoint and engineering/release obligations stay open. Full release and the complete priority-workflow gates remain closed.
