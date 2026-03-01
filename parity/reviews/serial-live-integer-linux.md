# Independent bounded TCode integer and live-converter review

Scoped verdict: PASS for the reviewed bounded integer conversion, per-token callback sequencing, tested buffer/state retention and native regression. The previous captured-input-policy failure is resolved at this explicit application-converter boundary. This is not a general CLR integer parser, automatic native culture provider, full serial worker, complete application/product or first-commit approval. Those gates remain FAIL/open. No production source/dependency edits, agents, commits or root oracle builds were performed.

## Frozen source and original evidence

Reviewed source hashes, unchanged through final-source-comparison.json:

- core tcode/input.rs: df3eafda19f23ef196de282a0f674da882e8df7b5c626c41fc027164c713bf26
- adapters serial/fixed.rs: 485bf48d3428abfa26982e9ca88d99cfb8e87cfe45940505cb2854a578733a08
- core tests/upstream_input.rs: 032f0994607f56a2270fba193887e69c5cabb0dd60dc73a35976f110d65329df
- adapters tests/native_fixed_serial.rs: 3e344248589dcdc1bc9f5806960c40008d3f33e1927fda96dbbfc36e8f60a84c

The source files and a separate copied core library are preserved privately. The earlier full serial-body report/archive /tmp/mfp-fixed-serial-review-7eu1d4ll remains untouched and records the prior failure, outgoing-symbol review and other still-open integration obligations. This report supersedes only its missing live input-conversion boundary.

The independent native primitive oracle invokes actual int.Parse(token, NumberFormatInfo) on .NET 9.0.0, using SDK 9.0.100 and roll-forward disabled. It changes the actual NumberFormatInfo PositiveSign/NegativeSign properties with raw UTF16 strings, including unpaired surrogates. It does not use production Rust or its expected outputs. With the remaining invariant NumberFormatInfo fields and this bounded token grammar, this invokes the same NumberStyles.Integer conversion as the original int.Parse(token) with that current format. Native culture discovery itself is not simulated as an accepted backend.

Official dotnet/runtime v9.0.0 Number.Parsing.cs and Globalization/NumberFormatInfo.cs were fetched and retained. Their URLs, source hashes, launcher and System.Private.CoreLib hashes are in provenance.json. The actual parser source checks HasInvariantNumberSigns, then the seven-character lenient-hyphen case before testing a conflicting positive prefix, then a nonempty positive prefix before a negative prefix. Remaining numeric digits are ASCII. The new function follows that ordering. Empty signs are not automatically treated as prefixes. Invalid UTF16 signs cannot fully prefix the well-formed BMP-digit token strings in this scope; they must not be repaired into another sign.

## Exact approved input boundary

Every generated conversion token is one to five actual .NET BMP DecimalDigitNumber units, optionally preceded by one literal ASCII minus. This includes button states 0/1 as a subset, and values that the actual TCode regex can capture. The native oracle enumerates its own BMP digit classification (370 units); the generator checks every emitted token against that set. Signs can contain arbitrary raw UTF16 and can themselves consume leading digits. No value can exceed the bounded five-digit magnitude solely by stripping a sign, so successful values and format failures can be compared without inventing general overflow classification.

No claim is made for general leading/trailing whitespace, trailing NUL, arbitrary long magnitudes, overflow exception taxonomy, embedded invalid token UTF16, leading plus, general NumberStyles, decimal/group separators, hex or a complete CLR numeric API. The production function is explicitly scoped accordingly. Inputs outside that domain were not counted as a pass or used to manufacture a defect.

## Independent differential results

Both Rust debug and thin-LTO Release exactly match 608,048 native conversion results. The native results contain 430,532 successful integers and 177,516 FormatException cases. There are zero value, success/failure or output-cardinality differences. The original results were generated independently before comparing Rust outputs; no Rust result became an allowance or expected fixture.

| Category | Cases |
| --- | ---: |
| Every raw UTF16 single-sign unit in both sign positions, with four valid tokens | 524,288 |
| Empty, conflicting, digit, repeated, Unicode, malformed and prefix sign combinations | 14,580 |
| Every native BMP digit used as a leading sign prefix, with mixed suffixes and minus | 14,800 |
| Seven lenient minus signs against conflicting positive prefixes | 3,780 |
| Deterministic random bounded tokens and custom raw signs | 50,000 |
| Longer impossible-to-match prefixes | 600 |

The corpus includes 0/1 conversion failures caused by an entire token being consumed as a numeric sign, unsigned tokens becoming negative through digit signs, mixed Unicode-digit/ASCII tails and sign precedence conflicts. It covers all individual high/low surrogate sign units; paired/mixed/long malformed signs are included in the conflict/random groups. The test is broad but is not a mathematical enumeration of every possible multi-unit sign string. Source constraints justify rejecting malformed signs for this well-formed token domain; the test does not assert a repaired Unicode interpretation.

generate.py and corpus-summary.json reproduce the corpus. cases.jsonl preserves inputs as token plus raw sign-unit arrays, original.jsonl preserves native outputs and rust-debug/release.jsonl preserve both candidate outputs. compare.py enforces exact cardinality and semantic result equality. comparison.json records zero differences; no failures were discarded or waived.

## Composed original parser and buffer/state checks

The separate stream oracle compiles the actual unchanged original TCodeInputProcessor, SplittingStringBuffer, gesture types and input base/interface sources, with explicit no-op logging and a synchronous observer boundary. Its numeric mapping helper uses the original clamped UnLerp formula. It executes 22 parse-step observations across seven scenarios; both production Rust profiles match ordered gesture payloads, raw floating-point bits and error categories exactly.

- The original failure case #switch:1 followed by $n:-1 in one read now calls the supplied production converter after the button observer changes the sign from '-' to '--'. Both original and Rust publish only the button and fail conversion before the axis publication.
- Retry with an empty input retains the original complete input buffer, including the earlier published button. A toggling observer changes the policy back on that repeated button, permitting the retained axis to parse. A later empty call emits nothing after successful drain.
- A positive sign changed to '1' can make the next button state fail conversion before its observer is called. Conversion is no longer bypassed by comparing the raw button text directly.
- An observer exception after an axis gesture preserves the buffer and leaves that axis's previous state uncommitted. Retry publishes the same delta; only a successful observer commits it, and a later empty call does not repeat it.
- A conversion failure before button publication retains its line. Restoring the policy externally permits the same buffered button on retry.
- A Unicode BMP digit can serve as a numeric sign prefix and expose an ASCII remaining magnitude; the converter and regex path preserve that case.
- An axis token textually before a button still sees the button's policy change: the original parses all button matches before the unsigned/signed passes. The new callback preserves that original category ordering rather than treating the input as left-to-right command dispatch.
- A first axis observer changes the positive sign before a second axis token in the same command. The second conversion sees the new policy; a later call confirms the separate per-name cached values/deltas.

These observations include six FormatException steps and one deliberately injected ApplicationException observer step; the other fifteen succeed. The test records observer attempts before an injected throw, rather than pretending a received-but-failing observer was never invoked. The callback does not retain settings borrows across publication; the production implementation leaves this property to application implementations but holds no application settings lock itself.

The previous API stored InputNumberFormat in the session. The revised FixedSerialSession constructor no longer accepts that frozen policy, and FixedSerialState now requires parse_input_integer(text). The body invokes InputProcessor.parse_with_integer and asks that converter for each button and axis token after previous synchronous publications. Its static parse/with_number_format API remains separately tested; it must not silently become the fixed serial application's ambient-culture path again.

Targeted persistent checks also pass: upstream_input has two tests in debug; native_fixed_serial has three tests in both debug and Release. The latter includes the original same-read policy-switch witness through a real PTY and actual owned body: conversion failure occurs before any write, and the next update returns Disconnected. Existing 768 body traces/256 inbound gestures and live outgoing-symbol mutation remain exercised. This review did not perform another whole-workspace build or re-certify every old transport path.

## Scope of the resolved objection and remaining limits

No new counterexample or required correction was found within the bounded conversion and explicit live-converter contract. The supplied parser function now provides a real source-derived component for the token domain, rather than claiming all ambient culture behavior through an invariant minus flag. The supplied converter can also propagate its own typed error; the body still poisons the session on failure instead of proceeding to formatting/write or retrying its partial caches.

The application must still acquire the correct live ambient culture/signs, supply a compatible converter for the actual worker context and preserve synchronous publication/effect order. Merely having this API or passing a default callback does not establish that native backend. Concurrent mutation of shared NumberFormatInfo, host OS/NLS/ICU selection, locale lifetime changes, plugin marshalling, cross-process scheduling and Windows/macOS/NixOS runtime integration were not accepted. Numeric prefix comparison here is exact provided data; it is not a substitute for finding that data from the original culture model.

The new bounded helper does not resolve the original body report's pending owner prerequisites: open/status/awaited Sync order, thread/scheduler elapsed and sleep, statistics including zero-byte bodies, cancellation, reconnect/drop, polled mode, queued shortcut/plugin integration and complete desktop/UI wiring. Nor does it approve every original lock scope/property notification or custom device definition. Existing output-symbol and native serial evidence remain independently scoped and unchanged.

The stream and primitive programs, source copies, primary runtime sources, logs and current-source hashes are retained. Initial orchestration attempts used a nonexistent command working directory and never executed a probe; they did not change source or produce a candidate failure. There were no comparison failures in this reviewed corpus, no expected-output edits, no custom allowance or advisory/policy waiver. The component boundary passes; full serial/application/product/first-commit gates remain FAIL/open.
