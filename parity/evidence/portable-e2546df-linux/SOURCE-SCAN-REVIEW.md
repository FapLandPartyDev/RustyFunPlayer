# Exact portable e2546df source scanner review

The same sealed x86-64 ELF from the native accessibility review ran the **unaltered** packaged `smoke_source_scan_order_x11.py`. The test keeps the original bounds of 0–4.2 s for fallback and 5.75–9 s for rescan. It uses a synthetic Internal playlist and a PTY-backed Serial output. The independent SR6 replay consumed both original wire captures.

| Run | MPV failure to painted Internal | SR6 commands checked | Terminal result |
| --- | ---: | ---: | --- |
| X637 | 3.164 s | 19,476 | Timed out waiting for painted manual Internal disconnect |
| X638 | 3.171 s | 19,218 | Timed out waiting for painted manual Internal disconnect |

Both runs reached an Internal playback owner, emitted the exact L0 `6799` witness and drew the correct Stop button at the fixture’s click point `(25, 97)`. The subsequent screenshot still shows Internal connected. Each app log contains only the initial MPV failure. The retry timing assertions stayed untested in both runs.

The private Noble runner provided Openbox but omitted the pinned `mpv` bin directory from its sanitized `PATH`. Both logs therefore report missing mpv executable. This explains the observed initial failure branch. The reason the displayed Internal connection did not stop after the pointer event remains undetermined. The earlier emulated guest timing failures also remain intact.

X637 and X638 outputs have separate logs, screenshots and input checks. The next narrowly scoped replay can use the pinned `mpv` directory and the same unchanged fixture. It is staged separately, with the earlier wrappers retained and no timing threshold modifications.
