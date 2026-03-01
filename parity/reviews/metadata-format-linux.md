# Independent metadata scalar formatting review

Verdict: **PASS for the frozen explicit-symbol scalar formatter, append_general, and explicitly invariant Gregorian DateTime formatting.** No new concrete defect was found. Host culture/calendar/timezone discovery, the full configured reader/application and Linux/NixOS product acceptance remain open. This is not first-commit approval.

Date: 2026-11-18. Reviewer: `/root/parity_gate`. Production and root-oracle files were not edited or built; no implementation was delegated. The completed trace-state review is unchanged. All generators, native oracle, Rust harnesses and builds in this directory are private and independent of root's expected results.

## Bound source

Production source matched the reviewed frozen copies at final verification:

- `script/metadata_format.rs`: `b9d4e1c49a0098c0684cd49a56dfb3cbc90af567e7ca95ffe26c45ee5985c7d2`.
- `number/culture.rs`: `64d3c8df296b7ff7107d7daea433ead62e0f7323bd3d38195f14c25915473993`.
- `formatting.rs`: `14336580eeb69ffd29dcd22f5fabdaf22953b57a4a25c7a067e208c75629a301`.
- Error propagation in `script/configured/mod.rs`: `52e61091f9ed4290489272154f74908578be1795b501f8ef8a9fd1bf3060c6b5`.

`scope-hashes.json` binds the remaining number/date dependencies; `compiled-source-manifest.json` binds the complete copied Rust workspace. Copied production Rust source was not instrumented or changed. Only private example harnesses and a reduced workspace manifest were added.

## Actual CLR reference

The private native project builds with SDK **9.0.100** and runs on native Linux x64 **.NET 9.0.0**, with runtime roll-forward disabled. It constructs actual boxed Int64, BigInteger, Double, Boolean, String and DateTime values and invokes actual object `.ToString()`, using a cloned invariant culture whose NumberFormatInfo receives the supplied raw UTF-16 symbols. Null uses `value?.ToString()` as required for nullable metadata IDs. This does not model a null dereference for a required metadata field; that remains the caller's responsibility.

Date cases use the unmodified invariant culture's Gregorian default G pattern. All dates have default symbols, and the native expected values are actual DateTime.ToString results, not a second calendar implementation. `reference-binaries.json` records the exact System.Private.CoreLib, System.Runtime.Numerics and System.Text.Json runtime hashes; SDK/runtime/host provenance is retained separately.

Input and output strings are arrays of raw UTF-16 units. They retain isolated surrogates and NUL rather than passing through lossy JSON string encoding. Native symbols are accepted by real NumberFormatInfo setters. Arbitrary invalid configurations, such as an empty NumberDecimalSeparator that the CLR rejects, are not treated as valid runtime cultures.

## Independent differential results

**Zero differences in both debug and thin-LTO Release across 2,200,887 cases per profile.** Full original/Rust output and inputs are retained, not only hashes or summaries.

| Coverage | Cases per profile |
|---|---:|
| Scalar values and explicit symbols | 1,048,938 |
| Invariant Gregorian DateTime | 1,151,949 |
| Total | **2,200,887** |

There are **65,604 valid NumberFormatInfo configurations**. The corpus exercises all 65,536 raw UTF-16 units in distinct negative sign, positive sign, decimal separator, NaN, positive infinity and negative infinity symbols. Additional configurations include empty permitted symbols, multi-unit signs/separators, collisions, paired/unpaired surrogates and NUL. Distinct field prefixes prevent an incorrect symbol choice from hiding behind equal text.

The 772,230 Double cases include 300,000 random raw bit patterns, every binary exponent with mantissa boundaries and both signs, decimal exponent/notation neighbors, signed zero, subnormals, infinities, NaN payloads and both previously observed original general-format quirks with neighbors. Direct append_general output is independently compared as well: an existing prefix `[D800, 0000, 0011]` must survive before the exact actual Double.ToString result.

Integer cases include the signed 16-bit range, random Int64 values and extrema. Canonical BigInteger values cover signs, zero and lengths through 4,096 digits. The BigInteger variant's documented canonical-digit representation is the input contract; arbitrary noncanonical strings are not CLR BigInteger objects. Boolean formatting remains True/False. Every raw UTF-16 unit is also exercised as a string value, and actual String.ToString reference identity matches the Rust retained allocation, including empty strings.

Date cases include **every month start/end in every year 1 through 9999 with all three DateTime kinds** (719,928 cases), every second with five fractional-second values spanning truncation/rounding boundaries (432,000), and minimum/maximum tick controls. G omits fractions and kind/offset suffixes. For every default-symbol case, the Rust harness additionally asserts that the public InvariantMetadata implementation agrees with the direct formatter result.

`debug-comparison.json` and `release-comparison.json` contain exact counts and zero-difference results. All compared code-unit arrays and append prefixes must match exactly; no input-dependent allowance or output normalization is applied.

## Fallible callback/trait checks

**41 private checks pass in each profile.** Non-date values do not invoke the date callback; a date invokes it exactly once and passes the unchanged date. A returned concrete error and its Arc identity survive the Result unchanged. Invalid Rust DateTime tick carriers return the typed invariant formatter error; they are defensive Rust inputs, not valid constructed CLR DateTime values.

A fallible MetadataFormatter is exercised through root/nested `$id`, `$type` and `$ref` conversion sites with JSON-error handling and trace independently enabled/disabled. Every case returns ModelError::Formatting with the same concrete source error/identity. It is not swallowed by JSON recovery. This matches source classification: Formatting is not a JSON error. Original ar-SA/calendar failure research belongs to the separate application-model reviewer and is not duplicated or newly approved here.

## Remaining boundaries

This is an explicit-symbol/invariant formatter, not ambient culture support. The native application must supply live actual NumberFormatInfo and the actual selected DateTime calendar/pattern formatter for non-invariant operation. InvariantMetadata is appropriate only when invariant formatting is deliberately selected, not as an unproved host fallback. No automatic culture updates/discovery, non-Gregorian calendar, date parser/timezone conversion, plugin marshalling, configured serializer completeness or full application claim follows from these results.

**Overall product gate remains FAIL/open. No commit approval.**
