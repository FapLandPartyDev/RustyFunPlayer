# Installed NixOS compact Serial

All three runtime workflows passed for `ba6ecc961d794c4b8f4942fcace4d4bea33b2fdb` on stock x86-64 NixOS, running the installed executable as UID 1000. Independent review reproduced the input hashes for 1,042 package inputs and 57 native GUI fixtures. The package passed all 198 checks. Its ELF SHA-256 is `e818ebd1d186f25e67576accdb8d1bde6735904b553a645d83beaa118831b511`. [Independent report and verified archive](review.tar.gz)

| Guest workflow | Timed TCode commands accepted |
| --- | ---: |
| Real mpv, GUI controls and Fixed Serial | 702,534 |
| Two indexed targets, Fixed | 52,650 |
| Two indexed targets, Polled | 36 |
| Legacy single-target profile, Polled | 30 |

The peer reached the exact last value on all six axes in every stream. The restart retained ranges and timing. The independent reviewer recorded the motion limits, exact marker seeks, zero-speed hold, home target, and clean removal while the second port continued delivering. The observed home latency under virtualized load remains unapproved. The legacy trace used the original timestamps and an evidence-only change to the emulator's minimum sample count.

The first build exhausted scratch space before boot. The next run used a larger scratch volume, completed all three guest cases and shut down QEMU and the filesystem helpers. The outer Nix process then failed to open its SQLite database when registering the guest result. The package remained registered. All 82 guest artifacts matched the saved output byte for byte. The unregistered result NAR was 21,841,424 bytes with SHA-256 `2eb8aa00b88520bb2c802a2ae6c2ae29af478896fbf3a625541e383369d4c184`.

Paired Windows views, physical hardware, approved playback latency, installed testing of newer changes, and release acceptance remain open. [Checksums](SHA256SUMS)
