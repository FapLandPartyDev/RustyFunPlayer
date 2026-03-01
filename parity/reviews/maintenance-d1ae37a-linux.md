# Maintenance changes to reviewed files after d1ae37a

This note is not an independent review. It records how the maintainability pass on top of commit `d1ae37a` changed files that earlier review records pin, and the mechanical checks that relate the new content to the reviewed content. The earlier records and evidence stay unchanged as historical evidence. [record-status.json](record-status.json) marks them historical so that `tools/parity/check.py` accepts their stale pins.

## Ordinal casing table

[ordinal-linux.json](ordinal-linux.json) and [name-matching-linux.json](name-matching-linux.json) pin `crates/rfp-core/src/text/ordinal.rs` (`e0a6e7a7…`) and `ordinal_data.rs` (`406df110…`). Both hashes match `d1ae37a`. The pass changed only the generated table's syntax: `tools/oracle/generate_ordinal.py` now emits one positional `CaseRange::new(start, end, stride, delta)` per range, and `ordinal.rs` gained that `const fn` constructor. Parsing the `d1ae37a` struct literals and the current constructor calls yields the same 197 `UPPERCASE` ranges in the same order, and the generated header is unchanged. The folding, equality and uppercase code paths are unchanged.

## IPv6 parse errors

[uri-ipv6-linux.json](uri-ipv6-linux.json) pins `crates/rfp-core/src/media/uri/ipv6.rs`, which matched `d1ae37a`. The pass added one line: `#[cfg(feature = "oracle")]` on `ParseError::clr_exception_name`, a diagnostic used only by the oracle probes. The parser is unchanged.

## Distributed font faces

[font-namespace-linux.json](font-namespace-linux.json) records `ProvenanceSha256` `532db84d…`, which matches `assets/fonts/provenance.json` at `d1ae37a`, and describes twelve distributed faces. The pass stopped distributing the seven Thin and italic faces, which the interface never renders. Their provenance entries remain and are marked `"Distributed": false`. The five upright Light, Regular, Medium, Bold and Black faces are byte-identical to the files listed in that reviewed provenance. `tools/fonts/namespace.py --check` still regenerates all twelve faces from the pinned archive and verifies their hashes. It now also rejects an undistributed face found in `assets/fonts` and reports `Verified 12 private font faces (5 distributed)`. The review's selection scenarios that loaded twelve private faces no longer describe the shipped set.

## Removed icons

[`parity/evidence/ofs-desktop-linux/source.sha256`](../evidence/ofs-desktop-linux/source.sha256) is a run receipt for the `ab7c7f3`-era OFS desktop checkpoint. It lists `assets/icons/chevron-up.svg`, which the pass removed together with `hand-clap.svg` because no code referenced either icon. `assets/icons/provenance.json` drops both entries, and `tools/icons/check.py` passes for the 67 shipped geometries. Most other sources in that receipt had already changed before `d1ae37a`. The receipt describes the binary it tested and is not rewritten.
