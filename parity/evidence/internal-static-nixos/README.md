# Installed NixOS Internal and static-library workflows

The corrected Internal workflow passed as UID 1000 in a booted x86-64 NixOS guest. It used the exact previously installed app ELF with SHA-256 `c207e47a5e4c620f92919408ca9e9f1b4cf74531106d3df97b544fcb9f5da6bd`. The independent review matched all 965 application inputs and the 27 installed fixtures. [Review](report.json) · [Package binding](binding.json)

- The second playlist item loads its own eight-second L1 script from the repository. A manual eight-second L0 replaces the twenty-second L0. The painted midpoint reads four seconds and the exact `L05000 L14250` pair holds for 17.307 seconds. The app closes and reopens, the saved Shuffle state remains selected, and reconnecting Serial resumes repository motion. [Midpoint](manual-script-halfway.png) · [Restart before Serial connect](reopened-before-serial.png) · [Saved preferences](saved-internal.json)
- The independent evaluator matched 11,449 complete frames to the wire bytes and replayed 68,694 commands at their capture times with the pinned SR6 emulator. [Wire checks](wire-check.json) · [Replay](sr6.log)
- Two earlier boots passed static-library creation, restored matching, missing-cache fallback and rebuild. The accepted static trace replayed 109,104 commands. The broader real-mpv test also passed and all 106,458 frames passed wire checks. Both earlier Internal attempts failed at distinct steps. Their original aggregate results remain failed. [Earlier runs and failures](prior-report.json)

The independent archive contains the raw captures, full boot logs, fixture deltas and earlier failures. Its SHA-256 is recorded here. Matched original UI, large or remote script libraries and physical device testing remain open. [Archive checksum](portable-archive.sha256)
