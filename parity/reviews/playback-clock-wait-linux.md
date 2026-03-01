# Independent playback live-clock review

Verdict: elapsed/restart correction PASS on the frozen Linux-clock boundary below; original precise-wait policy FAIL/open. The proposed100ns elapsed quantization defect is disproved. Full owner/application/GUI/plugin/product acceptance remains FAIL/open. Earlier ownership/admission/reentry/supervision PASS reports retain their original narrow scope and are not overwritten or revoked by this different timing finding. No production, root oracle or dependency files were edited; no subagents were used.

## Source binding

Initial `crates/rfp-adapters/src/playback.rs`: `7fd33d7622657ef8c5e6839abc5e681aa78d41c9179a30333c4343e0e4027279`.

Fixed source independently copied after parent notification: `647177ba66ea085f2db253040df710c0ee682d3bc518b78a6e985f27bed7b503` (`frozen/playback-fixed.rs`). The change takes a second `Instant::now()` for `began` after calculating elapsed. It does not introduce TimeSpan truncation or change command/cadence/wait policy.

Original untouched MIT MultiFunPlayer1.32.1, commit36c08fbb99ac9398a63ff1cca1bbf68cd2228a94:

- ScriptViewModel.cs: `3104cecc1510ef394a786c04239bafc58d33af4465d2b3c04b0409995c19debe`.
- Common/Extensions.cs: `8c275fe3b490b9b100e697abab88a9644d1f70cfa613d0c80ccd02752577ea02`.
- Existing Rust cadence.rs: `e5b3b012cb337b15b92851e1894267da7386fd000792f4a8695b215fec99bea6`.

`source-hashes.json`, frozen copies, private instrumentation and `verified-source-shims.json` preserve exact bindings. The latter verifies that each instrumented production file differs only by its Instant import and appended private unit modules; the entire run body is unchanged from its corresponding frozen source. No later source is silently rebound to these results.

## 100ns hypothesis disproved by original and actual runtime

Actual UpdateThread line139 assigns `deltaTime = stopwatch.ElapsedTicks / (double)Stopwatch.Frequency;`. It never uses `Elapsed.TotalSeconds`. Initial deltaTime is0. Each loop performs UpdateValues, UpdateUi and UpdateMediaLoop, calls SleepPrecise with2ms when playing/dirty or10ms otherwise, reads raw elapsed ticks, then calls Restart. The delta is therefore used on the following iteration.

The private SDK9.0.100/net9.0 probe executes unmodified native .NET9.0.0 Stopwatch. Its actual frequency here is1,000,000,000. A stopped Stopwatch with its raw elapsed field set to1 reports ElapsedTicks1; the ORIGINAL division produces1e−9 (`3e112e0be826d695`). The actual alternative `Elapsed.TotalSeconds` produces0. Fifteen actual-runtime precision controls include1/2/99/100/101ns,2/10ms neighbors and2^53 integer-conversion neighbors. Rust Duration.as_nanos→f64/divide1e9 matches every original result in debug and thin-LTO Release. The TimeSpan alternative is deliberately different on some controls. `actual-stopwatch.json` and `independent_precision_review` preserve this negative control. Adding100ns truncation would create a new compatibility bug.

This confirms the conversion for matching nonnegative Linux raw nanosecond intervals. No Windows QPC/macOS clock-frequency, origin-conversion or suspension-equivalence claim is made from this Linux observation.

## Proven restart-sampling defect, then successful recheck

Original ElapsedTicks takes timestampA. After the division, actual Stopwatch.Restart takes a separate timestampB. The gap A→B is excluded from the next interval. Initial Rust used one sample for both the elapsed endpoint and the next interval start, including that gap in its next elapsed value.

A three-tick controlled witness is sufficient. Playing=true, speed1, position0, no commands/observers/axes; this isolates the original media-advance block. First elapsed sample is2,000,101ns; original restart is2,000,201ns. Second elapsed sample is4,000,303ns. Original next delta is2,000,102ns, while initial Rust next delta is2,000,202ns. On the third tick the observable media position is:

| Execution | Media-position raw f64 bits | Approximate seconds |
|---|---|---|
| Original extracted loop/media block | 3f70628450ff6e57 | .004000203 |
| Initial real Rust run body | 3f70629f28f20914 | .004000303 |
| Fixed real Rust run body | 3f70628450ff6e57 | .004000203 |

The C# helper compiles verbatim original loop statements, original SleepPrecise body and original IsPlaying media-advance block. Clock reads, stop trigger and unrelated axis/UI work are explicit deterministic boundary stubs. It runs on actual .NET9 but does not claim that a fake clock is the native Stopwatch implementation. `original-clock.json` records every source clock call and original output. The Rust private unit invokes the actual production run body with a deterministic Instant shim and real Engine/ProviderBank/watch publication. All wait/deadline checks in this minimal witness are already due; it never invokes park_timeout. The first specimen fails the original-value assertion in both profiles; the second-sample fix passes in both profiles and consumes the same10 start/elapsed/restart timestamps as the original projection. Initial failure logs, raw outputs, source and binaries are retained; final logs include both precision and clock tests.

A separate actual-runtime probe validates the clock boundary behind the source inference. It reads only native Stopwatch's private start timestamp during the live gap measurement, calls public ElapsedTicks and Restart, and infers timestampA as oldStart+elapsedTicks. All1000 final-run Restart starts are later than that endpoint. Final dataset minimum907ns, median1397ns, maximum3352ns. These physical values are host/run dependent, not required constants or a claim about original release-code instruction cost. Earlier run observations varied. The actual API confirms that Restart is a distinct clock sample.

## Remaining precise-wait mismatch

Original StopwatchExtensions.SleepPrecise is a calibrated polling loop tied to the current stopwatch start. It calculates elapsed as rawTicks*(1/Frequency)*1000 and reevaluates the remaining milliseconds after each action:

| Remaining milliseconds | Original action |
|---|---|
| <=0 | Return |
| <=2 | SpinWait.SpinOnce(-1) |
| <5 | Thread.Sleep(1) |
| <15 | Thread.Sleep(5) |
| otherwise | Thread.Sleep(10) |

SpinOnce(-1) disables escalation to Thread.Sleep(1); the actual .NET SpinWait then chooses processor spin/yield/Sleep(0) according to its count and processor context. It is not an unconditional whole-remaining blocking wait.

The Rust owner instead computes an absolute2/10ms deadline and, when the queue is empty, calls park_timeout for the entire remaining interval. Unpark/spurious wakeups loop back through the deadline check. The2/10ms target and including work time from the interval start are aligned with the original at this Linux frequency; no separate interval-quantization or cadence-threshold bug was found. The wait primitive/polling policy remains different. `original-sleep.json` executes the unchanged original helper body with instrumented clock/spin/thread boundaries and records exact actions, including near2ms and1/5/10ms sleep decisions. These source-based traces are not native scheduler observations.

A separate small live characterization executes the original helper body with actual .NET Stopwatch/SpinWait/Thread and compares a standalone equivalent of the current Rust empty-queue deadline/park loop.256 samples each at2ms and10ms on the shared Linux host:

| Target | Original median overshoot | Rust debug | Rust thin-LTO Release |
|---|---:|---:|---:|
| 2ms | 2.510µs | 72.074µs | 71.340µs |
| 10ms | 2.566µs | 72.758µs | 89.415µs |

Raw samples, tails, source and compiler/build settings are retained in `native-live-sleep.json`, Rust JSONL files and `live-sleep-summary.json`. The Rust benchmark is a wait-loop analogue, not a full-owner benchmark. Processes were not CPU-isolated and some ran concurrently; no percentile, worst-case, NixOS, real-time or cross-platform guarantee follows. This statistical observation supports the already-proven source-policy difference; it is not used as an exact expected-value comparison or an approval threshold. Current precise-wait parity cannot PASS solely because the existing coarse park eventually reaches the deadline.

## Fairness, cancellation and application bridge obligations

The original update loop has no owned command channel; original controls/media notifications can execute on their respective threads and interact with its state. Current FIFO admission, guaranteed one request before each tick and time-budgeted draining while waiting are explicit native ownership design choices. They are not an exact scheduling order extracted from UpdateThread. The previous independent admission/reentry/failure tests cover those stated contracts; this review found no new starvation in the unchanged placement. A callback can still extend an iteration, and synchronous plugin/RPC integration still requires a bounded/nonblocking design rather than assuming the trait comment makes arbitrary callbacks safe.

In current code, sleep choice is made after cadence callbacks from current playing/dirty state and remains fixed for that wait; later queued playing changes do not recompute its interval. This matches the original capture of its SleepPrecise argument. Elapsed is sampled after waiting and applied next tick; callbacks/publication/request work before that sample is included. The new restart sample correctly excludes the interval between elapsed endpoint and next start.

Current stop/unpark can interrupt a wait promptly, while original SleepPrecise itself does not inspect the cancellation token and the outer loop checks it only after the wait/read/restart sequence. That native shutdown behavior is distinct and should not be called exact original sleep cancellation. It does not invalidate prior scoped join/supervision safety results.

Before GUI owner wiring, retain the earlier cadence obligation: original UpdateUi queues a UI callback that checks visibility and reads current state when it actually executes. A bridge must not present an earlier queued owned snapshot as if it were a late current-state read. It can use a notification to schedule the callback and read a fresh owned snapshot inside that callback. This review has not approved an application backend, native plugin RPC pumping, UI publication or serial/output integration.

## Reproduction and limits

All builds run in private copied projects. `extract.py` preserves the exact original statements/helper/media block; `native/LiveSleep.cs` changes only the helper class name/import context to execute its actual framework dependencies. SDK9/runtime9 are explicitly selected with roll-forward disabled; root oracle files/builds were not touched. Rust1.100.0 debug and workspace thin-LTO Release are used. The private copied workspace retains its vendor patch metadata, but no GPUI backend is built by these core/adapter probes.

Early private preflight failures (public helper accessibility, missing copied vendor patch directory and an incorrect include path) are preserved in logs. An initial live-gap harness reused a manually seeded nonzero stopped-watch elapsed field and produced one invalid negative inferred gap; `actual-stopwatch-before-reset-fix.json` is preserved and excluded. The corrected probe resets the watch before starting the live measurement; only the final dataset/summary is used above. These are harness corrections, not production defects.

The original .NET source constraints are archived with exact URLs/hashes in primary/provenance.json: dotnet/runtime tagv9.0.0 Stopwatch.cs and SpinWait.cs. They confirm raw ElapsedTicks, separate Restart sampling and the SpinOnce(-1) contract. Controlled-clock results do not approve OS scheduler behavior, other platform clock bases, full media lifecycle, GUI/plugin callback timing, full product compatibility or a first commit.
