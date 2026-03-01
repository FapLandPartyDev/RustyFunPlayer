# Media path modifiers and URL mapping on native Linux

The GPUI desktop workflow used real mpv, an owned HTTP endpoint, and a kernel
serial PTY. The tested executable SHA-256 is
`0de606dcfec80c1362ea96fcb78b33ac7266cc9b37132590abaddec824fcf4e9`.

- Map media path to file associated the current remote URL with an existing
  local media file. mpv continued playing the same URL. The application found
  the adjacent local script and produced exact TCode at both seek positions.
- Adding, moving and removing Find/Replace rules changed which local script
  played while mpv stayed connected. The original URL and saved rule were
  restored with the same serial targets after restart.
- The independent SR6 firmware emulator accepted all 12,444 commands at their
  recorded timing. [Desktop run](desktop.txt) · [Replay](emulator.txt) · [Frame capture](serial-wire.jsonl.gz)

Independent review verified that mapping uses the latest raw URL even when
only its query changes. A stale file selection was rejected when the same URL
reappeared after a different item, including during the asynchronous file
validation. Reordering Decode and Find/Replace cleared and restored the
script from the original URL with no source command. Editing a mapping did
not initiate Auto-skip, and a fresh item still sought to the correct script
start. [Chooser review](chooser-review.json) · [Rule order](order-review.json) · [Auto-skip](auto-skip-review.json)

The toolbar uses the original FileReplaceOutline and LinkPlus geometry in
their original order. The modal retains the original fields, per-rule
controls and labels. The standalone X11 session exercised the GPUI path
entry used when a system file chooser is unavailable.
[Rule editor](modifiers-ordered.png) · [File selection](map-file.png) · [Restored](restored.png)

The .NET 10 oracle exercised 19 cases covering ordinal and case-insensitive
literal replacement, common regex replacements and lookaround, the three
decoders, and rule ordering. The Rust test reads those output values.
Run `dotnet run --project parity/evidence/media-path-linux/oracle/Probe.csproj -c Release`
to reproduce the observations. [Fixture](../../fixtures/media-path-modifiers.json)

The regex suite still has differences in mixed named and numbered
backreferences, some Unicode matching, and the end-of-string anchor before
a final newline. Native system chooser execution, matched Windows visuals
and installed NixOS evidence for this scope remain open.
[Unresolved regex differences](dotnet-regex-open.json)

The dependency audit passed license, source and ban checks. Seven
unmaintained dependencies elsewhere in the workspace still fail the
advisory check. [Audit result](dependency-audit.txt)

The first installed guest mapped and played the local script, added the
second rule, and played the alternate script. Its Move up step did not
restore the first script before timeout. The same guest also timed out
waiting for an AB menu hover. The maintained tests now witness the reordered
fields before closing and use keyboard selection for the AB menu. Both
revised tests passed on native Linux/X11.
[Guest outcomes](nixos-first-outcomes.txt) · [Rule order failure](nixos-order-failure.png) · [AB menu failure](nixos-navigation-failure.png)
