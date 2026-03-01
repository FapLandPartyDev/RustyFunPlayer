# Independent native MPV launcher review

Scoped verdict: PASS for the tested Linux raw argument parser/native argv marshalling, FileInfo-style validation, launch/attach behavior and the corrected late-readiness regression. This is not complete source-adapter, UI, Windows, NixOS or product acceptance. Full baseline parity remains FAIL/open; no first-commit approval is given. No workspace production or shared dependency source files were edited, no root oracle build was run, and no Wine or subagents were used by this reviewer. All harness changes and builds are private.

## Frozen final subject and provenance

| File | SHA-256 |
|---|---|
| adapters/src/mpv/source.rs | dcb8de5c8e077f1be3b32e493595d6e93ae58a50c2324a574ed88c2e991cc652 |
| adapters/src/mpv/source/arguments.rs | 7d9ebe5181b7e79a58734f80670914240e81bee492723395d662e76fc7e8fe4a |
| adapters/src/mpv.rs after retry correction | 0c978f63d4ecd8dcb783ea7ea822493e37882865893add79ceb9c72b1fb9b05a |
| adapters/src/media.rs | 7c1a5e21b70b2a1bcaaa1647de78925b0ed5f91cdf085b6243bb8d0f36b57ca0 |
| core/src/text.rs | 29d442384874832d2c188846599219e9ceb7bb01a4d46ce78880928439383cdc |

Paths above are under crates/rfp-. Full names and initial/current hashes appear in launcher-source-hashes.json and final-source-binding.json. The initial shared transport was53832f53e7fbbc580d3d3ce00efd18b9f9f099f828988741ba1b85f1badf265d with20ms retries. Frozen source snapshots, failed binaries/logs and all privately appended probes are retained. Later changes are not silently included.

The original source is untouched MIT MultiFunPlayer1.32.1, commit36c08fbb99ac9398a63ff1cca1bbf68cd2228a94: MpvMediaSource.cs, AbstractMediaSource.cs and Extensions.cs are copied under frozen/. The actual parser oracle delegates to the native .NET9.0.0 private System.Diagnostics.Process.ParseArgumentsIntoList method, using MethodInfo.CreateDelegate. Metadata records actual System.Diagnostics.Process.dll SHA-2562a940f4318ab556464937893639ce8ff0fdeb48e828d1e29740728a8e4d39916 and its signature. Private projects pin SDK9.0.100/runtime9.0.0 with roll-forward disabled. No root oracle assembly was rebuilt.

## Original contract established before implementation comparison

Original OnConnecting refreshes Executable.Exists and searches three application-relative mpv.exe paths before RunAsync attempts any existing IPC. Missing executables trigger its download/dialog workflow. Original RunAsync attempts500ms IPC first; only TimeoutException enters AutoStart. It reads current AutoStartEnabled then, creates ProcessStartInfo from Executable.FullName and the mandatory IPC prefix plus Arguments, starts the child and waits2000ms for launched IPC. Other connect errors do not launch. The returned Process is ignored; disconnect does not terminate the player.

Original ProcessStartInfo.Arguments uses .NET Unix CRT-style parsing: only ASCII space/tab delimit; single quotes and shell syntax are literal; unmatched double quotes are accepted; backslashes have quote-specific pair/odd rules; doubled quotes inside a quoted region create one literal quote. It is not a shell parser. The actual native parser, rather than an imitation of these rules, supplies expected raw UTF16 argument arrays.

## Parser and exact native argv results

The independent corpus was generated before the raw16 implementation correction:379,866 cases. It includes97,656 exhaustive strings over space/tab/backslash/quote/a through length7, every raw UTF16 unit in four contexts(262,144),20,000 deterministic random raw-unit cases(seed0x132109),65 long/buffer cases and1 private-helper-null negative control. Maximum examples include65,536-unit runs.

Initial String parser b5f28a6a305724ad0af5feba9f86f05292f91fc7646623c03db739ea9d9161b7 matched353,087 valid-Unicode cases in both profiles, but26,778 ill-formed UTF16 cases were explicitly unsupported. That evidence was not treated as full parser approval. The revised actual production raw16 parser, with actual copied ClrString storage/iterator implementation, matches ALL379,865 nonnull original-runtime cases with zero differences, independently in debug and thin-LTO Release. The one null call remains a recorded native NullReferenceException/private-helper precondition negative: original launcher always passes a nonnull interpolated prefix, even when its user Arguments property is null. No expected output or allowance was learned from Rust.

Actual .NET Process.Start launches a native argv-dump executable for104 cases; the same production configure_arguments function launches the same executable in Rust. Every argv byte, including argv0 and empty arguments, matches in both profiles. These observations include isolated high/low surrogates→UTF8 replacement, valid pairs, pairs formed after quote removal, NUL inside/outside quotes, LF/CR, literal single quotes and shell-looking text. Crucially, original parsing continues through NUL, then each native C argv string truncates at its own NUL. For example `a\0b c` yields native argv a,c; it does not truncate the whole command line before parsing. The new code performs replacement/truncation AFTER raw16 parsing and preserves empty argv entries.

Native inputs/outputs and metadata are preserved under arguments.jsonl, native-arguments*.jsonl, native-spawn-v2.jsonl, native-spawn-extra.jsonl and raw16-*.jsonl. The private argv dumper returns byte hex, not re-decoded managed strings. Its first stdout splitter incorrectly removed empty lines; v2 removes only the final delimiter and preserves empty arguments. The original first output is retained and is not used as the exact-byte oracle.

## FileInfo validation and retained path behavior

Actual .NET9 FileInfo.Refresh().Exists and static File.Exists were compared on143 cases: ordinary files/directories, file/directory/dangling/cyclic links, FIFO/socket, repeated trailing slashes and dot segments.141 constructible FileInfo paths match the revised production validation after the native FullName normalization boundary in both profiles;2 constructor-invalid empty/NUL inputs remain explicit negatives, not successes or waived comparisons. Valid Unicode normalization, native replacement-path behavior and special-file results are preserved; filesystem-manifest.json describes the generated objects.

The checks found and corrected a real distinction: File.Exists rejects a trailing slash on a non-directory, while FileInfo.Exists can be true. .NET FileStatus.Unix performs lstat on the path with its final separator trimmed, but symlink target stat uses the original retained path. FileInfo.FullName itself retains the separator. The port now follows that distinction. A native .NET Process.Start using argv-dump/ or argv-dump//// throws Win32Exception.NativeErrorCode20(ENOTDIR); /argv-dump/. normalizes to the file and succeeds. Independent full Source.connect verifies a retained trailing slash produces native Launch error20 rather than being rewritten into success.

An early source inspection also found that checking a configured relative basename in CWD then passing it unchanged to Command::new could search PATH for a different executable. The corrected source resolves a lexical absolute path before launching, without resolving symlink targets. A test executes a configured relative helper with PATH empty and verifies the retained path becomes absolute and the exact helper launches. No frozen pre-fix file/runtime reproduction was captured for that earliest inspection; its correction is independently tested. The FileInfo and raw16 corrections have frozen original observations and final exact comparisons.

## Lifecycle and native process evidence

Eight independent integration tests pass in both profiles, before and after the shared retry correction:

- Existing IPC attaches with an existing non-executable file and never launches; original validation does not require an executable permission bit merely to attach.
- Missing executable fails before attempting an already listening socket, with discovery PATH deliberately empty.
- Immediate IPC error never launches despite AutoStart=true.
- AutoStart changes in BOTH directions during the initial500ms attempt are live through the shared atomic flag.
- A launched server arriving1500ms after process creation connects within the2000ms post-launch window.
- A server delayed2500ms exceeds that launched window; Source.connect returns Timeout, yet the child later serves IPC and remains alive.
- Disconnect/reconnect retains the same child PID and does not launch again with AutoStart disabled.
- Relative configured executable and retained trailing-slash error behavior are exercised as described above.

The private helper uses real native processes/Unix sockets, records invocation/PID, implements finite query responses and has an independent15s cleanup lifetime. The source launch path is not mocked in these integration tests. Existing live native mpv0.35.1/FFmpeg5.1.9 regressions also pass all4 tests in both profiles: actual source no-media launch with spaced socket/default keep-open/pause, same PID after disconnect/reconnect, ordinary playback controls, seek/event/reset ordering and previously established malformed-path/disposal effects. Tests add no-config/no-terminal/ao=null/vo=null to isolate the media player from display/audio configuration; they are not native GUI visual evidence.

## Real late-readiness defect and correction

A further review found a false-timeout/double-launch defect in the shared20ms polling retry. Native .NET9 NamedPipeClientStream.ConnectAsync(500) was executed directly with a dedicated server thread creating its pipe at450ms(control) or490ms. All8 native cases connected;490ms-ready cases completed roughly490.39–491.57ms. Source for .NET ConnectInternal uses SpinWait.SpinOnce between immediate Unix failures, not a fixed20ms sleep.

The actual Rust connect function wrapped in500ms timeout missed6/7 late cases in the first debug observation and7/7 Release despite sockets being ready around490.2–490.6ms. Initial failure logs/binaries remain. Replaying those preserved unmodified failure binaries independently reproduces7/7 misses in each profile and retains a fresh raw failure dataset. The first raw connection JSON filenames were reused by the fixed probe and overwritten; their original counts remain in logs/tool observations, and separately named replay files preserve actual initial-code observations. No transcribed/fabricated sample replaces a native record.

This was also proved at Source.connect's real launch branch. A private Command type wrapper ONLY counts and delegates actual spawn; the production connect/body/arguments remain unchanged. With an existing server ready around490ms and AutoStart=true, initial code attempted an unnecessary second process in ALL4/4 late cases per profile. Current1ms CONNECT_RETRY code attempts0/4 in both profiles. The connection witness itself now passes8/8 per profile with0 misses. Phase-tagged no-second-launch records, initial failure binaries and corrected results are preserved.

This validates removal of the observed20ms blind spot. Async1ms retry is an explicit native adaptation, not proof of identical SpinWait instruction counts, syscall scheduling, all submillisecond deadline edges or Windows WaitNamedPipe behavior. Wire/argument comparisons remain exact; no tolerance or allowed-output set was added to make them pass.

## Native adaptations and acceptance limits

Unix launch prepends player-operation-mode=pseudo-gui and passes the injected IPC endpoint as one OS argument, so a socket pathname with spaces is not split. User arguments remain later in argv and retain their original grammar. Unix PATH discovery is an explicit Nix/native addition to the original application-relative search. The [official mpv pseudo-GUI documentation](https://mpv.io/manual/stable/#pseudo-gui-mode) explains its idle/window behavior and automatic Windows selection when standard handles are unset. The actual Linux source launch/no-media test verifies the selected mode operationally; this is a platform adaptation, not byte-identical original Windows argv.

The Rust Windows GUI subsystem attribute has now been added to main.rs after the review identified the default console-subsystem assumption. The copied final source records it, but actual Windows PE/standard-handle inheritance, raw argument marshalling, filesystem behavior and default mpv launch are still unapproved. macOS and NixOS packaged/runtime behavior were not executed here.

Full AbstractMediaSource status transitions, its250ms auto-connect/disconnect delays, download/dialog/update workflow, GUI enablement/settings/picker parity, cancellation/signal/parent-exit behavior, plugin-visible FileInfo identity/CWD-binding time and application owner bridge are outside this component pass. The native PathBuf configuration boundary is not approval of CLR FileInfo object semantics. Explicit number symbols are still required; automatic writer culture updates are unapproved. Existing bare-CR/BOM/invalid-UTF8 framing, JSON.NET token/date coercion and broader media lifecycle gaps retain their prior status. The pre-existing observer bootstrap/deadline/reset behavior is not certified here. UI/feature/visual/full-product gates remain closed.

## Reproduction and evidence integrity

Private projects/build/run commands, corpus generators, native private-method and native-process probes, copied source, argument comparison scripts, source/connection/lifecycle tests and hashes accompany the report. All exact expected parser/argv/FileInfo values are native original-runtime observations. The private Command wrapper is declared only in the copied test build and delegates real operations; no production testing seam was added. Positive native regressions were re-bound and rerun after the shared retry change. Source/parser hashes remain unchanged across that recheck.

Early private preflight mistakes (temporary directory not yet created as requested cwd, generic boxed-error conversion and missing test helper visibility/accessibility) are preserved where files/logs existed and corrected only in private code. They are not production defects. The filesystem generator creates special objects; these are described rather than archiving live sockets/FIFOs/symlink cycles. Primary .NET9 source URLs/hashes are in primary/provenance.json; executed binary hashes, source seams and archive manifest bind the evidence. No approval, source omission or comparison relaxation is inferred from this scoped PASS.
