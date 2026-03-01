# Independent popup interaction fix recheck

**PASS for the reviewed popup fixes and tested X11 interactions.** This closes this review's stale-focus and missing-held-repeat findings for the tested binary. It does not approve the complete mpv→serial milestone, full popup interaction/visual inventory, current booted NixOS, other native platforms, or final release.

Production was read-only. I independently ran the recovered native driver with a task-owned output directory, then extended a private copy to close/reopen the popup during a held press. No production edits, commits or delegated agents. Original failed review and reconstructed Windows evidence remain unchanged in the parent directory.

## Binding and execution

Binary: `target/debug/multifunplayer`, SHA256 `330dc70ecf7e88a822cf901e285786e0daaaf5c5c5af80f5050f63ce305a5ed4`. It was executed through `.artifacts/recovery-tools/run-current-mfp` using recovered Nix libraries under PRoot, owned Xvfb/Openbox, software Vulkan and isolated XDG settings. This is native Linux ELF execution, not a booted NixOS test or Wine.

Commands, with absolute workspace paths supplied in the environment:

```sh
MFP_APP_WRAPPER="$PWD/.artifacts/recovery-tools/run-current-mfp" \
MFP_STEPPER_OUT="$PWD/.artifacts/review-resumed-ui/fixes-recheck/runtime" \
/home/node/.nix-portable/bin/proot -b /home/node/.nix-portable/nix:/nix \
/nix/store/lb0394iz6d5lp0w05fji3zadj7a1yyi1-python3-3.14.10-env/bin/python \
.artifacts/review-resumed-ui/fixes-recheck/check.py target/debug/multifunplayer
```

The second run substitutes `check-close.py` and `close-runtime`. Both exited0. Logs, screenshots, exact saved values and frozen drivers are retained. `motion.rs`, `widgets.rs`, wrapper and binary hashes remained unchanged throughout this review. The parent changed `tools/gui/serial_probe.py` while this ran; this independent driver did not import that module, and no review approval is attached to that changed test file. Before/after manifests make the distinction explicit.

## Rechecked findings

The focus underline now queries actual focus at paint time. A pointer click inside the speed editor painted the primary underline before any edit; the native driver explicitly waited for this and retained `runtime/focus.png`. The prior caret-plus-gray-underline symptom no longer reproduces. The current implementation avoids a nested popup render entity and uses direct overlay content plus a paint-time underline.

The +/- controls step immediately on pointer down, then repeat while held. The fresh run observed the first change before release and another held change. It moved the pointer outside and released, then compared the numeric text area after0.15s and another0.6s; it stayed unchanged. The private second run closed the popup while the pointer remained held, released outside, reopened it and observed the same numeric area across0.8s; the old task did not resume. Current source guards active window, popover-open status, selected axis and repeat-button focus, and drops the task on release/outside release.

The implementation declares a portable500ms delay and33ms cadence, with acceleration after100 steps. This is a documented platform timing variation, not an assertion that the captured original Windows configuration's exact repeat rate was measured here. The original RepeatButton workflow is restored. No exact timing approval beyond the observed immediate/held/cancel behavior is claimed.

Focused wheel and keyboard stepping also passed. The initial unfocused wheel did not change speed; after focus, one wheel increment saved exactly `2.3456789 + 0.1 = 2.4456789`. Up on the normalized HomeTarget saved exactly `0.2 + 0.01 = 0.21000000000000002`. Display rounding did not quantize the saved speed or delay values. The first saved delay was `6.123456789`; the private close/reopen probe added exactly one further immediate0.5 increment, saving `6.623456789`. Normal application close returned0 and persisted valid settings. These runs did not reopen the application from that file, so persistence is verified, restoration is not newly claimed.

## Visual scope and limits

The recovered original default speed/home owned-popup captures remain the basis for the earlier close-default-content assessment. Current inspected native frames retain13px labels,150px speed editor,220px panel content width, contiguous time/percent suffixes, one space before speed units, original help glyph/text, separate popup groups and compact numeric/switch placement. The new focus and held-button frames remain visually consistent with those defaults. Pixel-scale antialiasing/baseline, shadow and switch rendering differences remain minor in these reviewed states.

Original Windows focused, hovered, held, keyboard and wheel states were not recaptured in this run; no exhaustive interactive visual parity is asserted. Exact repeat cadence, acceleration, keyboard-held-button repeat and all input-format/locale/boundary cases are not exhaustively tested here. The current global600×480 default window, missing toolbar controls, smart limits, repository/media script lifecycle, full feature inventory and complete native NixOS/platform evidence remain open. Scope is intentionally the two fixed findings plus the concrete interactions above, not a replacement for the full UI/workflow/release gates.
