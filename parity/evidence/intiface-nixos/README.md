# Installed NixOS Intiface results

The booted NixOS guest ran `34d6a23ad2b8f358f3a20c04b386bf2131c0849a` as UID 1000. The independent reviewers matched the installed ELF, tested real mpv and the unmodified Intiface Engine 5.0.4, and checked the captured device protocol. The controlled WebSocket devices supply the last hardware hop.

- **Mapping and FixedUpdate passed.** The desktop created an L0 Linear mapping to actuator 0. A fresh GPUI seek reached real mpv and generated the expected device command. The mapping survived restart. The independent SR6 emulator accepted all 17 installed TCode commands. [Review](mapping/independent-review.json) · [Wire](mapping/hardware.jsonl)
- **Persistent rotation passed.** The native engine sent both rotation directions with valid checksums, plus separate zero scalar and rotation commands during cleanup. The 22 captured packets also establish restoration of the saved mapping. [Review](persistent/independent-review.json) · [Wire](persistent/hardware.jsonl)
- **PolledUpdate passed.** The native device acknowledged Disable before a fresh seek. Re-enable left the peer quiet until the next seek, which produced exactly 679/5,000 ms. After restart, a fresh seek produced exactly 679/15,000 ms. Both normal closes sent Stop. The independent SR6 replay accepted all four packets with the original timing. [Review](polled-passed/independent-review.json) · [Wire](polled-passed/buttplug-wire.jsonl)

The earlier focused attempt verified Disable and a fresh seek without motion. It timed out before clicking Re-enable. Earlier attempts left the disable boundary unresolved. [Guest failure](polled/guest-failure.txt) · [Early Intiface wire](polled/buttplug-wire.jsonl) · [Desktop capture](polled/last.png)

Physical hardware and matched visual review remain open. The native Intiface TCode handler can acknowledge a stop while an existing linear ramp finishes.
