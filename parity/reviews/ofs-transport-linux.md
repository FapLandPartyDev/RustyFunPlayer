# Independent OFS transport review

Scoped verdict: **PASS after the independent read/write correction** for the native OFS transport checkpoint. OFS-to-serial playback, its GPUI interface, persistence/integration and complete workflow/native NixOS/release acceptance remain **FAIL / incomplete**.

Production was read only. No official peer, legacy environment or VM was restarted. Private experiments, frozen source hashes and test results are retained here. No commit or subagent was made.

## Review and correction

The initial transport awaited delivery into a bounded 32-event channel inside its single socket select loop. If the consumer paused while a project emitted more than 32 events, this also prevented outgoing playback controls from being processed. The 5-second timeout around socket writes did not cover that blocked event admission. Original MFP uses independent read and write tasks, so this was a relevant transport/workflow defect.

The parent corrected it by splitting the socket and running read and write futures independently under session cancellation. A full event channel now backpressures the event reader without blocking controls. Shutdown cancels both futures and bounds the final close attempt.

A standalone test executable built from RustyFunPlayer's transport source exercised a real loopback WebSocket peer sending 40 events while the consumer deliberately did not drain. A queued pause write completed within the 500 ms observation window before event draining. After draining all 40 events, the peer observed the exact command, and graceful session shutdown completed within one second. `backpressure-probe-graceful.log` records success. The parent also added a deterministic in-tree regression. The scratch build reached the transport source after the parent's fix landed, so there is no claimed pre-fix runtime reproduction; the original failure finding is from source control-flow review. The first private mock closed TCP without a close frame and correctly caused a protocol error; that harness issue is preserved separately.

Independent execution of the in-tree OFS tests passed all four cases, including the backpressure regression. This run used mock peers and did not restart the published OFS application. It is recorded in `adapter-tests.log`.

## Protocol and lifetime assessment

The default endpoint is `ws://127.0.0.1:8080/ofs`; bare host/port edits acquire `/ofs`, while explicit WebSocket paths and queries are preserved for reverse proxies. Incoming envelopes preserve event order. Media reset/path, playback state, duration/time, speed, script updates and removals are decoded into typed events. Blank media paths become reset; script names gain the case-insensitive funscript suffix where needed. Script object contents are retained for the existing funscript reader rather than interpreted as a new motion format. Actual GUI integration, axis/name matching, script origin and ForceSeek application still belong to the next layer.

Play, seek and speed controls use the original command names, object-shaped data and four-decimal numeric wire representation. Admission is synchronous FIFO; successful replies mean the frame was sent, not that OFS acknowledges commands. Handshake and writes have five-second deadlines. Explicit shutdown waits for the worker and bounds the close attempt; Drop requests cancellation. WebSocket/protocol failures remain errors. Event capacity is bounded and only the event reader backpressures; the transport must still be consumed by the application. This is not an assertion that a permanently stalled consumer can continue receiving unlimited events.

No further demonstrated blocker was found in the inspected corrected transport source. Exhaustive malformed JSON.NET coercions, all TLS/reverse-proxy environments and every I/O failure sequence were not established by this checkpoint.

## Native published peer evidence

The parent's final corrected transport run against the published, unchanged OFS 3.2.0 Linux AppImage passed its native test (`ofs-live-duplex.log`). It observed the generated 30-second video's path/duration and the matching two-point script through the real WebSocket API, decoded the script through the existing reader, and observed play, seek, speed and pause changes. The test checks actual state events after sending controls, rather than treating a successful socket write as playback success. The seek/duration observations use their documented video/time windows; this is not an exact frame-timing proof.

The retained AppImage is 16,360,640 bytes with SHA-256 `60dcbe4b46c4c7353eee39c368469a6d367728bc44463a9f24d18128f5899843`, matching the researched release artifact. Parent-provided native logs show the original process opening the generated mpeg4 fixture and accepting/closing the WebSocket client. They also contain a software-rendering `OpenGL error INVALID_VALUE`; therefore this evidence proves native API/script/control interoperability, not flawless OFS graphics. No Rust GPUI or serial playback acceptance follows from it.

The parent signalled final split-source tests, Clippy and published-peer rerun were complete. Those logs are copied here. Dependency license/source checks are separate parent work and are not approved by this transport review. Source hashes were unchanged between the private corrected probe/test run and this final freeze.
