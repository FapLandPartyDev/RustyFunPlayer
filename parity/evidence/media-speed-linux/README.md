# Native playback speed shortcuts

The shared catalog exposes absolute and relative playback speed. The playback owner evaluates a relative change against the speed last reported by the source. It applies the original one-percent floor and near-100% snap before queueing the control. The wider application state updates from the source's observation. [Independent review](review.md) · [Runtime hashes](runtime.sha256)

- Real mpv received exact `1.2500`, `1.5000`, `0.0100` and `1.0000` wire values. The unchanged SR6 emulator accepted all 10,956 commands at recorded timing. [Wire](mpv/mpv-wire.jsonl) · [Replay](mpv/sr6.txt)
- Unchanged OpenFunScripter 3.2.0 reported 125%, then 170% after a separate client changed the rate. The relative shortcut advanced it to 195%. Both script plateaus reached native Serial, and the unchanged SR6 emulator accepted 4,488 commands. [Peer events](ofs/peer-events.jsonl) · [Replay](ofs/sr6.txt)

Two earlier OFS runs remain in [prior](prior/). Other adapter runtime responses, installed NixOS and live source replacement during a rate change remain open.
