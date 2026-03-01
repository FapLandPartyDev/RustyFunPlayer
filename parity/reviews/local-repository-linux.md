# Independent local adjacent-script repository review

Scoped result: **PASS for the independently observed native component workflows**, with the final ordering corrections source-reviewed but requiring the parent's current-binary rerun. Complete repository functionality, full lifecycle coverage, close UI parity, native NixOS and release remain **FAIL / incomplete**.

Production files were read only. This review made no source edits or commits and started no agents. It inspected HEAD `5acc145` plus the in-progress adjacent repository changes, and ran an independent actual GPUI/mpv/kernel-PTY workflow through the supplied native harness.

## Independently executed native workflow

`native.log` records a successful run. The actual executable tested was SHA-256 `c6eb96a992f47da65d914bb081f89d4a52860503617f812e24410a528657b8db`, before the final ordered-resource/pending-metadata corrections. The command was:

```sh
.artifacts/recovery-tools/proot-current -b /home/node/.nix-portable/nix:/nix /bin/bash .artifacts/recovery-tools/x11-smoke.sh --binary .artifacts/recovery-tools/run-current-mfp --serial --timeout 45 --output .artifacts/review-local-repository/native
```

The run exercised real source connection, playback controls, manual script drop and serial output; changing mpv media discovered its adjacent loose funscript and displayed its chapter; Clear removed it; Reload after Clear searched the directory and loaded the changed chapter; changing to media without an adjacent match cleared it. A manually dropped FIFO held an old script read open across that media transition. Releasing the writer after the transition did not restore the old chapter during the observation period. Normal close/restart and serial settings checks also completed.

The recorded wire contains 923 frames and 5,448 commands. This review did not independently replay that capture through the external emulator. The new repository assertions observe script metadata through actual application/engine snapshots; the fixtures keep the same motion curve while changing chapter metadata. They do not independently demonstrate a different wire motion curve for every new repository resource. The FIFO regression observes one timing sequence, with a one-second post-release absence assertion; it is not universal timing coverage.

Screenshots and complete raw/logged wire remain under `native/`. The private harness owns its X server, peers and temporary configuration. PRoot and existing Nix libraries run native Linux code without Wine; this is not a booted NixOS test or physical serial-device test.

## Source findings and corrections

The original implementation compared a resolved media resource with the coalesced UI snapshot to decide whether to search. A quick A→B→A transition could therefore miss the final A search if the presentation snapshot still contained A. Parent identified and fixed this during review: the watcher now tracks its own last ordered queued resource and resets that state on Reset. This corrects the source ordering defect without relying on rendering cadence. The independent runtime above predates that correction.

Review also identified a manual-input ordering window while metadata resolves asynchronously: a manual read admitted after path notification could be overtaken by automatic repository revision assignment. The parent added a pending-media barrier, queued the media reset before releasing manual applications, and restricted automatic searches to the transition's revision. Explicit Reload is disabled while metadata is pending and advances only its selected axis.

A further multi-axis case was reported: if the automatic search assigned a fresh later revision to secondary axes, a manually admitted multi-axis read could wrongly discard those resources as stale. The final source now passes the transition revision, originating before metadata I/O, through the automatic search and does not reassign those revisions afterward. A manual multi-axis result remains newer; if it applies first, later automatic results are rejected, and if it applies second it can replace the earlier automatic assignments. This closes the identified source race. These final barrier/revision paths were source-reviewed; their new compiled runtime and rapid return-to-previous-media case are the parent's pending validation, not a result claimed here.

## Application and selection assessment

Reload searches the current media repository for the selected axis, including after Clear, rather than merely reopening the old manual resource. This matches the original ReloadAxes workflow. Enabled axes are parsed before requested-axis selection; automatic results are filtered again by the admitted axis/revision set before owner application. Manual changes, Clear, disconnect and newer path notifications invalidate old results. Requested axes with link priority are excluded from direct matching and refreshed afterward. Missing non-priority axes refresh their link before discovered results apply. That order matches the inspected original ReloadAxes callback, while existing lock/link semantics remain in the engine.

The local reader reuses the existing decoding, funscript parser, name matcher and candidate selection. Directory entries are checked for regular files before reading, so an existing FIFO candidate is skipped rather than awaited. This is not an assertion of cancellable filesystem syscalls or protection against every metadata/read replacement race. Per-axis revision guards cancel application of stale results; they do not cancel a blocking filesystem read already in progress.

No additional demonstrated blocker was found in the final inspected component logic. No selected-axis native matrix, locked/priority-link GUI matrix, malformed/multiple/multi-axis repository matrix or complete media metadata ordering stress test is claimed from this single run.

## Remaining scope

Library repositories, current-version script groups and indexing, exact culture-specific sorting, broad errors and cancellation/lifecycle workflows, existing plugin interactions, cross-platform runtime and current native NixOS evidence remain unfinished. Stable UTF-16 ordering is explicitly temporary; it must not be called complete original culture parity. The full acceptance gate must remain closed.

`source-hashes-final.json` identifies the final source review snapshot. It is deliberately separate from the executable identity and earlier `source-hashes.json`: source changes occurred while this review ran. Native logs must not be relabeled as execution of the final source.
