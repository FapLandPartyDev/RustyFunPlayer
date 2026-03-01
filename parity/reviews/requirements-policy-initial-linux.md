# Independent revised-acceptance-policy and gate review

The revised plan broadly follows the user's new policy. Tested milestone commits are allowed before full parity; final-version behavior, functional controls/workflows and real plugin dependencies take precedence over obsolete intermediate behavior or pixel/CLR implementation identity. Existing passing code/tests and historical failures remain valuable. This review does not reimpose full-parity-before-first-commit or pixel matching.

The executable gate revision needs corrections before its milestone/review PASS can be trusted. Current production foundation and release checks still fail, so this report does not identify an actual released or currently accepted incomplete product. Read-only audit: no production edits, no agents, no commits. Source hashes are frozen in source-hashes.json, and every reviewed source/config/doc remained unchanged at final-source-comparison.json.

The requested ENGINEERING.md is at docs/ENGINEERING.md; the root path does not exist. That path correction is not a product finding.

## Findings, batched

### P1 — Named milestone scope can lose strict requirements without invalidating its evidence

Locations: tools/parity/check.py:206–225; tools/parity/subject.py ENVELOPES; parity/milestones.json.

check_milestone treats the mutable requirements array as its entire authority and verifies only that it is nonempty and unique. subject.py excludes the whole milestones.json file, including these scope definitions, from the acceptance subject. Unlike baseline and Patreon requirements, there is no comparison with a canonical source-bound definition or authoritative required-ID set.

The disposable repro uses the actual validator, evidence checks and canonical subject function, without mocking check_evidence. With the documented foundation scope, only foundation.engine passes and mpv/serial/nixos/quality/licensing remain missing: the gate fails correctly. Removing those five missing rows makes foundation PASS with the same execution and independent-review files and exactly the same subject digest. The unchanged MILESTONES.md still requires those checks. This is an executable omission loophole for a named milestone, not a request to require complete product parity for that commit.

Fix: keep immutable milestone scope definitions, required IDs, role/environment expectations and target version in a source-bound file; keep mutable status/evidence assignments in a separate envelope. Validate exact scoped IDs against those definitions and bind the review to that scope. Alternatively bind the scope portion's digest explicitly and require it in every review. New legitimately scoped feature-group milestones can be added through a reviewed definition; they need not include unrelated full-release rows. Do not merely remove the new exclusion while leaving a confusing self-referential evidence design undocumented.

Regressions should reject removal, substitution or duplication of required rows, and invalidate an old review when the named scope changes. Include strict persistence/limits/NixOS obligations for the priority workflows rather than permitting them to disappear from a passing array.

### P1 — Review roles and the execution actually reviewed are insufficiently bound

Locations: tools/parity/check.py:97–136, 191–196, 214–221, 235–240.

The milestone review slot requires kind=independent-review, which is useful. However requirement evidence has no required kind and may be the same record/path as that review. The repro supplies one independent-review record for all six foundation rows and its own milestone review; the gate passes without a separate execution record. An inspection-only review must not stand in for real engine/MPV/serial/NixOS execution. Some obligations such as licensing can legitimately use source/license review, so accepted roles belong in the canonical per-requirement definition rather than a blanket “every row must execute” rule.

Baseline and Patreon review slots do not even require the independent-review kind: an execution-kind record whose covers list includes independent-review/patreon-review passes both review slots. The isolated gate-function repro supplies complete requirement lists to expose this role check, not a forged passing current UI inventory. The actual current full CLI remains FAIL. Delivery's separate exact-artifact review is stronger, but that binary/archive review is not a substitute for the requested independent full functional/workflow release review.

Furthermore the milestone review is not required to hash-bind the execution records it reviewed. After creating distinct execution/review records, changing the execution command/environment leaves the subject unchanged and the old review accepted. check_evidence can enforce expected_inputs, but check_milestone does not use it to bind reviewed test facts. Source binding alone cannot preserve which excluded evidence record was reviewed.

Fix: enforce meaningful evidence kinds for execution obligations and independent review slots, distinguish the records/roles, and require the independent workflow/release review to include the exact scoped execution-record hashes (and any needed environment/artifact manifests) as inputs. Apply the independent-review requirement consistently to retained/final-feature or explicit final-release review, not only packaged-artifact and milestone records. A JSON kind field cannot itself prove reviewer independence; actual independent authorship and assessment remain process obligations. The structural gate should nevertheless reject role reuse and stale reviewed results.

Regressions should exercise real check_evidence records rather than only mock it to return True: review-only execution, execution-only review, reused record/path and mutation of execution metadata after review must fail. Keep approval scoped; no pixel/CLR identity requirement is needed for these fixes.

### P2 — Current release check fails on inventory drift before it can report normal incompleteness

Locations: docs/UPSTREAM-INVENTORY.md:12; parity/acceptance.json; tools/parity/check.py:183–187.

The baseline document now contains baseline.884cfc1f569f, “Match the authenticated release dependency versions and DLL hashes in the behavioral oracles, and revalidate dependency-sensitive behavior and fixtures against those actual release pins.” parity/acceptance.json lacks this row. Running the real --release exits with acceptance requirements differ from the baseline checklist, rather than the expected missing/unverified final requirements. inventory-drift.json preserves the exact single-row discrepancy.

This is fail-closed, not a false pass, and full release is deliberately incomplete. Reconcile the authoritative inventory and acceptance envelope without marking the added obligation passed automatically or deleting it to preserve the old count. The gate's ordinary negative-path tests should distinguish structurally valid incomplete acceptance from corrupt inventories. The existing two test_gates.py tests both pass but do not detect this drift.

### P2 — Current implementation guidance still contains superseded blockers/phases

The main revised documents explain the new policy, but some current instruction paragraphs still conflict with it:

- docs/ENGINEERING.md:119 says ZIP discovery “must retain duplicate central entries and original filename decoding.” The final target explicitly removes ZIP discovery, and requirements-policy.json correctly retires its historical baseline row. Label archive research/helpers as historical/reference or applicable to an actual retained plugin workflow; do not keep obsolete discovery as a work prerequisite. Existing passing helper tests can remain.
- docs/PLUGIN-EXECUTION-PLAN.md:63 mandates the 1.32.1 search/application order and says to upgrade only in a later Patreon milestone. That restores an obsolete intermediate implementation phase. Target the current API/order directly, retaining legacy behavior only where a real supported plugin contract requires it. The pinned 1.32.1 plugin observations are evidence, not by themselves the final-version API specification.
- docs/PLUGIN-EXECUTION-PLAN.md:79 still couples “the first commit” to complete plugin/WPF/visual/product acceptance. Clarify that this is the prior historical verdict or remove it from current commit instructions. It must not override tested milestone authorization.
- docs/FONT-RENDERING.md:33–36 still requires matched DirectWrite/raster comparisons for baseline/hinting/DPI and keeps full visual acceptance open on that basis. Preserve the actual font/shaping results, failed tooltip panic and one-pixel observation, but do not make a one-pixel baseline/hinting difference a new acceptance blocker. Readability, working fallback/tooltips, compact usable layout, control effects and actual platform failures remain functional obligations.

Historical reviews and failed captures should not be rewritten as passes. Add clear precedence/current-obligation framing to living plans so future work does not drift back into pixel/CLR reproduction. The revised ENGINEERING.md also retains detailed historical helper counts and internal-identity analysis; preserve them, while applying its new observable-workflow/real-plugin-dependency rule to any remaining implementation work.

## What is correctly retained

The plan/MILESTONES/README explicitly permit tested scoped commits and keep full release separate. The priority order is foundation, mpv→script→serial, then OFS→serial, followed by the remaining final features and release. Required playback/limits, I/O, persistence, licensing and native NixOS evidence remain explicit; UI controls/guards/interactions and actual unmodified plugin execution/views are not waived by minor visual tolerance. The Patreon checklist covers additions and regressions described in public announcements through 1.34.6.

The actual ZIP policy entry points to the recorded final removal requirement. check_patreon still requires that replacement to pass on the current subject, so retiring the old discovery row does not by itself accept the new removal. requirements-policy.json is source-bound (it is not an excluded envelope), which is correct. The other historical requirements remain required by default. The policy's HTTPS citation check is only structural; the independent review still needs to verify that an upstream citation actually supports a disposition. This audit does not demand an automatic web-authority verifier or blanket waivers.

Preserving the complete source UI inventory is not itself pixel enforcement: the gate does not compare port attributes/pixels with those original attributes. It is useful to avoid lost controls and can be covered in batched functional reviews. Give allowed minor differences explicit review treatment instead of pretending obsolete WPF template details are new application features. Do not use visual tolerance to hide missing controls, unusable dialogs, guards, persistence or workflows.

Existing exact numerical tests and observed-NaN policy should remain intact as requested. That does not make every unobserved CLR allocation detail a new implementation obligation. Real plugin shared-object/message effects remain relevant when an actual plugin depends on them.

Delivery still depends on quality plus full --release and exact binary/archive checks; it does not upload milestone artifacts through a weakened release path. The current code's reported scoped milestone PASS explicitly says full release is separate. These are good boundaries to preserve while fixing the new milestone/role checks.

## Evidence and limits

The two supplied test_gates.py tests pass. The actual foundation command fails on its six missing obligations and pending review; the actual release command fails on inventory drift. Oracle integrity reports 344 upstream files, 77 views and 2,289 source UI entries. No current foundation/release PASS was asserted.

repros.py and the disposable sandbox retain executable demonstrations of scope omission, unchanged subject, review-only milestone evidence, execution-kind baseline/Patreon reviews and execution mutation after review. check_evidence itself is unmocked; only the repository root is redirected to the private test tree. The baseline/Patreon role probes intentionally isolate their gate functions with a minimal control manifest, so they are evidence of missing role validation, not a claim to have bypassed the actual production source inventory or packaged-artifact checks. All sandbox “execution/review” assertions are explicitly synthetic negative-test fixtures and do not claim real NixOS/application testing.

No live app/VM/plugin/Patreon browsing or workflow execution was required for this policy/code audit. No existing source/test was changed or removed. The main policy direction is sound, but the reproducible milestone/review-gate loopholes and stale current guidance should be corrected in one batch before relying on this gate for scoped acceptance. Tested milestone commits remain authorized under the user's revised policy; this audit does not require waiting for complete parity.
