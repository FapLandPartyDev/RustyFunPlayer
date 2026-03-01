# Independent plugin inspection and cancellation component review

Verdict: **PASS for current-header source inspection, companion-path discovery and canceled sequential control transport**, after fixing the reproduced Linux uppercase-companion lookup bug. **Unmodified plugin compilation/execution, legacy API compatibility, GPUI-backed WPF views, final-version parity, booted NixOS and release acceptance remain OPEN/FAIL.** Recognition of a source header is not a plugin compatibility pass.

Production files were read-only. Source snapshots, exact hashes and helper assembly identities are recorded in `source-snapshot/` and `identity.json`. The base HEAD was `e330f1d76c78616ada2fbcc18dc5cbe62da863d3` plus the recorded uncommitted component changes. The unrelated OFS GUI driver edits were outside this review.

## Primary references and actual inputs

The author's [current sample instructions and source](https://gist.github.com/Yoooi0/a5976f75574e09cc683aec01a1df804c) describe the marker, metadata/reference declarations and same-name companion XAML file. The [current announcement](https://www.patreon.com/yoooi/posts/multifunplayer-6-152637601) requires the marker at the top. These support the inspected current profile; they do not prove every parser edge or legacy source contract.

I independently fetched the pinned gist revision `b84704bd4309d01b4e9cf8e6575a92692b1f80e6` and verified that both existing external C# samples and the companion XAML match its original bytes. `author-source-check.json` records URLs and hashes. The fixtures remained external test inputs and were not copied into MIT production source.

The actual native helper inspected the unchanged lifecycle and view samples through a separate authenticated framed TCP peer. Metadata, ordered assembly references and the existing XAML path matched exact expectations. The source and XAML were neither compiled nor loaded as a plugin/view. Additional private assertions exercised UTF-8 BOM with leading blanks, whitespace, comment/unknown directive handling, first-metadata-value retention, ordered duplicate references and stopping at source code. These last parser-edge expectations describe the implementation policy, not a claimed unchanged-original oracle result. Headerless, misplaced-marker and differently cased marker inputs return null in this current profile. That is not legacy plugin execution support.

## Finding: uppercase companion on Linux

The first helper used exact `Path.ChangeExtension(..., ".xaml")` plus `File.Exists`. A real Linux fixture `View.CS` with `View.XAML` returned a null companion path, losing the companion that a normal case-insensitive Windows lookup would find. `uppercase-view.log` preserves the failed observation and `helper-before-case/` retains that exact helper.

The corrected implementation checks the exact path first, then selects a deterministic ordinal path from case-insensitive sibling filename matches. Source inspection confirmed that exact-name priority remains intact and no XAML is parsed or executed. I independently retested the uppercase fixture against the freshly built helper: **PASS**, the returned path is the actual `View.XAML`. I then reran the unchanged author fixtures and the private header/error cases against that same final helper: **PASS**. See `uppercase-view-fixed.log`, `uppercase-view-result-fixed.json` and `inspection-final.log`.

## Cancellation, failures and lifetime

The Rust request now temporarily owns the socket. A canceled future, write/read error, truncated reply or unexpected reply drops that socket; only a complete matching Result/Error reply restores it. Consequently a later request cannot consume a stale canceled reply. A matching method failure is reusable, which is appropriate because framing remains aligned. The private peer test verifies quick invalid-parameter/missing-file errors and a successful subsequent runtime description on the same connection.

A separate private native Rust executable used the public `PluginHost` API against an actual helper and a kernel FIFO named as a C# source. Opening its nonblocking writer proved that the native source read had been admitted. With the writer kept open, dropping the pending inspect future made the next request immediately reject the closed connection. Explicit shutdown then killed and reaped the blocked helper in approximately **7 ms**. A second actual-helper run, with no outer request cancellation, hit the API's inspection deadline and killed/reaped the blocked helper in **10.013 s**. Subsequent requests again failed promptly. The fixture was removed after all owned processes closed. See `cancellation.log` and `cancellation-result.json`.

Those cancellation/deadline runtime checks used the retained helper before the companion-case correction. Rust's request/lifetime implementation did not change afterward; its only subsequent Rust edit bounded the unit-test EOF assertion by two seconds. The final helper change was confined to companion lookup, which is reached after source-header reading; the separate final-helper header and companion tests cover it. No broader runtime reexecution is silently inferred.

Cancellation closes the sequential connection; it does not make the existing host reusable. A caller must close/drop it and create another helper. A source read blocked on a nonregular input can remain blocked in the managed helper until inspection timeout or owner shutdown/drop. This review establishes the observed bounded API deadline and explicit shutdown behavior, not asynchronous cancellation of every filesystem operation inside .NET.

## Source audit and gate limits

The helper advertises only runtime control and source inspection. The new operation validates its path parameter and C# extension, returns a null manifest for an unrecognized current header, and reports ordinary path/read failures as matching method errors. The marker is compared ordinally; metadata keys and duplicate handling are explicit. BOM-aware StreamReader behavior is retained. A discovered path proves existence/discovery, not valid XAML, bindings or view activation. The parent additionally ran UTF-16/32 BOM and existing framing/bootstrap checks; its final managed build/format/Python and prior Rust/Clippy/workspace receipts are copied beside this report. I inspected those logs; they are separate parent-run evidence.

The tested runtime was genuine native Linux .NET **10.0.15**, launched from the official SDK **10.0.404** with its local ICU dependencies. No Wine, VM or game process was used. The constant upstream API identity in runtime description is a protocol/baseline anchor; it does not show that the original application API has been loaded or that any plugin compiled against it.

Compilation and actual reference resolution, reentrant callbacks, object identity and synchronous mutation, actions/properties/messages, plugin lifecycle/settings/disposal, hot reload, legacy source/API profiles, XAML parsing and GPUI-backed controls/bindings/resources remain unimplemented or unaccepted. The headerless legacy fixture is not accepted as a current marked plugin; its appropriate versioned compatibility workflow remains open. Native Windows/macOS behavior, installed NixOS packaging and booted helper execution are not established by these Linux component checks. No full plugin or release gate passes here.
