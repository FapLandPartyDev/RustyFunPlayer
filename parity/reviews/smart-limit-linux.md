# Independent adversarial Smart limit UI review

**Scoped FAIL pending the final tooltip no-wrap correction.** The implemented Smart limit default panel and exercised graph interactions are close to the retained original. One remaining avoidable visual detail was found in the final hover capture. Full application UI, complete mpv→serial milestone, native NixOS acceptance and release remain incomplete and are not approved here.

Production was read-only. I reconstructed original evidence, inspected original XAML/code, independently drove native graph interactions and reviewed the parent's final real-wire/mode/persistence evidence. No production edits, commits or subagents. Historical failed/ambiguous probe attempts are retained alongside successful cases.

## Original reference actually available

Contrary to the initial missing-capture assumption, `.artifacts/windows-reference-transfer-881/mfp-prior32-complete.tar.xz` contains two genuine Smart limit owned-popup bundles: `l0-popup-smart-limit` and the misleadingly named `l0-popup-speed-limit`. Both were recovered into this report's `reference/prior32/captures/` directory with native manifests, state and raw UIAutomation. They show unchanged MFP1.32.1 at96DPI,225×423 owned-window dimensions,215×413 white content, identical default curve/settings and different animation phases. These are actual captures, not renderings inferred from XAML.

Source reference: `ScriptView.xaml`, `SmartLimitPreview.xaml` and `DraggablePointCanvas.xaml(.cs)` under the retained MIT upstream source. The Smart limit panel's retained controls are not superseded by a documented final-version replacement.

## Findings and corrections

The first candidate omitted the vertical rotation and shortened the axis label to `Out`; the original uses full `Output` with AllSmallCaps and-90° rotation, as do its vertical percent labels. The final candidate uses original Roboto glyph outlines for the rotated labels and preserves their orientation/placement. The input/plot/label layout,125px plot and overall panel proportions now closely match the original.

The first candidate put the clear control after its dropdown arrow. The original has a circular clear mark before the small down triangle. Final source/captures restore that order and glyph treatment. Panel/text-line spacing was also adjusted: final white panel is215×412 versus215×413 original. Remaining approximately pixel-scale baselines, antialiasing, shadow/rounding and menu rendering differences are minor individually and together in the inspected default panel. Dynamic curve preview phases are not compared as if they were static content.

The first tooltip approximation sat above/over the point. Original `Popup` uses Left placement with point offsets. Final source anchors the tooltip's right edge and vertical offset to reproduce the original left-of-point arrangement. Early advice to blindly add25px plot inset in both directions was withdrawn after reading the original placement semantics; it was not accepted as a production finding. The final hover capture exposes a further issue: `native/final-graph/hover.png` renders `25%,` and `100%` on two lines. The original TextBlock uses its default NoWrap behavior with the single-line PopupFormat. The right-anchored candidate tooltip is constrained by available left-side width. It needs intrinsic/full text width and no-wrap styling, including a white card sized to the line, before this scoped UI review can pass. This is an avoidable detail, not an antialiasing exemption.

## Independently executed native checks

Final executable SHA256: `1017c64c3f7d86fc39fa20c3cb9d60162508807449b76812d44a33c34bd9c7c4`. Tests use recovered Nix libraries through PRoot, owned Xvfb/Openbox, software Vulkan and isolated XDG settings. This executes the native Linux ELF; it is not a booted NixOS test and uses no Wine.

`native/check-final.py` and `native/final-graph.log` record opening the actual panel, hovering an existing point, dragging with preserved pointer offset, inserting a point with a double click and deleting it with a separate double-click cluster. Saved points after normal close are exactly `(46.6,80.80000000000001)` and `(90,0)`, matching the performed pointer movement and preserving finite numerical detail. Default/hover/drag/insert/delete screenshots and settings are retained.

`native/check-cancel-trigger.py` and `native/cancel-trigger.log` close the popup with Escape during an active drag, wait until the closed trigger is painted before releasing, then reopen with the pointer outside the plot. The drag points persist correctly and no stuck hover tooltip or stale drag operation appears. The suspected stale keyed drag state did not reproduce; source keyed state is discarded when the popup unmounts. No such production bug is asserted.

Earlier private probes are preserved: one Openbox/startup attempt did not reach a managed window; its retry waits for the WM property. Initial deletion was attempted inside a continuous four-click cluster, so ClickCount3/4 did not constitute a second double click; the final probe separates clusters. Two close-state predicates accidentally sampled the white Axis Values card, timed out despite screenshots proving the popup was closed, and were replaced with the actual trigger's closed painted state. These were harness issues, not application failures.

## Final parent execution evidence independently inspected

The parent's `.artifacts/smart-limit-painted` native workflow runs the actual application with live mpv, scripted L1 input and kernel PTY serial output. Its final settings explicitly retain Speed mode, target0.75, edited curve and cleared input; the log passes. `smart-limit-speed.png` now shows a dismissed menu, actual Speed label and hidden target field, rather than the earlier `smart-limit-native-4/smart-limit-speed.png` which still showed the open menu with Value selected. That earlier screenshot is not accepted as Speed-state visual evidence.

The final fresh-app screenshot `smart-limit-restored.png` shows restored Speed mode and edited curve. The real-wire observation records exact L05999 in Value mode and20 unchanged L05999 frames under the zero Speed factor, then clearing the input resumes motion. The separately recorded SR6 emulator run passes8,316 serial commands with exact final targets. I inspected these parent-produced artifacts and assertions; I did not claim to have independently rerun the complete media/serial/emulator workflow. My separate graph runs establish the interaction cases above.

## Limits and retained gates

This review does not establish exhaustive original focused/menu/held graph visual states, arbitrary custom devices, all point-order/duplicate-input edge cases, locale formats, accessibility or all native platforms. It does not approve behavior outside Smart limit. The original-source interpolation kernel, strict motion boundaries and broader reliability evidence remain separate obligations.

The application's full compact window layout, missing retained controls, full repository/media lifecycle scope, plugin compatibility, OpenFunscripter workflow, current booted NixOS evidence and remaining engineering/release obligations stay open. Default owned-popup comparison is only this reviewed subset. The final release and complete priority-workflow gates must not become green from this report alone.
