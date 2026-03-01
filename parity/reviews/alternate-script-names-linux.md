# Independent adjacent alternate-filename component review

Verdict: **PASS for adjacent-file discovery and the scoped automatic conventional/alternate fallback policy.** This does not pass the full 1.34 script-group feature, group-selection/persistence UI, final-version parity, booted NixOS or release gates.

Production source was read-only. The final reviewed snapshots and hashes are in `source-snapshot/` and `identity.json`, based on HEAD `f6d9dca5cd1ff2c30ca804d5d453374b91cec667` plus the recorded working-tree changes. Private test source and output are retained under `probe/`, `probe-differential-final.log` and `probe-result.json`.

## Reference contract and assumptions

The public [1.34.6 announcement](https://www.patreon.com/yoooi/posts/multifunplayer-6-152637601) describes additional filename text after the video basename and gives conventional, dotted alternate and bracketed alternate names, with corresponding axis suffixes. [Issue #145](https://github.com/Yoooi0/MultiFunPlayer/issues/145) also illustrates pack text before the axis suffix. These support the tested naming shape; they do not specify every default-selection or grouping comparison rule.

The current component chooses a conventional group first, otherwise the first viable alternate in caller-supplied discovery order. It retains each original resource filename and directory. The separator whitelist, case folding of group labels, and requested-axis viability rule are implementation policies pending an unchanged 1.34.6 behavior run. In particular, rejecting an unseparated sibling such as `Movie2` for `Movie` is an implementation assumption; it is not represented as a verbatim public specification or an explicit user instruction. The broad public prefix description alone cannot settle that edge.

## Findings and fixes reviewed

Initial source review found that case-sensitive group keys separated a base alternate and its axis companion when only their pack-text casing differed. The corrected implementation folds keys using the existing ordinal casing path while retaining the actual resource names. Initial review also found that a nonempty Multi result containing none of the requested axes could terminate fallback before a later usable alternate. The corrected guard requires at least one requested axis before the Multi result reserves a group. These initial findings were identified by source inspection; the independent native probe ran against the corrections rather than claiming a pre-fix runtime reproduction.

No concrete blocker remains in the scoped component after these corrections. Basename matching is case-insensitive through the existing ordinal helper; axis recognition considers only text after the complete media basename, so an axis-looking portion of the media name itself is not stripped. Known suffix precedence remains supplied by the extension cache. Single-axis selection uses configured alias rank before file order. Conventional group priority and group-unit fallback prevent filling missing axes from another group in the same discovery call. Custom runtime aliases are used rather than hardcoded default axis names. The core `select_scripts` implementation remains unchanged.

The new requested-axis guard also affects conventional Multi fallback for selected-axis Reload: an unrelated-axis Multi no longer reserves a missing selected axis as null when a usable selected-axis candidate exists. This is an intentional scoped policy difference from the previous adjacent adapter's unconditional first-nonempty-Multi reservation. It must not be described as preservation of every historical `adjacent_scripts` output. Reservation is preserved when the Multi actually contains a requested axis. The baseline callable matching helpers were checked separately below.

## Independent validation

A private native Rust executable called the actual final `adjacent_scripts` and `NameMatcher` implementations against temporary real directories. Its assertions passed for 12 selection scenarios:

- Conventional files precede alternates, and configured alias priority precedes filename order.
- Dotted/bracketed alternates retain their matching axis companions and actual names.
- Mixed-case pack labels remain one group.
- Corrupt or irrelevant first groups fall through to a usable group.
- A Multi without the selected requested axis falls through.
- A conventional Multi containing a requested axis reserves the remaining requested axes as null, matching the retained reservation policy.
- The selected-axis-only conventional fallback difference is explicit and tested.
- Missing axes are not filled from a different group in one call.
- Custom runtime aliases work with supplied cached extensions.
- The current unseparated-sibling rejection policy is exercised.

Every returned resource in these cases also asserts its original directory as `origin.source`; expected filenames are compared exactly. A separate differential check compares the new alias-rank-based `axes_for_name_kind` with the actual pre-change implementation copied from HEAD, with only its crate import adapted for the private executable. **All 350 comparisons pass**, covering configured aliases, wildcard/empty/null alias entries, named and unnamed calls, and representative filenames. An empty-alias/null-name callable case also passes. This is a focused refactor check, not an attempt to extend compatibility work into unrelated CLR behavior.

The reviewer's scratch build of RustyFunPlayer initially needed the repository's existing serialport path patch and thiserror dependency in its scratch manifest; those were corrected only in scratch. Dead-code warnings come from the retained old module's unused public helpers. No production changes were made by this reviewer.

I also inspected the parent's final workspace, Clippy and native MPV smoke logs, copied beside this report. The GUI driver adds a real media transition from a cleared state to a spaced alternate filename and checks the loaded chapter marker. Those logs pass and are supplementary parent-run evidence, not an independent GUI execution by this reviewer. Earlier emulator receipts are not substituted for a final independent runtime test here.

## Remaining scope

The component returns one default selection. It does not expose all candidates, colored groups, cross-axis group switching, within-group selection, group/selection persistence, shortcut navigation, linked-axis behavior, library grouping options, static indexes, streamed library results or full cancellation behavior. Default group ordering and delimiter behavior still require comparison with an unchanged final-version original where public examples are incomplete. No UI visual parity claim, new VM, original Windows execution or booted NixOS run was performed by this reviewer.

Historical matching/repository tests and the original selector remain useful baseline evidence. Full Patreon/group checklist items must remain unfinished until their runtime and UI workflows exist and pass independent review.

## Final platform-case addendum

The parent notified this review of the final platform-case correction after the initial report was written. Adjacent discovery now calls the same directory walker with case-insensitive extension matching on every platform, while the public `discover` function continues to pass its existing native-platform case policy. The initial source snapshot had already captured that edit: its adapter hash is identical to the separately frozen `source-platform-addendum/` and `platform-addendum-identity.json`. This addendum supplies the focused validation that had not yet run when the initial report was written; the earlier report remains intact for historical evidence.

I rebuilt and reran the private native probe against this final source. **PASS**: a lowercase-extension alternate and its mixed-case-pack, uppercase `.FUNSCRIPT` axis companion both load, preserving their original filenames. A direct call to the public `discover` API with `*.funscript` in the same Linux directory still returns only the lowercase-extension filename, preserving that callable's native case-sensitive behavior. All previous selection assertions and all 350 baseline matching comparisons also pass in the same run. `probe-platform-final.log` and `probe-platform-result.json` record the result and exact cases.

The final component verdict remains PASS with the same scope limits. This addendum does not claim a new GPUI, original-Windows, emulator or booted NixOS run for the platform correction. The exact final adjacent adapter source is bound by both matching source identities for the current component verdict.
