# Scoped independent MPV large-line and retained-prefix EOF review

Verdict: PASS for removal of the arbitrary 1 MiB incoming-line limit and the retained-prefix EOF correction, on the frozen Linux x64 source below. Overall MPV framing compatibility and the full product remain FAIL/open. No production files were edited, no root oracle build was run, and no subagents were used.

## Source and original provenance

Production `crates/rfp-adapters/src/mpv.rs` SHA-256: `69fbc35f01715ed404fa98588cf5f36ceaad0b5d5709b0085dc8d24f60a2475e`. `read_message` at line591 calls `read_until(b'\n', message)` without the former arbitrary cap. A zero newly read count means Disconnected only if the accumulated vector is also empty. All six focused source/oracle hashes remain identical in `final-source-binding.json`; `compiled-source-manifest.json` binds the copied Rust source and private harness. `production-mpv.rs` is the original snapshot; the private unit-test file is exactly that snapshot followed by `framing-unit-suffix.rs`.

The reference is untouched MultiFunPlayer1.32.1, commit `36c08fbb99ac9398a63ff1cca1bbf68cd2228a94`, MIT. Original `MpvMediaSource.cs` SHA-256: `58e0446561b280a2d11164ca33bda43dc31f8c84e70487f7561940d26b553258`. Its Run creates `new StreamReader(client)`; ReadAsync calls `reader.ReadLineAsync(token)` (line157), then the JSON.NET decoder, without an application line-size cap. The private .NET SDK9.0.100/net9.0 helper executes actual runtime9.0.0 `StreamReader.ReadLineAsync`, followed by the unchanged extracted original decoder `MpvSource.cs` (SHA-256 `7138c7492ae0db556e158209cd64804591f7e125c34cca27dbdcd2c9f13ecd54`). The extractor check against the copied original succeeds. The native probe is not a reimplementation of StreamReader or the original decoder.

## Independent execution

`generate.py` creates38 original-observed cases,22,023,674 input bytes.33 cases exercise the approved changes;5 explicit negative controls preserve known failures. `comparison.json` shows, separately for debug and thin-LTO Release:38 cases, zero unexpected message differences, zero invariant failures, and the same5 known differences. Actual expected decoder outputs come only from the native helper. `binaries.json` binds the executed binaries. Reduced private Cargo workspace excludes the unrelated UI; the root release profile still has `lto = "thin"`.

Positive cases include trailing whitespace at1MiB−1,1MiB,1MiB+1 and2MiB+19, with LF, CRLF and final EOF without a delimiter; JSON string values larger than1MiB and2MiB; malformed/empty/whitespace lines interleaved with valid property messages; seek state retained across an invalid position; path reset followed by another path; and original protocol string-valued property notifications. Original .NET line lengths and raw UTF16 hashes, consumed positions and byte-read traces are retained in `native-v2.jsonl`.

Nine native gated cases prove that an unterminated valid line remains pending while the underlying stream is open and is delivered when EOF is released. Four cancellation cases prove original ReadLineAsync cancellation before EOF produces no line. The Rust cases use real Unix sockets and the actual production MpvSession.386 controls in total are checked against exact FIFO command arrays; some completion futures are intentionally dropped. The last control completion is retained as a barrier before explicit owner shutdown. Every admitted control in these live-session scenarios reaches the peer; no control is retracted merely because its completion future is dropped. This is not a promise to drain commands after an explicit shutdown or remote disconnect.

Two private unit tests execute the actual private `read_message` in both profiles. A16-byte duplex buffer and a counted AsyncRead make the cancellation case deterministic. For three prefixes (one space, a valid path notification, and65,537 bytes), a biased select first polls read_message until it has consumed every prefix byte and waits for more, then selects a ready control surrogate and drops that future. The accumulated vector exactly equals the prefix and the BufReader has no remaining buffered bytes. Closing the producer makes the next read return exactly zero newly read bytes. The current helper returns the retained prefix once; after the caller clears it, the next read returns Disconnected. A second test reads a2MiB+19-byte line plus LF through the same16-byte transport and verifies every byte, then an empty EOF disconnect. Both tests pass debug and Release (`unit-debug.log`, `unit-release.log`).

All22 existing `mpv_ipc` tests pass independently in both profiles, including the existing blocked-write/query-expiry and accepted-control regressions. All3 native mpv tests pass in both profiles against mpv0.35.1/FFmpeg5.1.9, including original malformed-path behavior, partial UTF16 encoding disposal effects, ordinary controls, seek ordering, disconnect and reconnect. These are regression checks, not complete adapter acceptance.

Final ordered delivery is checked through `events.recv()` until None: all decoded events precede the terminal Reset and no further event follows it. Snapshot connected=false, path cleared and reset_sequence equals the number of real reset messages plus the terminal reset. A path-reset notification can legitimately make reset_sequence2; it is not required to be1. Remote EOF reports Disconnected through shutdown; explicit owner cancellation reports success in these cases.

## Existing concrete failures retained

All five cases differ identically in both profiles, recorded with original and Rust outputs in `comparison.json`:

- Bare CR between two path notifications: original delivers both paths; Rust LF-only framing discards the combined JSON and delivers only terminal Reset.
- Initial UTF8 BOM: original strips the BOM and delivers the path; Rust drops the notification.
- Invalid UTF8 byte FF in a quoted path: original delivers a replacement-character path; Rust drops the notification.
- UTF16LE BOM input: original detects/decodes UTF16 and delivers the path; Rust drops it.
- JSON.NET single-quoted object: original delivers the path; serde_json rejects it.

The previously identified15 JSON.NET token/date coercion gaps are not retested or approved here. Automatic culture, owner/drop/disposal equivalence, all query/admission/lifecycle semantics, Windows transport/runtime, UI/plugin integration and full application acceptance remain outside this review. Existing cap removal does not remove ordinary allocation or framework string-size limits; this review does not allocate near those limits.

## Limits of the native comparison and preserved harness corrections

The native probe records actual lines and decoder messages. A final Reset is appended by `compare.py` as an explicit source-based projection of original Run after cancellation/disconnection when `IsDisposing` is false; the helper does not instantiate the Windows NamedPipeClientStream or assert its IsConnected/disposal lifecycle. The private root socket's terminal Reset/order is observed directly. Source disposal suppresses original Reset when IsDisposing=true; that remains a lifecycle question rather than an approval here.

Early private harness attempts are retained. Initial native launch lacked the local ICU library search path; initial real-mpv launch lacked the pulseaudio/BLAS search paths and timed out without creating a socket. After fixing only private environment variables, native runtime9 and all real mpv tests passed. The first Rust helper build needed an explicit Arc<str>.as_ref() serialization conversion and isolated --lib selection; no production change was needed. An initial cancellation case awaited only even command completions and could stop the owner before the final dropped completion was written. The private harness now retains the last completion as the explicit shutdown barrier; the early log is preserved and is not classified as a production defect. The first native gated harness mode was restricted to genuinely single-line inputs so a prior completed blank line is not mistaken for a pending EOF read. The private comparison's first reset invariant was corrected to count legitimate decoded resets.

No new concrete defect was found in the two reviewed production corrections. This scoped PASS does not waive the concrete failures above, the user's full independent parity gate, or the first-commit condition.
