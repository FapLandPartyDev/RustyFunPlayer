# Independent indexed Serial desktop review

**Scoped PASS** for the native Linux indexed Serial workflow on executable SHA-256 `399162fac39961cb85b1ec0e3baa7f541a4fe506f2006c8f3b2ca4d15f79a2da`. The review verified the candidate digest and matched all five changed application sources to the frozen build receipt. It ran the original candidate through Xvfb and Openbox at 96 DPI, with actual mpv IPC and two independently opened kernel PTY masters. The native launcher and runtime dependencies came from the local Nix store. [Build provenance](provenance/exact.sha256) · [Source hashes](provenance/reviewed-source.sha256)

## Concurrent output and persistence

Both targets were Polled. Serial/0 mapped L0 into 30–70% and added 17 ms. Serial/1 mapped into 40–60% and added 51 ms. At 2× playback speed, repeated exact seeks to 12 and 22 seconds produced Serial/0 codes 3800 and 6199 with interval 5017, and Serial/1 codes 4400 and 5599 with interval 5051. Both continued while the other tab was selected. Each port produced six exact settled targets in the pinned independent SR6 emulator. [Native log](pins.log) · [Serial/0 replay](index0-sr6.log) · [Serial/1 replay](index1-sr6.log) · [Both connected](pins/dual-connected-selected-1.png)

Removing the connected Serial/0 closed its kernel slave with no partial line. Serial/1 remained connected and reached its next exact target while Serial/0 stayed silent. The Add menu reused index 0 with blank port, unchecked pins and default Fixed mode. The tester entered the native PTY path and enabled Preserve DTR/RTS in the GPUI controls. The new Fixed Serial/0 wrote multi-axis frames while Serial/1 continued Polled. Normal close and restart restored selected index 1, its exact path, ranges and interval, and the next mpv seek drove the saved device. Both ports reached two observed EOFs across removal and normal shutdown. [Raw evidence and counts](pins/receipt.json) · [Retained target](pins/surviving-index-1.png) · [Fresh index 0](pins/fresh-serial-fields.png) · [Saved profile](pins/restart-saved-settings.json) · [Restart](pins/restarted-polled-second.png)

The maintained old-format single-target fixture passed on the same executable. It changed Fixed to Polled in the native update popover, entered the interval stretch, restarted, and repeated exact six-axis playback. [Legacy profile regression](legacy-single-polled.log) · [Legacy SR6 replay](legacy-single-polled/sr6.log)

## Input retirement and compact tab strip

Both real PTYs admitted different held TCode shortcuts. Independent native speed actions verified admission of both input streams before removal. Serial/0 reached EOF about 0.103 s after the first hold started. Serial/1 toggled real mpv at about 1.536 s. Serial/0's pending 2.2 s hold never acted during the 2.560 s observation. [Input receipt](supplemental/receipt.json) · [Serial/0 SR6 replay](supplemental/index0/sr6.log) · [Serial/1 SR6 replay](supplemental/index1/sr6.log)

The 600 px-wide layout retained Add and Common Settings while eight Serial tabs overflowed. Ordinary mouse-wheel down exposed selected index 7 and its close button, and the Add menu still opened. The Linux scroll direction follows the platform convention. The original WPF handler maps positive wheel delta toward later tabs. [Compact header evidence](supplemental/overflow-add-still-works.png)

The first exploratory run misidentified the initial Polled destination as the starting script knot. The second sampled a PTY configuration without a painted Preserve DTR/RTS selection. Their logs and traces are retained as diagnostics. The passing run waits for the checked control to paint before opening the PTY. [Initial fixture](first.log) · [Intermediate fixture](knots.log)

Installed NixOS on this revision, matched Windows runtime visuals, restoring an existing Windows multi-port profile and physical serial devices remain outside this scoped acceptance. An app close while a different target is actively draining was not independently fault-injected here.
