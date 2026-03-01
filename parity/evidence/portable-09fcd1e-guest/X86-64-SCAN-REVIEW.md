# Exact x86-64 scan timing audit

The Ubuntu 24.04.5 guest's scan workflow reconnected to Internal twice and drove exact bounded TCode. It failed the maintained timing assertion. The observed retry is 12.499 seconds from the painted disconnect witness to the MPV failure log. The configured interval is six seconds and the fixture's upper bound is nine seconds.

The same sealed 09fcd1e portable ELF passed the unmodified source scan fixture on native x86-64 at X602. The native host uses the recorded external Nix system loader and shared libraries. A second independent run used a small preload observer that recorded only libc AF_UNIX calls to the fixture's missing MPV socket and preserved their results and errno. It used the same packaged binary and UI fixture. Both X602 runs closed normally.

| Observed interval | Noble TCG | Native exact | Native exact with diagnostics |
| --- | ---: | ---: | ---: |
| First MPV failure log to first Internal Connected paint | 3.354 s | 2.605 s | 2.654 s |
| Painted Internal disconnect to next MPV failure log | 12.499 s | 6.444 s | 6.477 s |
| Painted disconnect to first retry IPC syscall | Unobserved | Unobserved | 5.966 s |
| Retry IPC syscall window | Unobserved | Unobserved | 0.500470 s |
| Last retry IPC return to application failure log | Unobserved | Unobserved | 0.009854 s |
| Retry failure log to second Internal Connected paint | 7.368 s | 0.051 s | 0.064 s |

The scanner waits for an observed Disconnected state before its configured timer. After the timer it again checks desktop state and source eligibility, then dispatches MPV connection work. The adapter resolves the executable on a Tokio blocking task before entering its 500 ms IPC timeout. The timeout error reaches the test only after an asynchronous desktop callback logs it. The subsequent Internal repaint is another observation. The review must keep these stage boundaries distinct.

The guest's recorded Serial stream around the discrepancy had 1,551 timestamped frames and a 10.486 ms median gap. The largest gap was 31.225 ms. This excludes a multi-second whole-guest pause in that window. A scheduler delay on one path, executable discovery latency, application callback latency and screenshot timing remain distinguishable possibilities. The existing guest captures lack AF_UNIX and scanner admission timestamps, so the native diagnostics do not settle the guest's root cause.

The byte reconstruction and SR6 replay passed all 22,482 guest TCode commands, including 3,409 exact L06799 samples. The guest timing failure remains an explicit failure. The native result establishes behavior on that host and loader configuration.
