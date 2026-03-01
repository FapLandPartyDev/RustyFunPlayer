# Linux delivery gate review

The revised policy and gate are ready to integrate. Actual release
acceptance is still closed. I used the isolated delivery-scope
worktree based on `c14a21718b6ce8873d1e4881ee7ecf7bf3eca1e7`.
The input and revised nine-file snapshots have separate hashes.
Main, original captures, inventories and acceptance records stayed
read-only in this review.

## Scope of the active check

* `--linux-baseline` requires 2,143 inventoried controls, 61 public
  workflows, 14 matched states and one independent review.
  It fails against the current records with 2,205 unverified items.
* The historical `--baseline` requires 2,289 controls,
  74 workflows, 16 states and an independent review.
  It fails with 2,364 unverified items.
* The optional broader `--release` check requires 2,183 baseline
  controls, 69 baseline workflows, 16 baseline states and a baseline
  review. It also requires 67 later workflows, 11 later matched
  states and a separate later-feature review. It fails with
  2,253 baseline and 68 later-feature items. Plugin requirements
  stay active in this mode. The explicit SLR exclusion removes seven
  SLR-specific later rows, and earlier exclusion policy remains.
* Linux delivery has two architecture jobs, matching
  `x86_64-unknown-linux-gnu` and `aarch64-unknown-linux-gnu`.
  There are zero committed exact archive receipts for those targets.

Both release modes retain a canonical source subject computed from
one file manifest when verifying an archive. The source archive must
match those build inputs, the runtime archive must match the reviewed
bundle byte for byte, and execution and independent review records
must be current for the target, profile, bundle and archive checksum.
The proof recorded here does not upload or approve an artifact.

## Review corrections

The Linux scope has explicit notes for portable built-in shortcuts,
Internal playlist matching and Plex's approved account/session workflow.
The corresponding workflow IDs keep their evidence obligations.
Plex still requires its endpoint, refresh, account selection, visible
name, credentials, connection and capability-gated control behavior.
The account workflow waives only eight obsolete client metadata
nodes. Original controls and the broader gate retain those nodes.
Linux-only matched-state omissions are validated before checking
evidence, and passing requires all retained states. The CLI rejects
combined acceptance modes.

The package matrix binds the expected Rust triple to each runner
and explicitly builds against it. The pre-build native Rust host
check requires the runner and Rust triple to agree before resolving
the archive review.

Linux acceptance keeps playback, motion limits, timing, output,
configuration and credential storage, portable input and shortcuts,
native NixOS, paired visual review and independent release evidence.
The worktree keeps all historical evidence and existing test
infrastructure. Third-party C# compatibility and later features are
deferred by the Linux delivery gate only.

## Executed checks

The copied draft passed 66 control and provenance tests. The revised
gate passed 70. Actionlint, Ruff, Git whitespace and the original
oracle integrity run passed. That integrity run checked 344 upstream
files, 77 views and all 2,289 original control entries.

Two local source archives matched byte for byte. I checked all
1,752 source entries and their modes and contents against the revised
candidate's canonical input manifest. The real comparison rejected
a missing license and a changed lockfile. Native ARM64 CI, exact
production archive reviews, remaining paired Windows captures and
retained physical workflows stay open.
