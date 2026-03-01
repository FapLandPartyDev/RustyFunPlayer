# Independent per-axis File / Offset / Scale review

**Scoped PASS** for the implemented default information/adjustment panel's close visual layout and tested native controls. The final-version File group chooser and other retained controls remain open. This is not complete File workflow, whole-interface, NixOS-current-build or release approval.

Production was read only. I launched an isolated native Linux GPUI session on a private owned Xvfb/Openbox display/configuration, without an OFS peer or VM. Parent separately ran the real OFS/PTY and mpv workflows. No production edits or commits were made by this reviewer.

## Frozen candidate

Final independent run `native-build5/result.json` binds these identical start/end hashes:

| Input | SHA256 |
| --- | --- |
| Native executable | `a10c845c0578edfd9d35720525f4436ab9578707375acfb684c937a4abc115da` |
| `app.rs` | `878f64c2bd58820dc4a49603cc2d83a35980c1dcb47d4b6ad15b753cca39a2f4` |
| `app/motion.rs` | `e3a141b1a06dde132cd5f3d015ce3ac626dd9d0e761250ecffc5293e5b314c67` |
| `app/settings.rs` | `5a56454f35286ac9d7e1623d2aa38a78d13a61929cf7c07e9d8f08d34b2dfef7` |

The build5 log and reviewed sources are retained. The earlier `native` and `native-final` runs/captures remain historical, including the small default slider knob and full-width endpoint mapping; their passes do not certify the final source. All final statements below refer to build5.

## Close visual comparison

I inspected authenticated original `reference/windows-1.32.1/native-initial/l0-settings-expanded.png` and current `native-build5/default.png`. Both have disconnected MPV, L0 selected, empty File information, offset 0 and scale 100%; original client is 600×538 and candidate 600×920. This is a comparison of the axis card's implemented controls/body, not matched whole-window geometry. Extra empty client height and the existing missing main/axis toolbar controls are outside this narrow pass.

The candidate preserves the original right-edge expander, expanded toolbar separator, File row/underline, second-row Offset editor and Scale slider/readout. The expanded body is 94px tall with 20px side inset, matching the original grouping/density. Labels, numeric units, colors and percentages sit in the same horizontal columns. The original default scale thumb is about 20px and centered near x318. The final candidate has the same diameter/default x318, with 10px reserved at each end of the value-mapping area. Native 1%/400% captures show the thumb remains inside the outer rail; no actual original min/max capture is claimed. Pointer mapping and painting now use those same inner bounds.

The two avoidable initial slider differences were corrected before this pass: the small generic knob/track presentation, then the thumb travel extending beyond the outer rail and shifting 100% about 6px left. `native/default.png`, `native-final/default.png` and `native-build5/default.png` preserve those stages.

Remaining default-state deviations are minor individually and together in this scoped panel: approximately 1px horizontal label/control shifts, small text/baseline/shadow differences, and the offset underline about 5px higher relative to the File underline than the original. The original underline gray is 118 and candidate 117. The original File underline is y373 and numeric underline y409; candidate is y376/y407. Those differences do not rearrange the rows, change density or hide controls. `underline-observations.json` records the samples. The final panel is visually close enough for this implemented-controls milestone under the revised minor-deviation policy, not pixel-identical.

The provided public 1.34 groups image `.artifacts/sync-options-patreon/1.34-script-groups.png` shows the retained File grouping selector, entries/indicators and actions. Candidate currently displays source/name information without that selector. **The full File group workflow is still missing and is not passed by this review.** The current loaded File hint/name presentation is broadly consistent with that row, but opening/selecting/clearing/managing group entries needs separate implementation and review. This scope does not freeze the informational div as the final File control or approve its selection/copy/accessibility behavior.

## Independently exercised native behavior

`check.py` drove the final actual executable through X11; screenshots and saved settings are in `native-build5/`:

- Open, close and reopen the axis panel with the right expander; final expanded state serializes true.
- Enter a negative offset of -0.3, commit, focus the axis header, hover the Offset editor and wheel up without editor focus. The saved raw offset equals IEEE double (-0.3+0.1) exactly: `-0x1.9999999999999p-3`, not a rounded replacement. `exact-offset-observation.json` records this check.
- Focus the scale slider, Home to 1%, End to 400%, then use Home/PageUp/Right to obtain 50%. Double-click the rail resets it to 100%; setting 50% again persists exactly 0.5. Final min/default/max/half/reset screenshots were inspected.
- Switch to L1 and observe its default 0/100% values, set L1 offset 0.7, return to L0 and retain its independent offset/50% scale. Saved L1 offset is exactly 0.7 and scale 1.0.
- Drop a lowercase `.funscript` with spaces in its filename directly on the File row. The selected axis loads it and displays the actual directory/name. Close/reopen retains the row/adjustments during the session.
- Normal application exit 0 and exact stored settings. Keyboard activation of the expander itself, long/Unicode labels, malformed persistent settings, loaded group selection and current packaged NixOS behavior were not exercised here.

Source agrees with the retained controls: Offset interval 0.1 and hover-wheel behavior, Scale range 0.01..4 in 0.01 increments, normalized double values from whole percentage points, per-axis ownership, default reset only when changing value, and shared expanded visibility. The full script/motion engine is not re-approved by a source-only check.

## Parent workflow evidence inspected

Parent explicitly confirmed `axis-adjustment-inset-ofs.log`, `axis-adjustment-inset-mpv.log` and `.artifacts/ofs-research/desktop-axis-adjustments-inset` came from the same final `a10c845c...` binary. Logs, relevant captures, saved settings and raw wire are copied under `parent-workflow/`; this distinguishes parent execution from my independent isolated native run.

The real OFS test uses the original external peer and kernel PTY. Its driver waits for five consecutive L0 frames after each adjustment: 10s offset→3200;50% scale→4100; double-click reset100%→3200; restored50% before save→4100. The saved file records axis_expanded=true, L0 offset 10.0 and scale 0.5; normal disconnect/shutdown/restart of the existing OFS scenario also passes. I inspected those assertions, images and saved values. This is meaningful live engine/output evidence for these controls, not a mocked slider-only check.

The same candidate's existing host mpv smoke reports PASS for its rendering/connection/play/pause/heatmap/file-drop/marker scenario. This report does not turn that into completion of the earlier timed-out full NixOS mpv suite. New booted NixOS evidence for this axis-panel build remains open.

## Unfinished acceptance

The complete 1.34 File/group selector/actions, other missing axis/global controls, all undisplayed workflows and keyboard/accessibility details remain open. This scope has one authenticated original default panel image; it does not establish original hover/drag/tooltip/loaded/extreme-state or high-DPI/alternate-layout parity. Minor accepted default differences above remain recorded. No full feature, whole-interface, current-build NixOS or release pass is granted.
