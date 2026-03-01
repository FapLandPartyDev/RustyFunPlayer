# Independent stock NixOS review of 7b1f21b

The stock x86-64 package passed all 200 package checks. Three UID 1000 workflows independently passed. The combined VM test failed because Internal's halfway seek failed, and the Nix registry contains no successful result for the combined test.

| Installed workflow | Verdict | Timed SR6 replay |
| --- | --- | ---: |
| Indexed output range shortcuts through real mpv, Serial and TCP | PASS | 139,512 commands |
| Original indexed output import, native TCP and File recording | PASS | 23,574 commands |
| Two-way managed companion checkbox | PASS | No TCode fixture |
| Internal playlist shortcuts and manual script seek | FAIL at halfway seek | 205,206 emitted commands accepted |

The isolated Git export matched all 4,859 file identities and modes with one test-only filter change. The package contained 1,047 audited source files. The managed helper contained 42 audited source files, and the driver used 66 audited GUI fixtures. The installed ELF hash was `04a079dd5b8246b2ad8b33ab506025613dd6fa37a1013db7bf082d825b07307c`. I verified the installed package NAR registration, AGPL-3-or-later notice, .NET 10.0.15 binary and native helper DLL. [Package provenance](package.json) · [Exact exercise filter](scope.diff)

The independent SR6 replays used captured receive times and checked 368,292 commands across five streams. Indexed range traces verified the sibling TCP/0 range and the separately updated TCP/1 and Serial/0 values. Its largest interarrival was 63.7 ms. The migration capture retained a 13.786-second gap between the close and restart and a 42.8 ms maximum within the two sessions. Its separate File recorder produced exactly 0.55 then 0.35. Managed logs recorded mouse, keyboard, managed-clear and nullable property changes in order. [Raw profile and stream audit](partial-results.json)

During the failed Internal workflow, real Serial reached the requested replacement idle pair of L0 3200 and L1 3800. The next 18,233 packets held that pair. The receiver captured zero L0 packets of 4980–5020 after that assignment. The hover showed 10.000 seconds at the timeline midpoint while the fixture expected four seconds from an eight-second duration. The terminal frame shows the cursor at the right edge. These observations are consistent with a seek mapped against the previous 20-second duration and clamped after the new duration arrived. The stock GPUI timeline reads the delivered media duration, and the Internal clock receives script-derived duration asynchronously. The original 1.32.1 source sets duration on playlist item selection and does not subscribe to general script changes. The intended original behavior of a manual replacement needs a matched check. [Failure trace summary](internal-stock-failure.json)

The guest used software-QEMU fallback. During the failed case the guest logged a 1.020-second clocksource readout interval, and the Serial receiver logged a 4.227-second interarrival. Both the QEMU wrapper and actual process exited, and the driver closed all four ordinary-user sessions. The first collector mistook the failed output path echoed in the Nix error for successful registration. The corrected receipt checks the registry directly, and both the initial log and the verified correction are retained. [Verification receipt](collector-receipt-verified.json)

This review covers the exact installed revision and these fixtures. Physical devices, the later Internal script mode implementation, matched Windows visuals and other Linux integrations remain separate acceptance work.
