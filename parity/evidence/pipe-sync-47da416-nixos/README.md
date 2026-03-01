# Pipe and Sync Settings in booted NixOS

The installed application ran as UID 1000. Independent review compared all
931 packaged source inputs to the frozen tree and all application code and
assets to `47da416`. The only application-input difference against the commit
was a later icon-provenance paragraph. The executable SHA-256 is
`92b64b3e8a792ea704f0466fe2c40176d8230b1be3c7b8f237817c95e8a5eab9`.
[Pipe review](pipe-review.json) · [Sync review](sync-review.json)

- Pipe used real mpv, alternating exact `L06799` and `L03200` targets,
  a live reconnect, clean shutdown, and connection restored from saved
  settings. The independent emulator replayed all 24,390 commands at the
  recorded timing.
  [Connected](pipe-connected.png) · [Restarted](pipe-restarted.png) · [Replay](pipe-replay.txt)
- Sync Settings exercised both immediate and smoothed motion after a seek,
  changed the global offset, and restored the offset and four ignored reasons
  after restart. The independent emulator replayed all 140,046 commands at
  the recorded timing.
  [Restored reasons](sync-restored.png) · [Replay](sync-replay.txt)
- The aggregate result was a failure. Its older media-navigation fixture
  timed out while using a heatmap screenshot to read the playhead beneath a
  chapter tooltip. The maintained test uses the real backend position and
  exact outgoing seek commands.
  [Guest outcomes](guest-outcomes.txt) · [Failed state](earlier-navigation-tooltip.png) · [IPC trace](earlier-navigation-wire.jsonl)

The compressed JSONL captures retain every frame with its original time.
Decompress a capture and pass the resulting file to
`npm run --prefix tools/emulator verify -- /absolute/path/to/capture.jsonl --live`.
[Pipe trace](pipe-wire.jsonl.gz) · [Sync trace](sync-wire.jsonl.gz)
