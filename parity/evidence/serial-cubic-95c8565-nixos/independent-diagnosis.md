# Installed 95c8565 Serial PolledUpdate clock diagnosis

The focused NixOS guest failed both real-mpv Serial TCode v0.4 and v0.3 fallback. Each run contains complete monotonic source observations for every expected interval, no explicit seek and no playback reversal. Its wire JSONL matches the binary capture.

- **v0.4** omitted the moves for [2,4) and [6,8). The [10,12) move was read from the PTY 174.8 ms after mpv's raw observation first reached 12, with latest raw position 12.153270. The intervening [4,6) and [8,10) moves were captured within 16.7 ms and 42.9 ms of their observed starts.
- **v0.3 fallback** omitted the moves for [6,8) and [10,12). The [4,6) move was captured 2.012 seconds after its raw end, with latest raw position 8.058396. The [8,10) command followed only 3.723 ms later.
- The proxy logs reception of raw mpv observations, while the serial fixture logs its PTY reads. Those logs do not timestamp GUI admission, playback publication, or the actual writer system call. A late captured frame does not reveal which of those stages was late.

## Confirmed mechanism

At 95c8565, the motion owner identifies a seek when a source timestamp differs by more than one second from the interpolated internal clock. This classification can also arise from ordinary source progress after a scheduling gap. The polled publisher then withdraws the pending slot, keeps the same segment identity, and declines to publish it again. Later raw observations inside that segment cannot recover the move.

A local X198 run used the exact installed Nix package `yd77cgn3nqf4vnjgbjqyd8cgi9yskx96-multifunplayer-0.1.0` with a synthetic ordered mpv peer and a real PTY. It held only the serial worker's read after startup. The app admitted the [4,6) move at raw 4.10. The worker remained held for 1.44 seconds. In the control, release delivered `L03200I2000`. The treatment first delivered ordinary raw progress to 4.15. The GUI showed the estimate reset to that same segment. On release, that move was absent. Both runs still delivered the next [6,8) move `L05000I2000`.

This isolates a real dropout mechanism in the installed binary. It does not identify the stage behind every installed guest failure. Both the source proxy and the PTY capture thread can get delayed under load.

## Changes and verification

Preserve undelivered intervals across smooth raw source progress, even when the estimated clock calls it a seek. A backend's explicit seek marker and a genuine discontinuity in the raw stream can still invalidate an interval. Determine unflagged discontinuities from adjacent source observations and producer timestamps, with playback rate and pause considered, rather than from GUI callback timing alone. Drop pending intervals when actual forwarded observations leave their bounds.

The local control and drift-repair treatment should both deliver the pending current move. Keep the separate paused unflagged [10,20) seek from 12 to 16 test, where the obsolete move should stay silent. Keep cross-segment expiration and source replacement tests.

Record monotonic timings at raw receive, GUI admission, motion service/publish/invalidate, first serial write, and PTY read. Use an observation ID, source generation and published axis segment ID to align records. The foreground currently forwards every streaming position through GPUI and notifies it again through the motion snapshot. If it proves the dominant delay, schedule the motion observation path independently of the GUI while retaining ordered path/resource barriers and fencing old source generations. Leave UI and plugin semantics covered by separate workflow checks. An independent targeted test should pause only GPUI while source/worker remain active. It should establish progress for an in-window segment and absence of replay past its observed end.

Installed NixOS follow-up must require the full six-frame ordered sequence and valid captured intervals for both v0.4 and v0.3, plus safety against deliberately expired motion under a stalled writer. Avoid counting only distinct targets or letting the test wait until a long timeout after source EOF.

No production files were modified and no VM was started for this diagnosis. The two local runs are a controlled synthetic protocol witness, distinct from the paired guest real-mpv traces.
