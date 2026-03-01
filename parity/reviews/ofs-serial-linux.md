# Independent headless OFS → playback owner → serial review

Scoped verdict: **PASS** for the observed native headless pipeline checkpoint. No additional demonstrated blocker was found in the new bridge or owner action. Complete OFS→serial desktop workflows, GPUI controls, persistence, native NixOS and release remain **FAIL / incomplete**.

Production files were read only. The published peer and VM were not restarted. This review independently replayed the retained final capture once with the existing SR6 verifier, using a private output log; it did not modify the original capture or production source.

## Source and ownership assessment

`OfsPlayback` maps ordered OFS events into the existing media notifications, script reader, name matcher and playback-owner actions. Media paths disable local repository reload, matching the original streamed-script source. Position events carry the supplied ForceSeek policy. Script changes and removals target axes through their configured aliases. A single parsed resource is placed in one Arc and shared across matching target axes, preserving shared resource identity rather than cloning each resource. OFS names and endpoint are recorded as origin. Multi-axis reader results have no single resource in the original path; assigning None to those matched targets follows that existing contract.

The new ChangeScripts action executes every assignment serially on the existing owner, through `engine.set_script` and its normal lock, notification, dependent-link and synchronization behavior. It does not introduce a second motion engine or mutate it from the WebSocket task. Assignment order follows the matcher's target order. The bridge's synchronous filesystem/parsing work is explicitly documented for the source I/O executor; no GUI integration or heavy-script responsiveness proof follows from the small headless test.

The test processes received events in order and awaits each owner command before accepting its associated observation. It verifies the actual assigned L0 origin and all three keyframes from the stream. The headless caller sends real OFS play/seek/speed/pause controls and observes returned state events. This is a real published-peer protocol path, not an event-only mock.

## Actual wire evidence

The parent's final native-peer log records successful script assignment and two explicit seek positions reaching the kernel PTY output. The retained capture contains exactly 26 newline-terminated six-axis frames and 156 four-digit commands. Fourteen frames carry L03200, followed by twelve carrying L06799; every other configured axis is 5000 throughout. Thus at least twelve exact consecutive frames establish each required target. All timestamps are finite and monotonic, spanning 0.258821267 seconds. Capture SHA-256 is `0ff0321a3379af91091cb103161c8de307b6b0d3f40f7859493f649e53045dc3`.

The independent replay recorded in this directory's `emulator.log` passes all 156 commands and the exact final targets for all six axes. `wire-audit.json` preserves the independent frame/count/ordering checks. The original capture remains at `.artifacts/ofs-research/serial-capture-final/ofs-serial-wire.jsonl`.

## Proof limits

This is deliberately a configured headless path. The test uses Step interpolation, zero synchronization duration, disabled auto-home and motion providers, fixed 20–80% output ranges, continuous full frames and offloaded timing. Its serial synchronization callback is a no-op, and it waits for the engine's low value before starting output. It then seeks explicitly to the high plateau. These settings make exact wire witnesses clear; they do not establish default continuous interpolation, normal sync/homing, motion limits under OFS, or general playback timing.

Outgoing OFS controls in this test are sent directly through the OFS client. Its PlaybackDispatch implementation does not forward owner-generated media controls. Therefore a future GPUI action → owner dispatch → OFS command path remains required. GUI source selection/configuration, persistence/restart, streamed edits/removals/project changes, disconnect/reconnect/failure behavior and all current native NixOS checks are also separate scope. Source mapping for several of these events is present, but their complete real-peer workflows are not verified by this one native test.

The peer is the unchanged official Linux OFS 3.2.0 build with isolated legacy libmpv/Mesa used as test infrastructure. Its known software-graphics errors are not erased by protocol success. This review does not approve the external peer's rendering, other OFS versions or any physical serial device.

The parent-provided final live log and scoped adapter/Clippy checks are retained in their original locations; this report does not substitute them for a complete current-tree quality or release gate. `source-hashes.json` binds the source reviewed here and was checked again at report freeze.
