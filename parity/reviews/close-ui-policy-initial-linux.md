# Batched close-UI policy and evidence-gate review

The policy wording PASSes this scoped review: it faithfully tightens the UI requirement to as close as possible, with only minor individual and combined deviations, while retaining tested scoped commits, final-version targeting and all non-UI obligations. The new UI evidence gate needs the two corrections below before its PASS is a sufficient structural UI approval check. The actual release correctly remains FAIL. No changing application feature, actual UI appearance or complete workflow was reviewed here.

Read-only production; no edits, agents, application/VM/plugin runs or commits. Prior reports, the independently reviewed foundation commit and its prototype evidence are not reclassified. A component-only foundation review need not acquire full UI approval retroactively.

## P1 — The visual-evidence slot accepts non-images and invalid matched-state metadata

Locations: tools/parity/check.py:284–298; tests/test_gates.py VisualReviewTests.

The checker verifies that reference/candidate are distinct repository files and that their hashes are bound as input/output. It does not establish that either file is an image. The matchedState check accepts any truthy size/dpi/theme/content values, without validating types, positive DPI or the actual image dimensions.

The private real-validator repro supplies all eight canonical mpv-serial requirement IDs, valid execution/review roles, a review bound to the execution record and the new standard/visual/functional declarations. It then shows:

- Two plain text functional logs named original.txt and candidate.txt satisfy the matched-screens comparison and yield Milestone mpv-serial: PASS.
- A valid 1×1 image pair declared as 600×408 also passes.
- size='not a size', dpi=-5, theme=true and content=['arbitrary'] also pass.

This is a structural function-only/log-only path despite the new visual declarations; an honest independent reviewer must of course reject it. No current real app approval is alleged. The supplied test's 1×1 PNG described as 600×408 is explicitly a synthetic binding fixture, not fabricated application evidence, but it also leaves this validation gap untested.

Fix: require decodable supported image evidence, validate the metadata schema and positive finite DPI, and bind each image's actual pixel dimensions to its declared capture geometry. Define whether size is logical size, image pixels or an explicitly cropped comparison region; keep that distinction auditable. This does not require identical pixel colors, forbid justified minor layout differences or automate a human visual judgment. Add negative tests for text/corrupt images, wrong dimensions, nonsensical metadata and stale image bytes. Keep positive synthetic fixtures geometrically self-consistent.

## P2 — One arbitrary visual state can stand in for the complete UI scope

Locations: tools/parity/check.py:266–311; parity/requirements-policy.json uiReview; UI milestone/full-review invocation.

The new function requires at least one valid-looking comparison somewhere in the review set, but there is no binding between that comparison's states and the UI scope being accepted. In the private fixture, all eight mpv-serial rows plus its independent review pass with only state='idle'. Nothing requires an expanded MPV/serial settings state, an interactive state, a relevant dialog or the other implemented UI subset identified by the review scope. The same existential comparison check is used for full retained/final-feature review.

The policy text explicitly preserves expanded/interactive states, dialogs and small details, and rejects generic or merged settings panels. An idle-only capture cannot demonstrate those requirements; the current gate does not prevent that scope leap. A reviewer can still reject incomplete evidence manually, but the structured UI PASS is presently a token presence check rather than scope coverage.

Fix: declare the representative required visual states/coverage for each applicable UI milestone and full release in source-bound scope data, or bind another independently approved coverage manifest. Require the union of assessed comparisons to cover that declared scope, with the relevant targets/themes as required by the actual scope. Do not permit the mutable review envelope to shrink it. This need not enumerate every possible pixel/value/state, demand screenshot identity, or force UI coverage onto a component-only foundation milestone. At minimum require the record to state which UI obligations/states were and were not assessed, and reject a complete-scope visual PASS when required states remain unreviewed.

The overall visual verdict under the new standard can represent the independent reviewer's cumulative judgment; no numerical deviation budget or pixel threshold is proposed. Closeness, whether an individual difference is minor and whether multiple differences combine into a material redesign remain human review responsibilities.

## Preserved scope and checks that work

PORT-PLAN, MILESTONES, ENGINEERING, FONT-RENDERING and README now agree: compact density, placement/grouping, control sizes, labels/icons, colors/hierarchy, dialogs/popups, interactive/expanded states and workflows should closely reproduce the original. Font/spacing/shadow/animation examples are not blanket exemptions. Equivalent actions alone cannot approve materially different panels/styling. The remaining CLR/internal work is justified by actual workflows/plugin dependencies rather than implementation identity alone; passing code/tests and historical failures remain intact.

Final 1.34.6 behavior is still targeted directly, with documented obsolete ZIP discovery retired. Priorities remain mpv→script→serial, then OFS→serial. Playback/limits, reliable I/O, persistence, licensing and actual NixOS evidence remain strict. Milestone commits remain authorized; no full-parity-before-first-commit rule is reintroduced. Existing foundation/prototype reports keep their original scopes and do not become close-UI/full-workflow approvals.

The new executable guard correctly rejects a function-only review with no UI block, a failed visual verdict, a failed functional verdict, an empty comparison list, a major declared deviation, missing matched-state fields and stale capture hashes through the generic evidence checker. It requires the source-bound UI standard and independent-review role. The earlier canonical-scope, distinct-role and execution-record-hash protections remain in place. Foundation rows lack a .ui obligation and are intentionally not forced through this full UI gate.

## Evidence and limits

All 48 existing Python checks pass independently. The actual --release command reports the intended 2,363 missing/unverified retained rows, rather than a current UI or product PASS. The new negative demonstrations and their synthetic positive control are preserved in repros.py, repro-results.json and sandbox/. They use actual check_milestone/check_review/check_ui_review/check_evidence with only ROOT redirected; no evidence checker was mocked. These fixtures are explicitly not real MPV/serial/NixOS/app testing or visual approval.

Frozen hashes:

- tools/parity/check.py: f3af7c6526f1acd5466e7c4a5222cfbd7584d41ce2624068845d3cd034f1e079
- tools/parity/test_gates.py: 8a7f5d93923efc0df7538c0b9a043640b4fcbf73f8ec3d0b79dcb3cbaf593944
- parity/requirements-policy.json: 49c73be6eb66300c1a65c66bf37981639f4f674f2df3a2509bc998da6945da37

source-hashes.json covers all selected policy/docs/gate inputs; final-source-comparison.json confirms none changed during this review. Unrelated changing app files were not frozen or evaluated. These are the batched findings for this change; no new CLR, pixel-identity, application-feature or VM audit was opened. Policy wording is aligned, but UI-gate approval should wait for the evidence-format and declared-state coverage gaps to be resolved. Full close-UI/workflow/release acceptance remains ungranted.
