# Independent JSON trace state review

Verdict: **PASS for the frozen, scoped token/scope state implementation and trace effects of the three tested reader entry points.** The initial implementation failed; its confirmed defect is corrected. This does not approve JSON trace text rendering, log delivery, the full JSON reader/configured serializer/application, Linux product completeness, or any commit.

Review date: 2026-11-18. Reviewer: `/root/parity_gate`. No production or root-oracle files were edited or built. All probes were authored and run privately in this directory. Root's reported differential results were not used as expected outputs.

## Source binding

- Corrected `script/json_trace.rs`: `ebc4a4a77cfa253a86323cc09c4e669539c13c7a31949be77c80939edc3b13cf`.
- Shared `script/json_state.rs`: `4e5a378bd843986b19f32fe2e536f97ffb0cdde70133c1ceb3acee993a0df585`.
- Frozen `script/json_reader.rs`: `3385ab2d930bc5ac740d4679182beedff22f72ff88de0c1e645e41591fcbcc17`.
- `script/json_reader/typed.rs`: `0c47d8751f36fbdbb547494b7564b0d76a5e78cc951d834cad1411bfa5d8fdbb`.

At final verification the writer/shared-state/typed files still matched production. Production reader hash `446b2a7c41d12eecda4af38f2e60d2b330ffbe1fb6c08ea2d8045eb305a0e15b` adds `read_content` and `skip` only; the tested three entry points remain unchanged. Those added methods are not approved here. `scope-hashes.json` and `compiled-source-manifest.json` bind the precise copied source/dependencies. The only private production-source alteration is the byte-exact appended `inspection-suffix.rs`, which exposes snapshots without mutating state. The copied core manifest adds serde_json as a normal dependency solely for this inspection shim. No testing seam was added to production.

## Original reference and method

Expected results come from the actual unmodified Newtonsoft.Json assembly, assembly version 13.0.0.0 / file version **13.0.3.27908**, running on native .NET **9.0.0** with roll-forward disabled. The final private harness builds use SDK **9.0.100**. Both private projects preserve the untouched DLL. `source-provenance.json` independently verifies byte equality of all five reference source files against the official Newtonsoft tag 13.0.3, including JsonWriterException and JsonPosition.

The writer harness invokes actual `JsonTextWriter.WriteToken` with `Formatting.Indented` and `TextWriter.Null`, supplies valid values for primitive tokens, and reflects private state after every operation. It compares success/failure, Invalid token/state, exception ContainerPath, null-name parameter, public Path as raw UTF-16, Top, current container/index/property, and every stack entry. It does not approximate expected state with a second handwritten model.

The integration harness constructs the actual internal `Newtonsoft.Json.Serialization.TraceJsonReader` over an actual JsonTextReader, with DateParseHandling.None and instrumented short/failing TextReader. It compares the writer snapshot and path after every Read/ReadAsString/ReadAsDouble call, return presence/boolean, inner token/state, and exact character read request/return traces. Inner exception category is intentionally grouped as Inner: this is a trace-after-acquisition review, not an approval of all inner reader exception classes/messages.

## Initial failure, retained

Initial writer SHA `579ee49e4500022b59e6e01b44016eedadb30552bbbeb28a6b6cd74d564a0714` incorrectly reported `writer.Path` in Invalid and NoClose exceptions. Actual JsonWriterException.Create uses `writer.ContainerPath`, which excludes the current position.

Minimal witnesses:

1. StartConstructor("C"), Comment, PropertyName("p"): public Path is `[-1]`; actual exception Path is empty; initial Rust exception Path was `[-1]`.
2. StartArray, Integer, EndObject: actual NoClose Path empty, initial `[0]`.
3. StartObject, PropertyName("a"), PropertyName("b"): actual Invalid Path empty, initial `b`.

`initial-failure.json`, frozen initial source, the initial executable/build log, raw initial results, and original observations preserve this failure. The corrected source uses the stack-only container path; all three witnesses pass within both complete profile runs.

## Independent results

Both Rust debug and thin-LTO Release produce **zero differences**:

| Corpus | Sequences per profile | Operations per profile |
|---|---:|---:|
| Writer state | 93,885 | 845,681 |
| Actual TraceJsonReader integration | 5,856 | 55,957 |
| Total | **99,741** | **901,638** |

Writer coverage includes all 65,536 raw UTF-16 property-name units, all representative token sequences of length zero through four, 12,000 seeded malformed continuation sequences, every primitive token variant, null and empty names, raw/surrogate names, nested repeated scopes, mismatched and oldest-outer closing, dangling-property implicit null and parent-index mutation, and custom negative signs on constructor-comment paths. Comparisons include state after errors, including property assignment/index advancement that happens before validation.

The integration run includes 24,204 successful false returns, including **588 with a stale non-None token**, 1,417 Invalid and 586 NoClose writer failures, and 23,102 inner-read failures. The actual wrapper mirrors successful acquisitions including false; it does not mirror inner exceptions. Short reads, controlled I/O errors/retries, raw UTF-16 strings, malformed/incomplete containers, typed/generic mixtures, and refill boundaries all match. `featured-reader-evidence.json` retains examples and counts.

`corrected-{debug,release}-comparison.json` and `reader-{debug,release}-comparison.json` hold exact totals; `strengthened-comparisons.log` records the final reruns. Inputs, full actual outputs, both Rust outputs, harnesses, executables, compiler logs and pinned reference source are retained. No source behavior was relaxed or learned from Rust outputs.

## Limits and remaining gate

This approval covers the stated state boundary, valid primitive/name values, and tested synchronous reader entry points. It excludes text rendering/formatting/output failures, complete exception display text, log or trace-message delivery, automatic current-culture discovery, billion-operation index-overflow/path-allocation behavior, arbitrary seeded private ABI states, date conversion, other typed read methods, added read_content/skip, configured serializer recovery and the full reader/application. The custom negative-sign tests exercise the explicit public-path formatting boundary; they do not establish automatic ambient-culture integration.

The original writer's Closed/Error states are unreachable through the reviewed write-only TraceJsonReader usage; reader Close closes its inner reader, not its trace writer. No general-purpose JsonTextWriter lifecycle or text-output approval is inferred.

**Full application and Linux/NixOS compatibility gate remains FAIL/open. No first-commit approval.**
