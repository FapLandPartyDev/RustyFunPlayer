# Installed NixOS media source lifecycle

The independent review bound the booted NixOS tests to the same `ff3259e` application package and all 951 application inputs. The executable SHA-256 was `0bb60c4e` (prefix). Tests ran as UID 1000 with selective serial-group membership and a kernel PTY. [Independent binding and retest](retest/independent-review.json)

- VLC 3.0.24 played real media through adjacent script selection and Serial, then authenticated on restart using its saved Secret Service entry. The retest confirmed Auto-connect was visibly disabled before disconnecting to edit the endpoint. The second endpoint did not inherit the original credential. Returning to the original endpoint restored the masked credential and authenticated. The independent SR6 emulator accepted 23,388 commands. [Auto-connect disabled](retest/vlc-auto-connect-disabled.png) · [Restored endpoint](retest/vlc-endpoint-round-trip.png)
- The Whirligig protocol fixture matched a Windows media path to a Linux repository, drove exact Serial targets, and cleared and restored the media. On restart the app opened a fresh socket using the saved endpoint and Auto-connect setting, then closed every socket on exit. The peer received zero bytes. The independent SR6 emulator accepted 33,498 commands. [Restart counters](retest/restored-peer.json) · [Restored endpoint](retest/restored.png)
- Zoom Player passed its Windows-path TCP fixture in the original guest run. The independent SR6 emulator accepted 17,394 commands. [Initial scoped results](initial/independent-review.json)

The initial VLC and Whirligig guest checks failed and remain in the record. The retest used the same executable and stronger fixture synchronization. The Whirligig peer accepted two sockets before restart because the first process reconnected after Auto-connect was enabled. The initial test's fixed socket count would reject that sequence. [Initial failure record](initial/independent-review.json)

Actual Zoom Player and Whirligig peers, matched Windows states, physical serial hardware and full release acceptance remain open.
