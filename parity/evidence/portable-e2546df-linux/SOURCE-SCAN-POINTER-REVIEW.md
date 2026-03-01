# Native source scanner pointer A/B

**Both exact portable ELFs passed the scanner timing bounds once the test witnessed the pointer gesture.** The `e2546df` ELF SHA-256 is `fa2a808104ff741d819a98f6e9fda9420d18d60978d7b2a5b3d53206e682792f`. The signed `09fcd1e` control ELF SHA-256 is `8d5f825964bb551c36699240c06a0ca038c72df64b897a503ef3d154703fc92a`. Its original detached seal and archive SHA passed. Both tests used the same `e2546df` packaged smoke file, native x86-64, identical Noble library mounts and pinned `mpv` and Openbox, fresh private X11 displays, synthetic Internal playlist and a PTY-backed Serial output.

| Run | ELF | MPV failure to first Internal paint | Disconnect paint to retry MPV failure | Retry failure to Internal paint | Result |
| --- | --- | ---: | ---: | ---: | --- |
| X639 | `e2546df` | 2.623 s | Unobserved | Unobserved | Unpaced stop gesture failed to produce disconnect paint |
| X643 | `e2546df` | Unobserved | Unobserved | Unobserved | X11 setup timed out before discovering the app window |
| X644 | Signed `09fcd1e` | 2.615 s | 6.494 s | 47 ms | Pointer-witnessed PASS |
| X645 | `e2546df` | 2.587 s | 6.494 s | 43 ms | Pointer-witnessed PASS |

For both passing runs, the existing native button painted its hovered state. The X server then showed its left button mask set and cleared at the exact original click point `(25, 97)`. The disconnected state painted while the pointer stayed at that point, 63 ms after the signed control’s observed release and 40 ms after the candidate’s observed release. The wrapper let the original scanner fixture perform its normal post-click move and capture. Both apps retried the intended missing IPC socket and reconnected to Internal. The per-case fixture was unchanged, including its `<4.2 s` fallback and `5.75–9 s` rescan limits. The only overlay change was to observe and pace the one manual click. Independent SR6 replay passed 6,126 commands from X644 and 6,084 from X645. It also passed 19,740 commands from the failed X639 test before the missing disconnect witness.

The unpaced X637, X638 and X639 failures remain in separate receipts. These runs give no confirmed cause for the earlier missed gestures. They also give no new result for the previously failed timing tests in the emulated guest. This result covers the exact x86-64 portable app’s source scanner with a witnessed native pointer action, and wire capture plus independent SR6 replay are retained separately.
