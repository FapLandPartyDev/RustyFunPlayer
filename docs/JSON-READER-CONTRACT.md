The earlier research and scoped reports below used Newtonsoft.Json 13.0.3.
The authenticated public 1.32.1 binary instead ships 13.0.4 and NLog 5.5.1;
the source project's floating `13.*` reference did not pin the older oracle
dependency. Both oracle projects now use the release versions and verify the
loaded DLL hashes before running. Existing golden fixtures reproduce unchanged
under the corrected pins. A separate release-dependency review is in progress;
historical reports retain their actual tested versions.

13.0.4 rejects an empty constructor name before token/state publication. The
streaming reader and earlier ignored-value reader now perform that check. The
JSON trace writer also changed comment rendering for text containing `*/`;
trace text remains unimplemented and unapproved.

This research records original behavior; it does not approve an implementation. The typed diagnostic does not execute resource building. `Completed: true` means Deserialize returned; the returned model can still be null or unusable by the original resource builder. All three variants share exact source policy and inputs.

| Boundary | Original observed sequencing | Implementation requirement |
| --- | --- | --- |
| double Action.At/Pos | ReadForType invokes ReadAsDouble; typed numeric token is Float even for integer spelling. | Carry an explicit requested read type into lexical parsing. Preserve exact returned float bits. |
| string names/axis IDs | ReadAsString preserves numeric spelling (`1.00e+01`) and returns lowercase `true`; it does not first materialize a double. | Preserve lexical numeric text and raw UTF16; use typed coercion at the reader boundary. |
| TimeSpan metadata | Ordinary Read produces a token, then EnsureType converts it. Invalid/null numeric-to-TimeSpan errors occur after token acquisition. | Keep conversion exceptions distinct from ReadAsString or ReadAsDouble failures. |
| null double in immutable action | ReadAsDouble returns Null at PostValue. Conversion throws. PopulateList handles the error, clears context, skips through the failed Action object, then reads the next list item. | Discard the complete Action; do not replace only At with zero. Recovery reads the skipped pos generically, not with ReadAsDouble. |
| invalid double `[` | Typed read consumes the unexpected `[` but retains Property/PropertyName and throws. Recovery then sees its contents in that retained state. | Preserve post-exception cursor/token/state; generic JSON-value parsing followed by conversion changes recovery. |
| duplicate property | Valid duplicates reach constructor contexts and the last valid value wins. An earlier conversion failure escapes the immutable constructor to PopulateList; later duplicates are skipped. | Do not erase duplicates before typed processing or rescue an already-discarded Action. |
| null Action item | Serializer can complete a list containing null. Original resource building subsequently dereferences it and fails. | Keep typed-model completion separate from successful script resources. |
| unknown properties | Ordinary Read + Skip executes lexical/depth transitions, including numbers and malformed tokens. | Do not skip bytes with a separate permissive scanner. |
| partial EOF | Read can return false with stale EndObject token and Array state. Handled unexpected-end errors can permit a partial model. | Preserve false-return token state and actual container-specific EOF recovery. |
| nonprogress | PopulateList remembers the error array index; after handling another error at that same index it throws the original Infinite-loop serialization error. | Implement original per-list guard, not a global retry count or generic ignore-and-continue. |
| max depth | Actual reader checks MaxDepth=64 during token acquisition; failure has an observable mutated depth/path/cursor. | Match token-time failure and recovery state; do not reject only after building a complete tree. |
| IOException | Exact ConfigureJson marks only JsonSerialization/JsonReader/JsonWriter exceptions handled. IO remains unhandled by that policy. | Preserve IO propagation to original outer reader catch and stop consuming. |
| app trace | Actual TraceJsonReader mirrors every token after Read/ReadAs*, including after false. Its JsonTextWriter can itself throw. | Logging-enabled parser behavior is observable; it cannot be implemented only as passive text logging. |

For `{"actions":[{},`, no-trace reads stale EndObject twice after EOF and returns a partial model/resource. With trace, the first false read mirrors stale EndObject and auto-closes both writer containers; the next false read mirrors it again and throws `JsonWriterException: No token to close`. The original configured handler handles that outer error and Deserialize returns null; original resource success changes to failure. `trace-writer-replay.json` independently exposes the real writer Top/WriteState transition 2→0 followed by the failure.

Replayable inputs: cases.jsonl. Full native calls: observations.jsonl (before/after state, tokens, depth, path, line/column, raw primitive bits/UTF16, local char position/buffer state, exact char+byte IO, recovery and trace callbacks). Smaller selected cases: witnesses.json. Never use this document as permission to accept malformed inputs beyond the observed source semantics.

The Rust streaming acquisition now composes the buffer, scanner and reader
state helpers, including typed double/string reads. The
[scoped acquisition review](../parity/reviews/json-reader-acquisition-linux.json)
matches 7,180 cases in both build profiles with date parsing disabled or an
explicit supplied date boundary. Unrestricted retry after IOException still
differs; configured MFP readers stop on that unhandled exception. Exact
diagnostic messages, configured model creation, resource building and tracing
are not approved by that result.

The [UTC-only date review](../parity/reviews/json-dates-utc.json) independently
compares the default RoundtripKind policy, including wrapped Microsoft
milliseconds, ISO suffix quirks, range failures and reference-position effects.
Native host timezone discovery, historical offsets and DST remain required.
`json_trace` implements token/scope effects; rendered trace output remains
implementation work. The configured immutable model parser has a separate
[scoped review](../parity/reviews/configured-json-model-linux.json), covering
creator/list recovery, references and identity with explicitly supplied runtime
date/formatting observations. That result does not supply production host
globalization adapters.

Configured resource construction now preserves evaluation order: root
keyframes, chapters and bookmarks are built before axis filtering, and every
matched axis constructs new collections. Metadata names retain their model
string identity across those collections. Origins and marker names retain raw
UTF-16, including literal unpaired surrogates from StringReader input. Typed
keyword strings share the original constant identities; quoted equal spellings
and repeated numeric lexemes remain distinct allocations. Resource construction
has a [scoped native review](../parity/reviews/configured-json-resources-linux.json)
covering 1,488 cases in both build profiles, with exact resource values, ordering,
collection/string identity and I/O. Runtime date/formatting policies were supplied
at explicit boundaries. The desktop still uses the earlier reader
until the configured pipeline's native date/culture boundaries are complete.
