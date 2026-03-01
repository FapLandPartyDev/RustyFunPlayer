# Close-UI policy/gate fix recheck

Scoped result: the original P1 image/metadata bypasses are fixed, and the original P2 absence of source-bound representative states is fixed. The policy remains aligned with the revised user instruction. Two follow-up engineering issues remain below: duplicate image pairs can bypass the new path-only state-relabeling guard, and delivery does not install the image-validation dependency. No application/UI/workflow/release acceptance is granted.

This was a read-only production review. All probes and fixtures are private synthetic validator tests; none represent native application screenshots, actual workflow success or visual approval. No production edits, root oracle builds, agents, VM runs or commits. The initial failed report at /tmp/mfp-close-ui-policy-review-74rjn1u2/REVIEW.md is preserved unchanged.

## Fixed findings

ui_evidence.py now validates a positive integer physical pixel size, a finite numeric DPI in the supported24..960 range, nonempty string theme/content, PNG format, exact image dimensions and nonanimated evidence. It verifies the container and separately decodes pixels from the same captured bytes, promoting decompression-bomb warnings to failure. This closes text-as-screenshot, header-only/corrupt pixels, false dimensions and meaningless metadata paths. Physical pixel interpretation is explicit in ENGINEERING.

requirements-policy.json supplies representative required states for mpv-serial, ofs-serial, baseline and Patreon scopes. check_ui_review checks the union against this source-bound list, rejects a missing/empty/malformed state policy and rejects one same-path pair assigned different state names. An idle-only review no longer passes the complete mpv-serial UI scope. Source policy is part of the canonical subject, so changing required states invalidates existing evidence. Component-only foundation rows still do not falsely require full UI approval.

Independent actual-validator probes exercised all8canonical mpv-serial IDs and all13required UI states, with valid execution/review roles and review-bound execution hashes. One synthetic positive passes;15negative cases reject missing UI, failed visual/functional, major deviation, omitted states, repeated same paths, string/boolean/negative/NaN metadata, text/corrupt images and false dimensions. All51existing Python tests also pass, including the compressed-pixel negative test. The actual --release gate still fails correctly on2363missing/unverified retained requirements.

## P2 — Copying the same image pair to different paths bypasses the relabeling guard

Location: tools/parity/check.py:312–315.

The key is the resolved reference/candidate pathname pair. A private real check_milestone fixture copies one600×408reference PNG and one600×408candidate PNG byte-for-byte under13different required-state filenames, updates the recorded hashes, and declares all13state names. It passes the complete mpv-serial milestone validator. Reusing the original paths correctly fails; copying those files evades that safeguard. The copied images are deliberately synthetic, not claimed actual evidence.

At minimum make the reuse detection content-based rather than pathname-only (the pair of image content hashes), including across review records. A stronger pixel fingerprint also catches the same images re-encoded with different PNG metadata/compression, but this must not become a pixel-similarity acceptance threshold. If two required states legitimately have identical visible results, represent that specific equivalence explicitly in source-bound coverage policy or a reviewed justification rather than accepting silent duplicate-pair coverage. Serial-connected/settings-restored might legitimately be visually equal, so do not blindly require every possible state to have unique pixels. Human reviewers must still verify that real captures show the named state and exercise workflows; image decoding cannot establish that truth.

This is a remaining weakness in the newly added anti-relabeling protection, not a claim that the required-state list is absent or that a real independent reviewer has approved copied evidence.

## P2 — Delivery jobs omit the newly required Pillow installation

Locations: .github/workflows/delivery.yml:20–25 and47–73; ui_evidence.py:24–27.

The quality reference job installs tools/parity/requirements.txt, but GitHub jobs do not share that Python environment. Delivery acceptance runs python3 --release after checkout without Python setup or dependency installation. Each package job selects a fresh Python3.12 and later calls --release without installing these requirements. setup-native installs distro python3-pil on Linux for the system interpreter, but not into the subsequently selected setup-python3.12 environment; Windows/macOS have no such step. There is no pinned requirements installation in these delivery jobs. A fully approved release now needs this import to inspect its required UI evidence; these jobs can therefore reject a valid release merely because PIL is absent. The current incomplete release fails before reaching that branch, concealing the issue.

A private isolated Python invocation without the temporary Pillow PYTHONPATH produces the intended ValueError 'UI evidence checks require tools/parity/requirements.txt' on a valid PNG pair, with ModuleNotFoundError as its cause; missing-pillow.json preserves it. This is a local dependency-reproduction, not a hosted CI execution claim. Add explicit pinned-Python/dependency installation to every delivery job that invokes the UI-aware release gate, or a shared setup action that does both. Do not rely on incidental preinstalled runner packages. Keep the fail-closed missing-dependency behavior.

## Policy coherence and retained scope

PORT-PLAN, MILESTONES, ENGINEERING, FONT-RENDERING and README consistently require close visual AND functional parity, compact density, placement/grouping, sizes, icons/colors/details/dialogs/workflows, and only minor deviations individually and together. Font/spacing examples remain no blanket exemption. Equivalent actions cannot approve redesigned generic/merged panels. Representative state checking supplements human matched-state review; it does not prove visual closeness automatically.

The rest remains intact: tested scoped milestone commits; final1.34.6direct targeting with explicit upstream ZIP removal; mpv→script→serial then OFS→serial priority; full retained baseline/Patreon inventories; actual plugin actions/lifecycle/dependencies/views; strict playback/limits/I/O/persistence/license/NixOS requirements; independent workflow and release review. No requirement to reproduce irrelevant CLR internals or pixel identity is reintroduced. Foundation/prototype evidence and commit6b03410retain their limited scope. Historical exact tests remain useful evidence, not an implied universal user requirement. Current app work was intentionally not reviewed.

## Frozen provenance

All selected source/doc/workflow hashes remained unchanged during this review; see source-hashes.json and final-source-comparison.json. Main hashes:

- check.py: dd0861a9df715fd4d7da454c8cf184ef86f40c382b613192b36f8b35e158cb59
- ui_evidence.py:34a83a284759abff201002d7d341913a897153b8d4095c0958f5bad3341f9f41
- requirements-policy.json:8a87f27af1f736223f3128e1ca711438bab972210ff914274fd093c764fe59f4
- delivery.yml:b37c89938d8ccc8756a159eb09a88d93f1690af3e179f8d5282b022c4ed7bba8

Tests used PYTHONPATH=/tmp/mfp-quality/python-pillow-13. python-tests.log records51PASS. repros.py/repro-results.json preserve the unmocked private full-milestone tests, actual-release.log the expected release failure. Snapshot files are frozen copies; source policy is not changed to shrink real scope. These are the batched remaining findings, with no full quality, native GUI, plugin, NixOS workflow or release PASS.
