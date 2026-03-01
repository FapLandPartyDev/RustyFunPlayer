# Installed NixOS Serial PolledUpdate review

**Scoped Serial PolledUpdate PASS. Focused guest aggregate FAIL on AB.**

The booted x86_64 NixOS guest ran the packaged GPUI app at `/run/current-system/sw/bin/multifunplayer`, through real mpv and a kernel pseudo-terminal, as `mfp-test` (UID 1000). The integration log records checks for the installed executable and the expected dialout membership. The serial subtest verified six axes, script-inverted/scaled output, playback-speed-adjusted intervals, and persisted values and mode after restart. QEMU used software acceleration. This evidence covers the local virtual serial workflow.

- Commit `f599c2ec780feb3c3c96ae45c3d926e4c47f4411`, tree `4d3c251cdc4b0af83a9ac4e33804266a1132ba14`.
- The frozen directory `.artifacts/serial-polled-nixos.URXTBe/source` passed its manifest check. The independent reviewer compared all 2,378 tracked entries against Git blob IDs and executable modes. The harness narrowed the test list in `nix/integration-test.nix` and waited for the AB popup to close in `tools/gui/smoke_media_navigation_x11.py`. All 942 filtered Nix package source files byte-matched the snapshot. Both focused test scripts and their common GUI and PTY helpers byte-matched the installed Nix smoke source.
- Guest derivation `iphr648jpccd6jy8w17krg0aqrbm0znx-vm-test-run-multifunplayer-native.drv` references the test driver, driver configuration, VM, NixOS system and system path leading to `pw264bk26jfl6b29sa96km7q686fiy8j-multifunplayer-0.1.0.drv`. The installed system-path executable symlinks to `562hkr96bfn19j0607myh6aqpqn23jgz-multifunplayer-0.1.0/bin/multifunplayer`.
- Installed wrapper SHA256 `e669cf352d2ce967a536ec7bd4b13f8107ce219c0a45e20fb63c460f8ec56354`. Wrapped ELF SHA256 `490a5e43f40b126c090a87064d450a37b7512b6a71dbdb02c54edd7de3dfb94b`. These hashes were measured from the store path traced to the guest system closure.
- The raw serial capture and JSONL agree byte for byte. There are 36 newline-terminated moves (432 bytes), six per axis, all `I5025`. JSONL SHA256 `d7dc6f195ef7cf93a9f3c96114b11f61a91c3ef2f4c12d243e9820cc4f65781a`, raw SHA256 `6e3f6e3f85ade91d63b8e5b8220b11d7f1b581e1efc3a35550bc13acc476cedc`.
- Independently replayed that exact JSONL using the archived verifier at natural capture timing. The installed npm package metadata matched the lockfile for Eroscripts SR6 emulator revision `15a0c58793ebecba599a2c2cd9e2a12166ce6353`. It accepted 36 serial commands and reached all six exact targets.

The AB smoke timed out while waiting for B selection to cause one return to A. The preserved GUI wire shows 69 `set_property time-pos 6.0000` requests by that point, including the initial Auto-skip request. AB JSONL SHA256 `b56c8e1b6e88d0f5a45b58f28d13719251b816282c33ece3e45c31f5134ecaea`. Its exit 1 caused the focused aggregate to fail. The Nix test still independently completed the Serial PolledUpdate subtest.
[Failure screenshot](ab-failure.png) · [AB wire trace](ab-failure-wire.jsonl) · [Serial wire trace](serial-wire.jsonl) · [Guest log](guest-serial-outcome.txt)

Original retained guest captures are under `/home/node/.nix-portable/nix/var/nix/builds/nix-1361255-1550027464/shared-xchg`. No guest was restarted or modified for this review.
