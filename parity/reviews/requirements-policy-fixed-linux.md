# Scoped recheck of revised acceptance policy and gate fixes

Verdict: PASS for the requested requirements/policy/evidence-gate correction batch. No outstanding finding from the prior batch remains in this reviewed scope. This can support a tested engineering commit limited to that scope; it does not approve the changing application, all foundation runtime requirements, the mpv→script→serial workflow or a full release. Tested milestone commits remain allowed before full parity. No pixel/CLR identity or full-parity-before-first-commit requirement is imposed.

Read-only review: no production edits, commits, agents, application builds, plugin/VM runs or whole-tree freeze. Only the selected gate, requirement and documentation files were frozen; unrelated parent implementation was intentionally excluded. Prior reports/negative evidence remain unchanged.

## Corrected boundaries

1. Canonical milestone ID lists now live in source-bound parity/requirements-policy.json. check_milestone compares the envelope's IDs in exact declared order against that list. Removing a missing NixOS or other mandatory row from the mutable envelope is rejected even though that envelope is still excluded from the subject. Changing the source-bound definition changes the subject and rejects old evidence. Legitimate new scoped milestones can be added through reviewed definitions without requiring unrelated full parity.
2. Execution obligations require execution-kind records. Independent milestone, retained-baseline and Patreon review slots require independent-review records. A single record cannot occupy both roles.
3. check_review rejects shared record paths and requires every referenced execution-record hash in the review's inputs. Changing command/environment metadata or rebinding execution to altered output invalidates the old review. Direct stale output still fails the execution hash check.
4. The authenticated-release DLL requirement is reconciled into parity/acceptance.json as missing, without being silently accepted or removed. Actual --release now reports ordinary incomplete acceptance: 344 untouched source files, 77 views, 2,289 UI inventory entries and 2,363 missing/unverified retained requirements/review. It no longer exits on inventory corruption.
5. Living guidance now treats ZIP discovery research as historical, targets final plugin order/API directly, permits tested scoped commits, and explicitly allows minor font/baseline/hinting differences. Functional text/tooltips, compact controls, observable workflows and real plugin dependencies remain required. Historical observations/tests/reviews are preserved rather than relabeled.

## Independent checks

The current 44 Python tests pass independently. Private tests use real JSON records, file hashes and unmocked check_evidence, redirecting only the repository root to a synthetic validator fixture. One valid distinct-role, execution-bound control passes. Eleven negative cases reject:

- removing a required scoped row;
- wrong execution role;
- wrong review role;
- shared execution/review record;
- changed execution command;
- changed execution environment;
- stale output bytes;
- updated execution-output digest without a fresh review;
- changed source-bound scope with old evidence;
- execution-kind evidence in the baseline review slot;
- execution-kind evidence in the Patreon review slot.

recheck-results.json and recheck-run.log retain exact outcomes. The baseline/Patreon role tests isolate those functions with a minimal UI manifest; they do not claim to have passed the real product inventory. Sandbox records explicitly describe synthetic validator fixtures, not real engine/NixOS/workflow evidence.

An initial private positive control failed because the harness computed its subject before reserializing the policy file. The rejected invalid-fixture results are preserved; the harness now normalizes the policy before computing the subject. This was a test setup mistake, not a production counterexample. The corrected positive control and all eleven negative cases pass their assertions.

## Frozen inputs and limits

- tools/parity/check.py: dfb64a4d5e999d99215e91b07b5f71574683c7fe1b0b316f12837d9d175fc4cc
- tools/parity/test_gates.py: d57e2d7e5843507b8b1b0e9c4b9ca0ed8655b92540ddb130f358cba062ee6ef8
- parity/requirements-policy.json: 11d900637404de47ea588c10b556e5a2bb90ba580da63e6abb9dca2a5d9e6097
- parity/acceptance.json: abff99b5d4ff5626ac5600ddab180a9cfa3a4a2d60de965f25d66b4c13d01b18

source-hashes.json lists all selected inputs; final-source-comparison.json confirms none changed during this recheck. This review deliberately did not expand into new application, platform or unrelated gate audits. Structural evidence binding does not authenticate a reviewer or establish test relevance by itself; actual independent review and honest scoped execution remain process obligations.

The real release remains FAIL/incomplete, as intended. Nothing here marks missing runtime/functionality rows passed or turns a component/policy milestone into full product approval. Preserve the strict playback, limits, I/O, persistence, licensing and native NixOS obligations when recording actual milestone evidence.
