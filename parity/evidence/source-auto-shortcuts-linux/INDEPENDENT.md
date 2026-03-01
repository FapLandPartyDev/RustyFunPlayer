# Independent native source Auto-connect shortcut review

**Scoped pass** for GPUI ELF `38a2e00756b8746a0e852c8cfefba3c1dcd8a13a5e19ec21886cd46f041448e0`, launcher `ec0a426f7dbcc4f02f0f96f7325397ed5aa2bda4c6be806324fbc3b1bde7c753`, base `86b259d`. All seven scoped source hashes and both runtime hashes matched. The native catalog unit test verifies the original Boolean Set label and absence of a Boolean editor for Toggle. This review only wrote scratch files.

## Public scope and actual native routing

Original public `MediaSource/AbstractMediaSource.cs:149–166` defines a persistent per-source AutoConnectEnabled preference, Boolean Set, and no-argument Toggle. `UI/Controls/ViewModels/MediaSourceViewModel.cs:161–196` only scans visible source entries when it has no current source. It keeps existing connections while preference flags change. `MediaSource/ViewModels/PlexMediaSource.cs:49–103` requires a valid endpoint, credential and selected Plex client before starting. The native draft uses its existing credential/account readiness check and a separate per-source settings flag. The native Web adapter is event-driven and remains outside automatic-scanning registration. ZoomPlayer already exists in the port's source catalog outside the public 1.32.1 source list.

## Separate native Plex and Internal workflow

The independent X450 run used a private Secret Service session, a private loopback Plex HTTP peer, a real Linux kernel Serial PTY and an owned hidden MPV Unix listener. It used no OFS process or OFS endpoint. Evidence includes exact events, private peer path/timing logs and native input fixtures.

- Native Serial Set armed Plex and painted its toolbar state. With no credential it attempted zero HTTP routes. A synthetic key alone still caused no automatic session request. A real UI refresh asked for the account with the authenticated header. After selecting that account, the scanner attached and fixed Serial reached L0=3200.
- While Plex was connected, a visible Internal source and hidden MPV were armed through their own registered actions. Neither preempted Plex. The HTTP peer raised media position and Serial reached the distinct Plex high value 6799. The hidden MPV listener received no connection.
- Native Set false disarmed Plex while its live session remained attached. A separate Plex Disconnect allowed the already armed visible Internal source to acquire ownership without changing the selected Plex tab. The Internal script produced unique L0=4400.
- Toggling Internal off, then disconnecting it, left both visible sources idle across repeated scans. The hidden MPV still never connected. Plex Toggle reattached only Plex and restored the high motion target. On cold reopen Plex attached from the vault and produced fresh L0=3200 following a loopback position update.
- Exact distinct settings persisted across both normal exits. Plex kept visible, Auto-connect true, account 1 and a stored credential marker. Internal kept visible and Auto-connect false. MPV remained hidden with its armed flag true and Auto-start false. The actual credential was absent from the native JSON. All HTTP requests were validated for the correct token header and absence of the token from request URLs.

The pinned EroScripts SR6 emulator accepted all 10,440 Serial commands from the independently captured timed wire and reached exact six-axis final targets. See `sr6.log`.

My separate receipts show unchanged OFS with native Auto-connect gestures and exact Serial seeks, retained mpv behavior, and Plex capability/account tests. The independent runtime checks here cover Plex, Internal and hidden MPV. Installed NixOS, paired Windows visual acceptance and further adapter workflows are outside this scope.
