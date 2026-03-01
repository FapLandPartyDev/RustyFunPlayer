# MPV owned-window fixture startup review

The original composed native run failed before the initial playhead seek could paint. The retained failure has 11,875 complete six-axis default frames, zero GUI-to-mpv relay data, and real mpv's own acknowledgement of the 2-second seek. The main panel showed MPV Connected and an empty timeline. The fixture started a single-connection relay before real mpv was ready and had not saved the relay's exception state.

A deterministic socket test showed that an early frontend connection makes the relay worker exit with ENOENT. The listener stays open after that exit. A second client completes connection and observer writes into its backlog while the later-started upstream never receives them. The unmodified fixture on exact ec3e6ca reproduced the first failure after a controlled upstream delay. The relay failed 2.866 seconds after launch before the mpv socket existed. Real mpv then opened its socket and acknowledged the seek, the main viewer again stayed Connected with an empty timeline, and Serial sent 2,350 default frames. Both screenshots have the same SHA-256, 7eaa867889743396488685fa4b1dc373bcc73da53b0eda9d7c7ac425d71e26ba.

Test-only commit d9f68cb1836688362812fe7181fc571c095abd50 waits for actual mpv media readiness before opening the frontend relay or starting the desktop. The successful attachment now requires an observed GUI IPC frame. The report preserves a relay error if observed.

| Case | ELF source | Fixture | Popup visits | Timed six-axis commands |
| --- | --- | --- | ---: | ---: |
| Exact native retry | ec3e6ca | original plus observation | 8 | 22,404 |
| Prior exact native control | 0360be6 | original plus observation | 8 | 22,188 |
| Real upstream delayed by six seconds | ec3e6ca | readiness fix plus observation | 8 | 22,740 |

All 24 visits verified the 20.000000 observer event, replacement labels, playhead movement, and consecutive exact 6199 or 6799 physical frames captured at or after the new GUI presentation. The actual mpv position can subsequently snap to its audio packet boundary. Four immediate reads during the delayed run had already settled to observed values between 19.809122 and 19.813580. The first proof script incorrectly required the immediate read to remain exactly 20.0. The corrected proof binds it to the exact observer history and retains the initial failed audit. The Python capture audit checked every newline-terminated six-axis frame against the raw PTY bytes.

The exact composed ELF SHA-256 is 0deb15390eb2318c1f8df117c55a162bc884b9dce38c7f33a780c12512443c92. The prior sealed ELF SHA-256 is 9220e1bcfeab4c0f6dbd7d90a2aca2f08d6afbb2a00e212a6f29c2accd43090b. Both ran on native x86-64 through the pinned Xvfb/Openbox and real mpv launcher. I used isolated X569 and its endpoints are released. Ruff 0.14.5 passed lint and format for the fixture. This review covers the tested native MPV and Serial lifecycle. Installed NixOS evidence, physical devices and final release approval require their own runs.

Files in the evidence archive include the preserved initial failure, the deterministic socket receipt, both unmodified fixture retests, the negative/positive forced startup controls, the trace audit and timed SR6 replays.
