# Independent NixOS package and execution audit

| Scope | Result |
| --- | --- |
| Packaged input identity versus commit ab7c7f3 | **PASS** — 877/877 expected files match |
| Native x86_64 Linux package in booted NixOS | **PASS for observed launch/OFS scope** |
| OFS→script→guest PTY, exact seeks, pause/play, persistence and OFS/script restoration | **PASS for the executed scenario** |
| Independent pinned Eroscripts SR6 replay of actual guest capture | **PASS** — 56154 commands, six exact final targets |
| Complete current mpv native integration regression | **FAIL / incomplete** —1800s global timeout; partial evidence retained |
| Original matched visual parity / complete NixOS feature scope / release | **Not passed; remains incomplete** |

Production-read-only audit. Parent owned and executed the guests/peer. I independently inspected their frozen package, source/driver definitions, logs, recovered/copied outputs and wire consistency, then executed the external emulator replay. I did not touch live processes, sockets, guests or the original peer. Only this task's evidence files were written.

## Package identity and provenance

All 877 files from the derivation source`/nix/store/4qwmhp0b9wdz1fqpyrldbhr36651jnnx-source` match Git commit`ab7c7f3aa1ecf02a85621a82e2444087eb3a431d` byte for byte, using Git blob identity. There are no unexpected, missing or different package inputs. This includes Cargo manifests/lock/toolchain, all packaged Rust sources, vendor patches, fixtures, assets and notices. `package-source-identity.json` records each file's Git blob and SHA256. Frozen flake, lock, package/module and mpv integration definition also match that commit. The OFS UI test driver has later screenshot-readiness fixes; these are separate from the unchanged application package. Subsequent working-tree plugin changes are not covered by this built package.

Derivation`/nix/store/l26bfz7firx06hxlpl9w3falxjh3vpcq-multifunplayer-0.1.0.drv` builds release package`/nix/store/k91f9k6yr65czjmin4qlbjl9ja40blw7-multifunplayer-0.1.0`:

- Installed wrapper SHA256:`e54141ea0701f00bdbda5cf5418007d6ed3a6b21e1b15f3e53654b690f32f389`.
- Actual x86_64 ELF SHA256:`d6c94292e59c82efcf0bc525655a93f773293beb78eadd0297b15ee660352481`.
- Installed MIT notice SHA256:`71ef15a2d04a1acef500bdb5a623b1c93280092d8bc92d519c82cb69e938b408`.

`package-binary-identity.json` and `derivation-and-harness.json` bind these facts. Notice presence is checked; this is not an independent full dependency-license/release audit.

## Host and guest boundaries

Host PRoot runs Nix orchestration. QEMU boots genuine NixOS guests with Linux 6.18.63, a normal multi-user system, the module-installed package and its Nix runtime closure. Rust GPUI, guest Xvfb/Openbox and serial kernel PTY execute inside NixOS; the mpv regression starts mpv inside its guest too. No Wine is involved. Host KVM was unavailable, so QEMU used CPU emulation; this is an actual Linux guest rather than a claim based on running a Nix shell on Debian.

The unchanged original OFS 3.2.0 Linux peer runs on the host with its required legacy native libraries, reached from the guest through NAT`10.0.2.2:44901`. Its AppImage SHA256`60dcbe4b46c4c7353eee39c368469a6d367728bc44463a9f24d18128f5899843` and actual extracted executable SHA256`54b21d78004d3f19ab639eef297f0ebf3cadaca5c0dee66a2afcd9125986da93` independently match retained original-peer evidence. This does not claim the OFS peer itself runs inside NixOS.

Both UI tests launch through the guest test driver's root backdoor shell. The mpv integration separately checks mfp-test belongs to dialout and unrelated does not; it then launches the GUI as root. The executed GUI/PTY evidence therefore does not establish ordinary-user device permissions or physical USB reliability. These limits must remain explicit.

## Completed OFS scenario

The final visible-root test output is`/nix/store/cc4kg08fg22dirbnxyq13i0q67sy19dm-vm-test-run-multifunplayer-ofs-native`, finishing successfully in 396.11s. It ran the packaged `/run/current-system/sw/bin/multifunplayer` in the booted guest and used the real host peer. The executed driver and test definitions are preserved under`harness/`; final copied guest output is under`ofs-native/`; final test and peer logs are under`logs/`.

The driver asserts source membership/selected styling and keyboard navigation; shared scan settings edits; segmented endpoint edits with Home retaining OFS; Force seek; actual peer connection and loaded project curve; guest PTY connection; exact settled L03200 at 10s and L06799 at 20s; play/pause; disconnect; saved Force seek/Auto-connect/endpoint/source/scan settings; normal exit and PTY EOF; restart with OFS Auto-connect and loaded project script; and restarted normal shutdown. The final restart checks restore the OFS connection and script; it does not independently assert a new serial playback session after restart.

I independently checked:

- 9359 JSONL packets concatenate byte for byte to the captured raw serial stream.
- 56154 syntactically valid four-digit TCode commands cover L0,L1,L2,R0,R1,R2. Exact L03200 appears 2921 times and L06799 appears 5803 times.
- Saved scan settings are exactly 2600ms/5100ms; OFS endpoint is exactly`ws://10.0.2.2:44901/ofs`; visible, Force seek and Auto-connect are true.
- The capture spans 107.599485955s. Independent replay used its original timestamps through the pinned external`@eroscripts/osr-emu` implementation at commit`15a0c58793ebecba599a2c2cd9e2a12166ce6353`, with the existing verifier unchanged. Every command stayed within configured motion range; six final emulator targets match exactly. Exit 0 and`independent-emulator.log` report **PASS 56154 commands**.

Raw JSONL SHA256:`c92a4a33d4c40cd8d9624b01652cdd539cac9e089d66645e15a3f4e0f024f185`. `ofs-execution-summary.json` records artifact hashes and exact counts. This is replay acceptance for actual guest wire, not physical-device or real-time-latency acceptance.

## Historical failed attempts and incomplete mpv regression

The first OFS guest attempt rejected a dialog screenshot predicate that sampled rendered label content. The next attempt failed GetImage/BadMatch after growing a window partly outside the X root. Both are retained in logs. The successful attempt only changed test capture readiness: blank dialog corner, fully visible mapped resize, larger root, and port editing before host-dependent width changes. It used the same frozen application package. Failed runs are not rewritten as passes; the final executed scenario is the passing replacement.

The complete flake mpv integration started successfully but hit its 1800s global deadline and terminated with exit 143. Its final Bad file descriptor is from timeout cleanup. There is no successful complete smoke result and no complete serial wire to emulator-replay, so this check remains **FAIL/incomplete**.

Parent recovered partial artifacts read-only from a copy of the stopped guest under`.artifacts/recovery-tools/ofs-mpv-timeout-readonly/mfp-gui-smoke`. I inspected its native screenshots, recorded observations and corresponding driver source. Those preserve actual startup, endpoint/connection, script/seek/chapter/axis UI, serial range/PTY progress, 2072 speed-freeze observations all at code 3411, observed home target 5000, and held-stepper release. They demonstrate useful partial execution, not completion of all assertions or later scenarios. `mpv-timeout-partial.json` hashes every recovered artifact.

Timing must not be overstated: home metadata records 45.253s wall time to observed home, with test-requested 0.5s delay and 0.5s duration. This heavily emulated guest run does not establish real-time home or playback timing parity. Remaining mpv scenarios and complete wire/lifecycle acceptance still require a completed test. Prior passing non-NixOS tests are not substituted for this failed current check.

## Remaining gates

This audit grants a narrowly scoped native NixOS OFS→script→PTY scenario and package identity pass. Complete mpv regression, ordinary-user I/O evidence, final-version feature coverage, other platform paths, plugin execution/views, original matched OFS/common-dialog visual states and release review remain open. The existing closest-original UI review's modal width/title/numeric-style differences are not closed by this execution audit. Full release remains **FAIL/incomplete**.
