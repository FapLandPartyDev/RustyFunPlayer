# Installed original OFS profile review

The second installed NixOS run at `50f7b2e` failed. The exact x86-64 package
was registered and the test ran as UID 1000. The configured user had
`dialout` and the unrelated user did not. The package build passed 200
tests. This audit matched 1,138 runtime-related files from the source
export to the Git archive and verified the package executable and launcher
hashes. The VM test output directory exists for failure recovery and is
unregistered in the driver's store database.
[Package and guest audit](attempt-2/audit.json) · [Guest log](attempt-2/installed.log)

The corrected popup driver opened Serial Advanced Settings, changed
Preserve DTR/RTS, connected the PTY, and painted the OFS script and automatic
7-second seek. Unchanged OpenFunscripter 3.2.0 played and paused, received
the exact request `9.9654`, then returned `9.965399742126465` and `10.0`.
The final frame shows the acknowledged seek. The driver timed out while
waiting for five L03200 frames from the index it took after painting.
[Recovered screenshot](attempt-2/guest/imported-failure.png) · [OFS wire](attempt-2/ofs-wire.jsonl)

All 21,422 guest PTY packets matched their raw bytes and contained all six
axes. L0 stayed in 3200–6799. The final 197 consecutive L03200 frames
followed L06799 and preceded auto-home at L05000. Packet arrival had a
209 ms 99th percentile interval and a 774 ms maximum. The original fixture
saved its seek receipt after the entire sequence, so the failed guest run
cannot align source acknowledgement, paint, and PTY timestamps across the
host and guest clocks. The higher seek, reconnect, restart, original-file
backup assertions and strict installed timing remain unverified.
[Trace analysis](attempt-2/audit.json)

The same installed executable and official OFS peer reproduced the fixture
failure on the host when observation was delayed by 12 seconds. Serial
already captured 156 exact L03200 frames inside the discarded span. The next
1,169 frames after the old start index contained zero L03200. Another host
control showed the popup startup race. The fixture toggled the already-open
Serial panel even though the imported `ContentVisible` value expands it.
Both failures and the peer output are preserved.
[Delayed old check](forced-old-painted-475-peer/run.log) ·
[Popup control](forced-old-474-peer/output/imported-failure.png)

The test-only patch waits for the imported expansion and a painted gear
hover. For each seek it records a wire index before the request and accepts
the first five physically consecutive matching frames in that captured
span. It still waits for the acknowledged playhead. It records the fifth
frame, later observation, and partial receipts on failure. The complete
host workflow passed both with the 12-second diagnostic delay and with the
unchanged repaired fixture. Independent audits matched five exact OFS
requests, acknowledgements, and Serial plateaus in each run. Timed SR6
replay accepted 13,278 and 8,214 commands.
[Fixture patch](fixture-only.patch) · [Delayed receipts](forced-fixed-476-peer/audit.json) ·
[Normal receipts](normal-fixed-478-peer/audit.json)

The next installed test can use the same package with the repaired fixture
and an owned guest. The failed artifacts were recovered from
`/home/node/.nix-portable/nix/var/nix/builds/nix-317009-3307834902/shared-xchg/native-original-ofs/mfp-original-ofs`.
[AArch64 delivery review](ARM64.md)
