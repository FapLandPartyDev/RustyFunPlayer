# Media path rules on installed NixOS

Real HTTP mpv playback passed live URL-to-file mapping, ordered literal rules,
deletion and restart on the installed package as UID 1000. The reviewer matched
940 packaged inputs to the frozen tree. Application code and assets matched
`7322421` apart from a later icon provenance paragraph. The ELF SHA-256 is
`f92646ce13a679bb9febbcfd9759c83909c6b62367e883f3ed1b2a95feeb08f7`.
[Independent review](independent-review.json) · [Mapped file](mapped.png) ·
[Rule order](modifiers-ordered.png) · [Restart](restored.png)

The external SR6 emulator processed all 165,756 TCode commands at their
original timing. The independent check also matched the full raw stream
byte-for-byte to its 27,626 JSONL frames. The first emulator tool session
ended with exit 143. The recorded supervised replay completed successfully.
[Replay](replay.txt) · [Wire trace](wire.jsonl.gz) ·
[Initial replay result](initial-replay-result.json)

The aggregate guest run failed in the AB test during the Set end step. Its
failure screenshot shows the dropdown open, and the mpv trace ends after the
initial exact seek. The guest terminated and cleaned up. The system file
chooser, .NET regex differences, original Windows visuals and the AB workflow
remain open for this checkpoint.
[AB screenshot](ab-failure.png) · [AB wire trace](ab-failure.jsonl)
