# Independent OFS desktop UI review

**Functional/visual UI parity: FAIL / incomplete. Matched original OFS visual acceptance: UNVERIFIED.** The new native desktop path has useful executed evidence, but the retained OFS controls/shared source workflows are not complete. No full OFS→serial milestone or release approval is granted.

Read-only production review; no source edits, commits or new peer process. The parent requested that the actual OFS peer not be started alongside another test, so I inspected its supplied native screenshots, smoke driver/log/settings and current source, rather than launching a competing peer/harness. This report distinguishes those parent execution artifacts from my static review.

## What exists and has evidence

The candidate exposes OFS source membership, source status, Connect/Disconnect, the original20px MotionPlayOutline Auto-connect icon next to the19px connection icon, expanded Endpoint and Force seek controls, and the explanatory Force seek help text. The body keeps the original horizontal grouping: endpoint on the left, Force seek/switch/help on the right. Default scan timing2500ms/5000ms matches the original defaults. The Force seek and Auto-connect settings are persisted.

Parent execution `.artifacts/recovery-tools/ofs-gpui-second.log` reports a passing actual GPUI→original OFS peer→script→PTY workflow, exact seeks/play/pause and restart settings. `.artifacts/ofs-research/desktop-native-2` retains settings/connected/seek/restarted screenshots and serial bytes. Its saved file identifies OFS, normalized endpoint, Force seek=true and Auto-connect=true. These are real candidate execution artifacts, not proof of original-layout parity.

## P2 — Endpoint control/workflow differs materially from the original UriBox

Original `OfsMediaSource.xaml` binds `UriBox` with Scheme=ws and CanEditPathAndQuery=false. `UriBox.xaml` composes a fixed/disabled scheme display, `://`, separate host and port inputs, a displayed locked path, scheme/ip-host/port/path helper-text metadata and a common bottom border. The template also sets DecorationVisibility=Collapsed, so this source-only review does not assert those helper labels are visibly rendered; confirm that detail in a genuine native capture rather than adding them speculatively. The scheme is not a general editable dropdown in this single-scheme configuration, and ordinary UI edits cannot replace the path/query.

Candidate `source.rs:ofs_controls` instead renders one ordinary boxed `Input` holding the complete URI. Supplied disconnected/connected screenshots visibly show this replacement. Host and port no longer have their own edit targets/tab stops, and users can edit scheme/path in the free-form field. This is an omitted control structure/workflow, not just a minor font or shadow variation. Preserve the segmented editor and locked pieces; do not infer that successful connection through a free-form field approves UI parity.

## P2 — Source tabs do not expose the retained selected state

Original `MediaSourceView.xaml` uses NonReloadingTabControl/TabItem headers; its theme supplies14px bold header text, selected2px underline and12% fill, selected opacity1 versus unselected0.82, plus the TabControl selection/keyboard behavior. The95×36 header footprint is preserved in the candidate, but `source_tab` is an ordinary ghost Button with no selected-state styling or tab selection semantics and only an on_click assignment.

With both MPV and OFS shown, current source code provides no persistent visual distinction for which source's settings/connection toolbar is selected, and it does not implement the original tab-arrow/Home/End workflow. This is visible hierarchy/interaction work, not a blanket native-font exception. The original selected animation may vary slightly under the revised policy, but the selected state and tab behavior must remain available. This is source-derived; no fresh original OFS tab screenshot or independent native keyboard trial is claimed here.

## P2 — Common settings opens MPV-only content and omits scan controls

The shared gear is still labelled Common settings but always opens `MPV IPC endpoint`, including while OFS is selected. Original `MediaSourceView.xaml` opens Media source settings with editable Scan delay, Scan interval, a close control and initial-delay help/restart explanation. Those values are persisted and used by the original scan loop.

The candidate OFS scan hardcodes2500ms and5000ms; no corresponding desktop scan preference or controls exist. Thus the initial default auto-connect smoke can pass while the original configurable auto-connect workflow is missing. This shared-source feature existed before the OFS UI addition, but OFS's Auto-connect workflow depends on it and its omission must remain explicit. The MPV endpoint editor should not replace this shared dialog.

## Original native OFS capture search

I scanned every retained native `automation.json` Name field across the prior32, additional-native and typography archives for OFS, OpenFunscripter and Force seek. There were no matching retained captures. The archives' capture-state lists are MPV/axis/settings states; no authenticated original OFS panel image was located. `original-capture-search.json` records the search. No screenshot was synthesized from XAML or relabelled from another source.

Consequently this report cannot give matched visual PASS for OFS, even after source-derived issues are fixed. Collect native original OFS collapsed/expanded/connected/disconnected/help states and compare equivalent port content, theme, size and DPI. Until then layout judgments above are bounded source/candidate comparisons.

## Scope limits

The supplied native driver covers initial OFS membership, expanded controls, live original peer connection, PTY seeks, play/pause, disconnect, saved settings and auto-connect after restart. It does not establish all-source tab selection, the missing common scan settings, complete URI editing behavior, or original matched appearance. The restarted green-status screenshot is captured before requiring loaded script content, so it proves connection/preference restoration, not a complete fresh script playback validation by itself.

Full main-window geometry, other source integrations, global/motion controls, plugins, current booted NixOS and final release remain separate open obligations. Tested prototype/component commits may retain their explicit scope; this report must not be interpreted as a complete OFS UI/workflow gate pass.
