# Engineering contract

The application and interface are Rust/GPUI. A user-approved native .NET helper will host existing C# plugins and their compatibility boundary. The C# reference snapshot and oracle are separate test infrastructure, never an application frontend. The application and native plugin host are AGPL-3.0-or-later. Upstream code and dependencies retain their own licenses and notices.

## Checks

Install the pinned Python image decoder with `python -m pip install -r tools/parity/requirements.txt` (the Nix development shell includes Pillow). UI review records must include decodable PNG pairs with matching physical pixel dimensions, explicit size/DPI/theme/content metadata, and all representative states listed for their scope in the source-bound policy. A filename or an idle screenshot alone cannot approve the UI.

Capture-pair reuse is checked by content hashes. If distinct lifecycle states genuinely look identical, the independent reviewer must record `equivalentTo` with the previously compared state and a reason; copying an image into additional filenames does not establish new state coverage. Delivery jobs install the same decoder in the interpreter that runs the release gate.

Review records in `parity/reviews` are point-in-time reports and are never rewritten. `tools/parity/check.py` fails when a record's pinned repository files no longer match the tree, unless [record-status.json](../parity/reviews/record-status.json) marks the record historical with a reason. A `superseded` marker must also link the replacing review. Change notes such as the [d1ae37a maintenance note](../parity/reviews/maintenance-d1ae37a-linux.md) explain later changes without amending the original evidence. Records that pin a file under a non-path key declare it there as an alias from the pinned hash to the file.

```sh
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo clippy --locked -p rfp-core --features oracle --all-targets -- -D warnings
cargo test --locked --workspace
cargo test --release --locked -p rfp-core
cargo deny --locked check
cargo shear
ruff check tools
ruff format --check tools
npm ci --prefix tools/emulator
npm run --prefix tools/emulator check
nix flake check --no-update-lock-file
python3 tools/parity/check.py
python3 tools/icons/check.py
python3 tools/parity/check_vendor.py
python3 tools/parity/check_ui_vendor.py
python3 tools/parity/check_serial_vendor.py
python3 -m unittest discover -s tools/parity -p 'test_*.py' -v
```

The development shell installs Git hooks with [prek](https://prek.j178.dev) from `.pre-commit-config.yaml`. Before each commit they format Rust, Python and Nix, check whitespace and TOML/YAML/JSON syntax, and lint shell scripts and workflows with shellcheck, actionlint and zizmor. Before each push they run Clippy, `cargo shear` and the workspace tests. Run every hook with `prek run --all-files`. Commit messages follow [Conventional Commits](https://www.conventionalcommits.org) (`feat: add funscript fuzzing`, `fix(serial): retry after a port reset`); `committed` checks them in the commit-msg hook and for every pull request commit, using `committed.toml`.

`cargo llvm-cov --locked --workspace --ignore-filename-regex '(^|/)vendor/' --open` measures test coverage and opens the HTML report; add `--lcov --output-path target/lcov.info` for editor gutters. CI runs the workspace tests under coverage and uploads `lcov.info`, with the per-file table in the job summary. Coverage is reported, not gated.

`cargo mutants -p rfp-core` checks that the tests notice deliberate changes to the code: each surviving mutant in `mutants.out/missed.txt` names a line whose behavior no test pins down. A whole crate takes hours (rfp-core has about 4,900 mutants), so narrow it with `--file`, `--re` or `--in-diff <diff>`. Before a release, run `bash tools/mutants/changed.sh [<base> [<head>]]`. It mutates only the lines changed since `<base>` (default: the latest `v*` tag, else the upstream merge base) in rfp-core, rfp-adapters and rfp-detect, runs `MUTANTS_JOBS` (default 4) copies at once and fails on a missed mutant; mutants that make the tests hang count as caught. It is too slow for every push or pull request. rfp-ui is left out because each mutant rebuilds the interface, and rfp-sr6-emu because it is a test tool. When a mutant cannot be told apart from the original, such as a changed log message, exclude it with `exclude_re` in `.cargo/mutants.toml` rather than writing a test for it.

`fuzz/` holds cargo-fuzz targets for the funscript, CSV, media path/URI and inbound TCode parsers, the TCode command reader, OFS WebSocket messages, IVE page links and FapTap CSV scripts. It is a separate workspace because cargo-fuzz needs nightly; `nix develop .#fuzz` provides the pinned nightly. `bash tools/fuzz/run.sh 60` seeds each target from the parity fixtures and fuzzes it for 60 seconds. CI runs each target for two minutes and uploads crashing inputs from `fuzz/artifacts`. Reproduce one with `cargo fuzz run <target> <file>` in `fuzz/`.

The differential probes in `crates/rfp-core/examples` call internal parser stages. Those modules are crate-private unless the non-default `oracle` feature exports them, so the oracle runners pass `--features oracle` and the second lint covers the probes. Application builds never enable it.

The toolchain is pinned by `rust-toolchain.toml`; dependencies are resolved by the committed lockfile. CI runs Rust checks on Linux, Windows and macOS. Actions are pinned to commit IDs and run with read-only repository permissions. Dependency changes must pass advisory and license checks. Add license exceptions only for a reviewed dependency, with its reason and notices.

The Linux CI job launches GPUI under X11, exercises real connection, play, pause and seek controls, and verifies state through an independent mpv IPC connection. It checks that the window paints and retains a screenshot. This smoke test does not establish full visual or interaction parity. Windows uses real named-pipe peers for the same IPC correlation and failure tests used on Unix sockets. Nix checks evaluate the locked flake, build the package, format-check Nix, and lint workflow definitions.

The numeric tests compare IEEE-754 bits from untouched upstream code. The recorded oracle environment is Linux x86_64 with .NET 9.0.0, Release optimization and default tiering. CI also reproduces the fixtures on Windows; that hosted run has not occurred yet. In particular, `Math.Pow` results can depend on the OS/runtime, so the Linux results alone do not establish original Windows bit parity. Signed zeroes are included and all non-NaN values remain bit-exact. The user approved accepting only observed variants from unchanged original Release-engine NaN behavior; an unobserved NaN remains a failure. There is no numeric tolerance or blanket NaN normalization, with one scoped exception: macOS's libm rounds some `sin`, `cos` and `pow` results one ULP away from glibc, as original .NET on macOS would, and the bounce patterns magnify that, so on macOS only pattern-generator values may differ from the Linux traces, by at most 1e-12 (6.4e-16 observed in 44 of 1,600 values). The portable `libm` crate also differs from glibc in 20 of them. Reader tests also compare success/failure, missing versus empty resources, axis order, chapters and bookmarks. Keep observed upstream edge cases even when a stricter parser would be easier to write.

An additional 19,556 original interpolation cases cover marked quiet/signaling NaNs, infinities, zeroes and generated invalid operations. Finite formulas remain unchanged. NaN-only paths preserve the original source-operand choices, including Hermite's right-term-first final addition, rather than letting LLVM's register allocation choose a different payload. A fresh independent 7,000-case engine audit and 30 reduced regressions match the frozen original traces exactly in debug and thin-LTO Release; that scoped run needed no variant allowances. It does not test application scheduling, real providers or GUI behavior.

`python3 tools/oracle/regenerate.py --check` rebuilds the original algorithms in Release configuration with .NET 9 and compares generated fixtures. Reproduction uses the original .NET 9.0.0 runtime, available in SDK 9.0.100. The production plugin helper uses supported .NET 10, with SDK 10.0.404 and runtime 10.0.15 or a newer 10.0 patch; its build and tests remain separate from the oracle. Set `DOTNET` when the oracle executable is outside PATH. `python3 tools/oracle/differential_readers.py` also compares 154,609 deterministic generated cases without numerical normalization. Native serial tests compare every captured frame against an untouched-source PCHIP/TCode oracle before replaying that same capture through the independent EroScripts SR6 emulator. File decoding includes UTF-8/16/32 BOMs and replacement fallbacks.

Regeneration without `--check` updates the fixtures and their checksums; review both the generator and upstream provenance when those change.

`python3 tools/bench/compare.py --run` runs the Criterion benchmarks and the same workloads on untouched upstream source, and fails unless the port is faster on each. See [performance](PERFORMANCE.md).

The engine fixture retains the tick kernel verbatim and verifies every configured axis, ordered provider calls and complete emitted event payloads. Its raw clock/script assignments deliberately bypass production notification, seek correction, lock/link and sync-reset lifecycle logic. Controlled providers and captured broadcasts do not test real provider algorithms or scheduling. Separate fixtures now cover all four actual provider algorithms: 132 scenarios and 3,964 operation snapshots, plus 3,648 seeded noise cases. Callback tests preserve the value visible during synchronous end-of-curve sync and partial state when an observer throws. Another 102 snapshots check raw media-position correction, sync, locks, links, shared resource identity and ordered script-change callbacks. Nineteen further snapshots compare provider switching, cached values and callback failures against unchanged manager methods. Full media-resource discovery, automatic skipping and scheduling remain separate required tests.

Inbound TCode fixtures cover 117 scenarios and 11,980 parse calls, including culture-dependent minus-sign parsing. Native pseudoterminals verify fragmented button/axis gestures and default ASCII decoding for every byte value. The pure parser accepts an explicit number-format policy; application locale detection is still pending. The earlier invariant-only review is retained as a scoped historical report, not an all-locale acceptance.

Media-message time now uses the original .NET 9 `TimeSpan` conversion order, checked against 8,219 finite, non-finite, signed-zero and range-boundary cases. The shared invariant number grammar serves script readers and mpv string properties. The mpv property decoder matches 3,075 original protocol sequences, including pending-seek handling, ignored updates and exact tick conversion. Native IPC tests also require string observation order, malformed-message recovery and media reset after disconnect. Another 231 JSON.NET coercion sequences are recorded separately; independent review found 15 divergent sequences, so complete token/date behavior remains unimplemented. The presentation watch channel coalesces snapshots and cannot replace ordered engine-message delivery.

Outgoing pause values use the original yes/no strings; seek uses the original time-pos property and four-decimal `TimeSpan.TotalSeconds` text. Speed uses the same fixed formatter. The time fixture also verifies raw and converted four-decimal text; independent review additionally compared 86,039 outputs and captured production IPC commands. The actual mpv test exercises the typed commands, exact paused seek and reset after manual disconnect and process exit. Complete command encoding, locale/error semantics, startup/discovery, settings and ordered engine delivery remain acceptance requirements.

Legacy control encoding now retains typed messages until writing. It preserves raw quotation, explicit culture symbols and lossless nullable UTF-16 paths. Its strict UTF-8 model also retains partial 1,024-character-buffer writes and disposal flushing after a pending-surrogate failure. A 9,210-case original-source differential compares both byte sequences and exception classes. Independent review passed 72,479 cases per debug and thin-LTO Release profile, including every individual UTF-16 unit, plus IPC and actual mpv probes. Native tests retain the original quote/LF load failure and verify a surrogate-boundary case that loads during disposal despite a write error. Structured correlated queries remain a separate API. Automatic writer-culture discovery/updates and the complete adapter lifecycle are still open.

Original controls now share one FIFO with queries and retain upstream's unbounded admission without an arbitrary timeout. A separate 32-permit limit bounds outstanding queries through their replies. Query callers, admission, queued expiration and replies retain a three-second deadline. Once a frame starts, it finishes unless ownership ends or I/O fails: truncating a timed-out query would corrupt the stream or discard accepted controls behind it. Owner and event-consumer cancellation remain responsive during blocked writes. Regressions cover a 512-control burst mixed with 32 queries, delayed legacy writes and delayed partial query writes. Independent admission review passed six additional probes and all 22 IPC tests in debug and thin-LTO Release, including a counterexample that became the partial-query regression. This policy does not establish full media-source scheduling or application delivery.

The ordered mpv transport now uses one IPC connection, retaining repeated notifications through backpressure and publishing a final reset after EOF. Legacy controls complete after writing, as upstream does; correlated queries remain a separate API. Independent review passed scoped EOF, cancellation, full-queue and real mpv reply-order probes. Earlier dual-connection and query-barrier failures remain recorded. Direct `TimeSpan` seeks also match 4,104 original tick inputs through both control APIs.

The desktop now owns the motion worker and queues ordered MPV notifications,
manual script assignment/clear and seeks through it. Rendering consumes owned
snapshots instead of copying transport positions directly into the timeline.
Media-path filesystem work runs off both the UI and motion threads. Native X11
controls still produce the exact MPV command trace and close normally.
This wiring is under independent review; automatic repository dispatch and
plugin observers remain disconnected. It does not establish full application
delivery, timing, source or GUI parity.

Default device metadata and engine axes now derive from one TCode-0.3 definition.
The stateless selection helper borrows the original definitions; independent
review matched 4,249 original cases per profile, including first-duplicate wins,
null failures and exact default bits. This does not implement the original
process-wide activation lifecycle or custom settings import. The live Axis
Values panel and axis indicators consume owner snapshots. See the
[font rendering contract](FONT-RENDERING.md) for original small-caps shaping and
the retained tooltip font failure. Full GUI acceptance remains open.

Native output polling uses independently published axis values at each commit,
separate from the complete UI snapshots. The provider clamps before an output's
nonfinite/default fallback. Value writes use an immediate publishing setter;
raw replay initialization is closed once polling attaches. The same original
kernel fixtures run with and without polling, retaining exact finite/signed-zero
comparisons and only the recorded per-case NaN variants. The
[serial owner plan](SERIAL-OWNER-PLAN.md) records the remaining connection,
input, timeout, event-polling and UI obligations; serial application wiring
has not passed acceptance.

Media-resource identity stores lossless .NET text. Well-formed values share canonical UTF-8 storage; unpaired surrogates retain exact UTF-16 units. Independent review matched 4,359,853 raw-unit cases in both profiles and another 12,968 nullable-field cases. Ordinary constructors now share String.Empty, while an explicitly supplied allocation can retain a distinct empty reference. The native path fallback and filesystem adapter match 77,419 original Linux cases, including every individual UTF-16 unit, links, FIFOs and invalid-byte working directories. Name shares its input when the original GetFileName returns the whole string. A separate review matched 36,365 filesystem/CWD cases. Windows path algorithms matched 125,632 managed-source cases, but Win32 filesystem execution remains open. This boundary does not establish plugin text marshalling or full System.Uri construction.

The stateful resource-builder shell has a separate scoped review: 3,456 snapshots and 4,318 controlled modifier callbacks match both profiles, including exceptions, null propagation, retained prior modifications, context sharing and equal-but-distinct string instances. Its fixture also checks cross-field string aliases. Successful System.Uri components are still supplied at an explicit boundary. The shell is not an implemented URI parser or a CLR modifier bridge; null enumerable/entry exceptions and getter allocation identity remain integration obligations.

Media-change/reset handling matched 2,560 independent recursive/error scenarios and 10,240 snapshots per profile. Two counterexamples became regressions: linked type must travel with its shared script resource, and reload must retain its synchronous sync-reset prelude when an inner callback clears bypass. CLR record Equals is explicitly asymmetric for base/linked records; Rust structural equality remains symmetric, and assignment compares object identity. Repository search/result application, property notifications, scheduler ownership and application delivery remain required work.

System.Uri is being ported in stages against the actual pinned .NET 9 methods. These are helper boundaries; they do not establish full URI construction or application behavior.

| Stage | Repository differential | Independent review |
| --- | ---: | --- |
| Scheme/catalog | 273,652 cases | Passed scoped parsing/catalog checks |
| IPv4 scans | 867,888 calls | 1,145,072 calls per profile |
| IPv6 validation/parsing/formatting/loopback | 266,380 cases plus 9,288 word arrays | 531,657 cases per profile after fixing three boundary defects |
| DNS/UNC validation | 836,928 cases | 867,300 cases per profile |
| Host text/casing/substring identity | 1,341,956 cases | 1,703,985 cases per profile |
| Path compression | 475,188 cases | 401,972 additional cases per profile |
| Full percent decoding | 1,390,607 cases | 613,907 cases per profile and 144 bounded non-Clone iterator cases |
| NFC normalization and bidi stripping | Pinned Unicode 15 comparisons | 1,567,183 cases per profile and 16,915 alias-pipeline steps |
| IRI ranges, transformation gate and text | 2,393,628 cases | 3,209,328 cases per profile, including bounded owned-iterator checks |
| Authority dispatch | 425,887 cases | 841,192 cases per profile and 470 string-concatenation cases |
| Absolute constructor minimal stage | 383,618 cases | 713,612 cases per profile |
| Remaining component parsing | 407,842 cases, including constructor exceptions | 1,096,515 constructor cases plus 1,820,154 canonical scans per profile |
| Resource URI properties | 539,196 initial cases; constructor regressions added | Included in scoped complete-builder review |
| Complete media-resource builder | 616,610 initial cases plus integrated 110-snapshot regression | 163,184 inputs and 169,167 snapshots per profile after fixing the bounds panic |

Historical failing IPv6 evidence remains preserved. The corrected implementation retains parsing beyond validation end, unchecked decimal conversion and native exception classes. Host casing uses jointly pinned Rust 1.100 and Unicode 15 category data, exhaustively compared to the original ICU 72 mapping. It preserves isolated surrogates, substring allocation identity, the ASCII uppercase gate, shared localhost aliases and retained loopback state. Other ICU/OS versions remain unverified. Compression preserves complete buffer mutations, and full percent decoding retains malformed UTF-8 escape spelling while decoding valid portions.

The differential runners share pinned runtime/build/comparison code. Their generated inputs remained byte-identical during consolidation. Input and result files are read explicitly as UTF-8 on every host. The builder now uses the Rust built-in URI resolver by default; its controlled component boundary remains available for registered-parser integration and oracle tests. The independent Linux/ICU72 builder review passes its tested boundary, including modifiers and real filesystem lookups. Native Windows/macOS execution, other globalization backends, registered parsers and the CLR modifier bridge remain required. Full adapter and application acceptance remain closed.

IRI and full-unescape iteration use one shared fixed 11-unit lookahead buffer. This avoids cloning owned iterators and keeps decoding linear without adding a heap allocation. Independent instrumentation checks both borrowed and owned inputs; the buffer also preserves the different malformed-percent rules of the two original methods.

The update cadence has a virtual-clock comparison covering 11,912 sequences, independently extended to 27,583 sequences and 420,743 steps: UI refresh scheduling, deferred visibility checks, loop checks, interval overshoot, errors and observer failures. Another 12,300 repository sequences compare seek-to-time/percent, script-start selection, gap skipping, loop setters and chapter selection against unchanged source methods. The corrected independent controls/collection review covers 44,229 differential sequences. Canonical chapter and bookmark collections now enforce constructor insertion rules instead of accepting arbitrary raw arrays; reader results remain exact across 154,609 generated cases.

The native playback owner runs the kernel and providers on an owned thread. Its seven regressions and six independent tests cover admission, dropped completions, live progress, callback failures, overload, owned snapshots, reentry guards, supervision and joined shutdown. Historical failures are preserved: deadline-only request draining starved controls, exposed watch guards stalled playback, queued same-thread callbacks deadlocked, and terminal causes were lost. These fixes do not establish complete runtime compatibility. Application dispatch, repository searches, ordered MPV/serial wiring and synchronous native plugin RPC pumping remain required before GUI/application acceptance.

The owner keeps the original 2 ms active and 10 ms paused cadence. Its 60 Hz UI refresh still runs, but it notifies snapshot subscribers only when a presented value changed; the resting auto-home timer alone does not count. When the engine is quiescent (paused, with no transition, sync blend, paused provider update, due loop seek or valued axis with auto-home enabled), the owner sleeps up to 250 ms instead of 10 ms. A settled auto-home timer still accumulates, because a later delay or duration change measures progress against the whole pause; with the default auto-home setting the long sleep therefore applies only to axes that have no value yet. The first request ends that sleep, and the following tick receives at most the 10 ms elapsed time the original idle cadence could have accumulated. Fixed-rate outputs still sample at their configured interval while paused, because value slots have no change notification. Output statistics are published at most every 250 ms, as the fixed-rate loop already did.

Complete script-name queries now compare against the actual unchanged `DeviceAxisUtils`: the permanent CI corpus covers 79,776 inputs, and independent debug/Release review covers 104,261 inputs across nine operations. The supplied extension set is already ordered; activating the registry and resolving its current culture remain separate work. Repository selection preserves first multi-axis reservation, null resources, case-sensitive name grouping and discovery order. Its internal name visitor avoids buffering the alias/name cross product. Linux filesystem discovery and exact LINQ index ordering passed a scoped independent 604,398-case review per profile, including supplied comparison matrices, raw paths and injected directory errors. Native Windows/macOS execution, archive loading and asynchronous search application are still required. These helper checks do not establish a working repository workflow.

The extension-cache constructor now preserves the original unstable sort and compares each sorted value against its immediate predecessor when removing duplicates. ICU equality can be nontransitive: independent native examples exposed six failures in a last-kept-value implementation. The corrected cache retains its values after alias/culture changes, permits overlapping initializers to publish, and preserves shared empty/dot identities. Its evaluated-value review passes; production culture discovery and deployment of the matching ICU backend remain unimplemented.

Reader evidence must distinguish standalone readers from the configured application. The existing 154,609-case corpus uses bare JSON.NET defaults. `Bootstrapper.ConfigureJson` installs error recovery and optional tracing that can change malformed-input results; that application behavior is not yet implemented or accepted. Native streaming evidence also shows that BOM decoding, short reads and JSON read-ahead decide whether damaged trailing archive data is observed. Whole-file decoding followed by parsing does not establish stream compatibility. The historical ZIP research found that the general ZIP library did not preserve duplicate central entries and original filename decoding. Preserve that evidence and useful tests; final-version local ZIP discovery is removed and is not an implementation prerequisite.

The source-derived UTF-16 text reader preserves original byte/BOM/decoder boundaries. The line-read extension passed 605,746 independent original cases per profile, including the prior reader corpus; the permanent mixed-read comparison covers 18,464 cases. CSV stream composition passed 287,860 independent cases per profile and has 6,092 permanent resource/byte-trace cases. The JSON character-buffer boundary passed 8,702 independent sequences per profile; incremental string/number scanners and internal counters passed another 538,640 cases per profile. Token/container state is independently under review. Configured JSON tokenization/recovery remains open; its original typed-read and recovery contract is recorded in [JSON-READER-CONTRACT.md](JSON-READER-CONTRACT.md). Stream close errors remain the adapter owner's explicit responsibility.

The refreshed GNU ARM core passed all 25 tests in debug and thin-LTO Release under QEMU with the flake's pinned ARM glibc. Independent C and Rust probes matched 153,098 original x64 math calls exactly. This establishes scoped GNU numerical evidence; the earlier musl failure remains a failure for that different runtime. The native ARM Linux quality job is defined alongside x64, Windows and macOS; defining a job does not establish that hosted CI has run or that the ARM desktop workflow passes.

Device definition values now reproduce the original two presets, defaults and Clone(name) collection/error behavior. The oracle links the actual untouched `DeviceSettings.cs`; the woven curve-only project retains a separately named device boundary. Every earlier fixture remained byte-identical after that boundary change. Axis identifiers preserve the original regex's optional terminal LF as a distinct value, including settings classification and wire output. The device fixture records 1,838 name cases, 546 axis-settings default snapshots, and preset, clone and initialization observations. The active registry, shared mutable default-template graph, live alias identity, legacy import, device editor and persistence remain unimplemented; a fresh preset-value factory does not establish those runtime contracts.

Output mapping separates value sampling, inbound gestures, frame construction and successful-write acknowledgement. The last-sent cache follows the original lazy filter, including enabled-state changes during writing. An independent 1,100-scenario audit compares 4,118 complete output snapshots, errors and bytes exactly. Update-rate and polling-error statistics have a separate 343-sequence, 28,835-snapshot exact audit, including fresh publication boundaries and NaN eviction/recovery. Serial I/O receives already encoded bytes; it does not duplicate mapping or formatting. These checks exclude full worker scheduling, property notifications and the GUI output workflow.

A second oracle builds the unchanged provider source with pinned PropertyChanged.Fody 4.1.0 and Fody 6.9.3. Its 16 cases verify duration setter equality, signed zero and NaN behavior against actual woven code. The Screen boundary implements INotifyPropertyChanged; this does not establish Stylet/WPF lifecycle compatibility or configuration-event delivery in the Rust application.

Script writers compare 5,251 single-sample cases and three sequences byte for byte with the original writers, including every signed binary power. The .NET 9 invariant general formatter has two observed binary-power magnitudes whose Dragon4 fallback emits non-roundtripping text; the port preserves those exact outputs, including their signs. A separate frozen audit covers 301,298 numbers, 20,367 writer sequences, 20,962 signed binary powers and neighbors, partial writes, flush failures and native scope cleanup. Debug and thin-LTO Release runs agree on Linux. Windows execution remains required.

## Release acceptance

The MPV source now launches a native player after the original 500 ms attach
timeout, then allows 2 seconds for its IPC server. Unix launches explicitly
select mpv's pseudo-GUI operation mode, which Windows GUI launches select
automatically. Executable discovery uses the application directory and, on
Unix, the package wrapper's PATH. Arguments retain raw UTF-16 through parsing
and native marshalling. Disconnect closes IPC while the player survives; a
native test reconnects with auto-start disabled and verifies the same PID.
The scoped UI review preserves four corrected state/path bugs. The source
layout, auto-connect, downloader, configuration and native picker coverage are
still incomplete; these checks do not establish source or GUI parity.

The streaming JSON reader has scoped acquisition, typed-read, configured-model,
resource-construction and trace-state reviews.
It is not connected to application script loading yet. Production host timezone
and culture adapters, exact diagnostics and rendered trace text remain required;
a supplied conversion boundary does not implement the application's default
policy. Marker names and origins now retain lossless UTF-16 throughout resource
storage and presentation; replacement conversion is explicit at display or
native Unix marshalling boundaries.

Quality checks establish code health. They do not establish a finished port. Tested milestone commits are allowed before full parity. `python3 tools/parity/check.py --milestone NAME` validates the explicitly listed scope and its evidence/review, with unfinished work still recorded. `--baseline` is a historical 1.32.1 diagnostic, never a commit prerequisite. `--linux-baseline` is the delivery gate for retained public 1.32.1 workflows, with the documented exclusions and upstream replacements. It requires native NixOS evidence and independent review. Delivery also verifies the exact archives. The optional `--release` diagnostic checks the broader 1.34.6 scope.

UI acceptance requires both close visual and functional parity. Reproduce the original as closely as possible: preserve compact density, control placement/grouping, sizes, labels/icons, colors, visual hierarchy, dialogs, expanded states and workflows. Typography, spacing, shadows and animations must also be closely matched; only minor individual and combined deviations may pass independent matched-state review. Record original/port comparisons and justify any minor differences. Functional tests alone cannot approve a visibly different interface. Match user-visible behavior and real plugin dependencies; obscure runtime identity alone does not justify new implementation work. Preserve existing passing code and useful exact tests. Playback correctness, motion limits, reliable I/O, persistence and licensing remain strict. Batch minor reviews and retain independent workflow/release reviews.

Evidence records live in the repository and contain the upstream commit, a `pass` status, covered requirement IDs, the executed command, and SHA-256 maps of `inputs` and `outputs`. Their `build` includes the target, environment, build command, toolchain and the complete acceptance subject digest printed by `--subject`. A canonical input manifest covers all repository source, dependencies, assets, tests, documentation and quality/build configuration, including newly added root configuration and Cargo src/bin files. It records executable modes and direct file aliases. Directory aliases, link chains, parent traversal and links into excluded evidence/build outputs are rejected; unreadable source paths fail verification. Only explicitly named generated outputs and mutable evidence envelopes are excluded. Source, dependency, asset, test or build changes invalidate previous evidence. Review must assess what each test establishes, including equivalent screenshots and interactions; a JSON assertion cannot itself prove parity or reviewer independence.

Delivery additionally requires exact target and Release-profile evidence for every packaged file. The complete file/mode/checksum manifest and the archive checksum are bound into separate execution and independent-review records. The workflow uploads only the verified tar.gz archive, preserving executable bits and hidden resources. Gate regressions include source redirection, unreadable inputs, stale quality policy, wrong target/profile, reused review records, extra runtime libraries, changed modes, unsafe archive entries and actual execution after archive extraction. Additional NaN provenance regressions reject altered inputs, observations and review attestations. These checks bind evidence; they do not establish that an independently authored review is trustworthy by themselves.

The delivery bundle includes `rustyfunplayer-source.tar.gz`. It uses the same canonical source inputs as the acceptance subject, including Rust and managed source, build instructions, lockfiles, patched dependencies and licensing notices. Review receipts can be added without changing the source archive. The release check compares the source archive's members, modes and contents against the current build inputs before approving the enclosing runtime archive.

Upstream replacements are recorded by requirement ID in `parity/requirements-policy.json`. Linux delivery waives local ZIP discovery and requires loose adjacent and library Funscripts. The broader gate still checks the documented replacement behavior. The historical inventory and evidence are preserved.

Full release remains incomplete. Native package checkpoints, original Windows captures and component reviews cover their stated scopes only. The next strict workflow gate is mpv → script → serial/TCode, followed by OpenFunscripter → serial/TCode; see [MILESTONES.md](MILESTONES.md).

## Implementation rules

- Keep playback mathematics independent of GPUI, operating-system handles and wall clocks. Supply time and randomness explicitly.
- Keep blocking I/O and UI work off the motion loop. Reuse buffers, bound queues where compatible, and cancel and join workers during shutdown. The original media-control FIFO is deliberately unbounded: rejecting or expiring accepted controls would change script/playback behavior. Bound queries and event buffering separately.
- Parse identifiers into types at boundaries. Return meaningful errors rather than hiding a failed operation behind an empty result.
- Share immutable script data; do not copy complete scripts during playback or fan out redundant notifications.
- Prefer small concrete modules. Introduce an abstraction when it captures an actual contract used in more than one place.
- Test observable behavior and failure boundaries. Golden vectors come from upstream, not from the implementation under test.

## Approved NaN comparison policy

On 2026-11-17 the user approved matching observed original NaN variants while keeping every other value exact. The independent warm-up evidence shows different NaN payloads in the same unchanged C# Release process, with identical inputs and default runtime tiering. Acceptance must bind each allowed variant to its exact case, field and original-source observation. Finite values, infinities, signed zeroes, errors and all structural state remain exact. An unobserved NaN cannot pass merely because both sides are NaN.

Existing deterministic golden assertions remain exact. New observed-variant regression cases supplement them; this policy does not certify incomplete feature, UI, plugin or integration work. Earlier strict-failure reviews remain historical evidence and are not rewritten as passing reviews.

The integrity checker verifies the archived original observations, inputs and review hashes, and checks each fixture against those exact input/trace records. The historical assembly hash is descriptive: its original SDK was not captured and the binary is not archived. Current oracle regeneration separately rebuilds with pinned SDK 9.0.100 and .NET 9.0.0 Release, then tests the recorded cases throughout 12,000 finite warm-up runs under default tiering. This run reproduced both recorded patterns for all four inputs; a run need not observe both because JIT scheduling is nondeterministic. Every observed trace must match one complete recorded trace exactly. Regeneration cannot silently add variants.

## Native serial desktop progress

The desktop now has a connection-owned serial worker, port refresh/selection, connect/disconnect and visible failures, fixed pacing/dirty/offload controls and per-axis enabled/range settings. A real X11 test drives mpv, file drop, playback and inversion through GPUI, observes kernel-PTY wire values, disconnects/reconnects, closes the app and restarts it from its atomically saved XDG settings. The independent SR6 emulator replays that captured wire as a separate mode; the original 720-command oracle comparison remains unchanged. Native unplug checks also cover silent dirty-only output.

Advanced serial settings, multiple concurrent targets, polled mode, shortcut assignment, locale/plugin observers and full configuration migration remain unfinished. The actual new serial desktop workflow still needs current NixOS execution and independent workflow acceptance. Original Windows/macOS runtime validation and full product acceptance remain open.
