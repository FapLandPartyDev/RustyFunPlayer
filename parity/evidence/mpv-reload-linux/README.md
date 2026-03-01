# Native mpv Stop and Load

With real mpv 0.42.0, the earlier adapter reset the application to paused at the default rate after Stop. mpv retained its current pause and speed properties. Loading another file at the same settings left GPUI and the motion engine paused while the new file advanced inside mpv. [Reproduced failure](regression-before.txt)

The corrected adapter keeps known session controls across a media reset. Stop still clears the active media and resets its presented state. The next path restores unchanged controls in order, with speed before playback resumes. Fresh wire observations supersede the remembered values. The existing IPC observer requests and serialized controls remain unchanged. All five native mpv tests and the original numeric event fixtures passed. [Native tests](native-mpv-tests.txt)

The exact corrected Linux binary passed the full native GPUI and serial workflow, including heatmap and bookmark seeks, motion limits, script libraries, script-group switching, source removal and settings restart. The emulator accepted all 37,948 commands and confirmed all six targets. [Script group capture](repository-groups-switched.png) · [Binary and wire identity](native.json) · [Live replay](independent-emulator.txt)

Independent tests verified native Stop and Load with interim pause and speed changes. A separate controlled IPC peer filled all 64 event slots and observed replay in path, speed and playing order. Queued controls still completed, buffered observations drained on EOF, and the terminal reset arrived once. [Independent adapter tests](adversarial-mpv-tests.txt)

This reproduces the stopped-motion symptom of the earlier guest run. The earlier guest artifact leaves its exact IPC sequence unverified. Installed NixOS testing of this revision remains open. [Checksums](SHA256SUMS)
