# Native UDP FixedUpdate

The independent review passed the manual fixed-update workflow. In the native Linux GPUI window, the test added UDP, typed `localhost` and a new port, connected to an IPv4 kernel socket, and loaded a script while real mpv played. The stroke reached exact `L0=3200` and `L0=6799`. Disabling R1 removed it from subsequent datagrams. Disconnect joined the sender and stopped output. The application saved the selected tab, endpoint, range settings and the disabled axis.

The final reviewed run had 427 complete datagrams and 2,556 TCode commands. All six axes appeared before R1 was disabled. The independent EroScripts SR6 emulator accepted the trace and verified six final targets. The trace SHA-256 is `6db0d6ab2a2ed7c88cceec460374283fbf4a1f6b102e31ce3072b2763f1e7bce`.

Native adapter tests verified fresh motion synchronization, exact output ranges, complete packet boundaries, fragmented gestures, rejection of packets from other senders, recovery after the peer disappears, and cleanup. An unsent datagram retains the prior acknowledged values and the next tick samples motion again. The button-edge regression covers one descriptor shared across serial and UDP and recovery when a connection changes generation. Native serial regressions passed with real mpv and the original OFS peer, including exact C# callbacks, retained motion limits, and the stored shortcut across restart. The OFS replay verified 16,278 TCode commands with the independent emulator.

An earlier run typed `localhost` and remained connected without receiving packets because its installed test binary selected the first IPv6 address. The reviewed build prefers IPv4 for ambiguous names and keeps explicit IPv6 support. The smoke test exercises the hostname entry using an IPv4-only peer. Resolver calls on the operating system can still delay process exit if they stall.

UDP PolledUpdate, autoconnect, multiple targets of each kind, final-version timing defaults, explicit IPv6 and broadcast with real devices, matched Windows visuals, and installed NixOS UDP remain open.
