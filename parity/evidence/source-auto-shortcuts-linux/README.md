# Native media source Auto-connect shortcuts

The original typed Set and Toggle actions now update the Auto-connect preference independently for each supported source. Shortcut actions and toolbar clicks share the same setting. Plex also joins the native scanner after its account, endpoint and credential are available.

The maintained workflow used the unchanged Linux OpenFunscripter 3.2.0 AppImage and a kernel serial PTY. Set attached, disarming preserved the live session, and Toggle reattached after a manual disconnect and an idle scan. Seeks to 10 and 20 seconds produced exact L0 codes 3200 and 6799. A new process restored the saved OFS connection and curve. Real mpv passed its existing automatic attachment and launch test. The Plex fixture exercised read-only playback, advertised remote controls, secret storage and automatic restart.

Independent native testing additionally demonstrated source isolation, Plex credential and account gating, no connection attempt to a hidden MPV listener, and transfer of motion ownership to Internal after Plex disconnected. The independent SR6 emulator accepted 21,558 exact timed commands from the maintained runs and 10,440 from the independent run. Rust workspace tests reported 314 passing and 16 opt-in tests skipped. Strict Clippy and Ruff passed.

Matched Windows captures of these shortcut rows, installed NixOS testing of this revision and real Plex service validation remain open. [Independent review](INDEPENDENT.md) · [Independent raw evidence](independent.tar.gz) · [Maintained validation](validation.tar.gz)
