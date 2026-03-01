# Independent Linux review for Internal playlists

**Scoped pass.** The reviewed native Linux X11 build ran the Internal playlist with real kernel PTY Serial output. The workflow loaded repository matches for a text playlist, skipped a missing row on shuffled Next and Previous, selected a playable row with one click, played and paused, accepted an eight-second script by native Xdnd, sought to its midpoint, removed the missing row for the session, and restored the saved playlist and Shuffle preference in a fresh process. Both Serial descriptors closed normally.

## Build identity

| Input | Identity |
|---|---|
| Parent commit | `a604ddce98e9841846702d7567892eb39104f1f4` |
| Frozen integrated production tree | `dec4696a1aae26d417b67d7b394556a31e0f60f9` |
| `internal-duration-app` SHA-256 | `e96809cc184406b91cf51b92bc2268d85564d68f94b03c2397778ff6816584f9` |
| Executed `smoke_internal_x11.py` SHA-256 | `dc744dcffde3960a596116f795e3ddd6b8491c235b1644c383ead5155a064434` |
| Executed retained `smoke_x11.py` SHA-256 | `a677cda712a8acf298e97422052ee837399d769433ca77988c2df5731e5cad61` |

The launcher points to the frozen executable. The reviewed `crates`, `assets`, and `vendor` paths had no diff from the frozen tree. The successful Internal retest changed only the test's manual script from 10–90% to 20–80% and its expected first TCode from `L02600` to `L03200`. The initial probe rejected `L02927I10` under its stricter test bound of 3000–6999 for L0. The retained mpv test changed its Recursive checkbox target and crop from the coordinate now occupied by the adjacent static index control.

## Motion and state

- All 846 captured frames form the same 50,748-byte payload in binary and JSONL. Timestamps are monotonic. Each frame contains each configured axis once, in the order L0, L1, L2, R0, R1, R2. All commands stay in the stricter fixture bounds of 3000–6999 for L0 and 2000–7999 for other axes. Observed L0 spans 3200–6799.
- The first session shows repository motion `L03200/L16499`, the alternate `L06799`, and the first item again. In the manual phase, the trace returns to `L03200` and settles at `L05000` after the halfway seek. The corresponding screenshot displays `00:00:04.000`.
- The SR6 emulator replayed all frames at captured timing and reached the exact last targets on all six axes. Separate replays also passed for frames 1–802 and 803–846. A unique 10.181416563-second inter-frame gap identifies the restart boundary, consistent with the harness's assertions for two separate descriptor closures. The next-largest gap was 0.427455374 seconds. [Replay log](sr6-replay.log) · [Pinned EroScripts SR6 emulator](https://github.com/Eroscripts/osr-emu/tree/15a0c58793ebecba599a2c2cd9e2a12166ce6353)
- The playback owner calculates the duration from its actual assigned scripts. The desktop sends a duration only for the ordered current item, and the clock rejects old item revisions and superseded duration sequences. Clearing the last assignment follows the owner path to duration and AB-range invalidation. The actor tests cover a stale duration and a stale EOF reply after a second attempt begins. The singleton Shuffle and track Loop test establishes a forced start position followed by Playing. The owner test checks current-item AB resolution. Manual Clear remains a source-level finding for this exact desktop run.
- The frozen workspace tests and Clippy completed successfully. The exact executable also passed the corrected full real-mpv desktop regression, the live static repository rebuild workflow, and the native desktop workflow with the public OFS peer. I read their execution receipts as retained-workflow evidence.

## Paint

The empty and populated screenshots paint through the Serial footer. The active Shuffle icon is visibly darker than its off state, the harness asserted Loop on and then off when Shuffle was enabled, and the missing item appears distinct from the selected playable row. The icon integrity check verified 56 registered geometries and their original license notices. The public original Internal XAML provides a comparison for controls and glyphs. Matched Windows Internal screenshots remain open.

## Evidence digests

SHA-256 values identify the retained inputs by their source filenames. The executable hash is recorded above.

| File | SHA-256 |
|---|---|
| `internal-duration-gui-retest.log` | `6eb13c69295a5121b96ae0b1c546fee01022b5243def7cade3db1a6ba90bee7e` |
| `serial-wire.bin` | `cf3410353806fc3271a1149a790e3eb3e66384931088fc9239b37b00fe4b9255` |
| `serial-wire.jsonl` | `29cb6e25eb2c231edce0d6a6cdd301c6139666d7736e35e464e08485760bebb5` |
| `empty-playlist.png` | `ee72420df35b46b6f97c0de8db114e796d036528c080214a1d95cb829b23d1b2` |
| `first-playlist-item.png` | `ede8f182f52b159c1f4a273833466ffe4ee2aed3055b8f833a0dc8ba5d9f4ca8` |
| `paused-playlist.png` | `a275ede76e2c78ce496bc2c5b6df7a977036111f31caa2c163b7d20a2463ef3a` |
| `manual-script-halfway.png` | `0bd4572fc604c14a146d73fbf31a00966939470fea3550425f543209e2a53b81` |
| `saved-internal.json` | `d2c831c5006deb05e1af95b451d7ad8310a3fe4d0de5286aff31dfd1e1cee47f` |
| `internal-duration-mpv-retest.log` | `b9bf69fd24966f46e05a8e04a25118a329b19de224168ea227848121cc2adce1` |
| `internal-duration-static.log` | `547f29fac24d74526ccdbbd5910b2acfe57b960777e8bb4342bd1b1c17a6fa8b` |
| OFS `workflow.log` | `cd8ac06816b2695d0843f71096f6220839f19d30b25a175ad3624a6e73b0175d` |
| `internal-duration-workspace.log` | `661f0b2f860349ca347ea189add7af38410c4800c586dba0644ae160d617dd5a` |
| `internal-duration-clippy.log` | `2608ed7d9df8c43e0504fb58c17d966f19dd8de1acfbc585aae46981f68c0cdc` |

Installed NixOS, physical Serial hardware, and matched Windows visuals require separate evidence. Internal repository picker selection, a desktop clear of the last script, managed callback seeks across playlist items, and a script change at the same instant as EOF also remain outside this replay.
