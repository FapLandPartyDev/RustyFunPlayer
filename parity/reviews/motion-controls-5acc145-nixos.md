# Independent historical NixOS motion-controls receipt review

Scoped verdict: **PASS** for the historical native motion-controls platform receipt at commit `5acc145a79de1898e9cdaf9377c3475c1a12265e`. This does not approve later source, full playback/UI parity, complete repositories, plugins, physical devices or release.

This was a read-only production review of the receipt committed at HEAD `7b2d645`. No VM, second emulator replay, source edits or commits were started. Private verification results are retained in this directory.

## Identity and integrity

All ten entries in the committed SHA256SUMS match. The package derivation `f1wsnh49kf16yksd6j665nbd2mz7ipp1-multifunplayer-0.1.0.drv` names source `/nix/store/qrfqs14dpbh1gwa3zds32bcjqa9srnlq-source` and output `/nix/store/1fkw8q32jhy954s9dahlw0137hz32hbs-multifunplayer-0.1.0`. Every one of the 864 included source files matches the bytes and executable mode of Git `5acc145`; none is absent from that commit. This comparison used the immutable build source against a fresh Git archive, rather than trusting the receipt's revision string.

The installed unwrapped ELF is 61,459,360 bytes, SHA-256 `1e8b8d10f2c9929908387f9bd75a496e0ae740c7207ad05eba4f84b72a04ca91`, matching binary.sha256. The built NixOS system path's `bin/multifunplayer` symlink names this package. All three immutable GUI driver source files match `5acc145` byte for byte. The test script in that commit installs this package through the NixOS module and exercises `/run/current-system/sw/bin/multifunplayer`.

The runtime derivation names registered output `/nix/store/6cnsalz2n74iqqa4bxsrjzkbj6lywayq-vm-test-run-multifunplayer-native`. Independent `nix path-info --json` confirms registration and the expected deriver; `nix store verify --no-trust` exits successfully after checking the output. Relevant derivation JSON and verification logs are retained here. The registered NAR hash matches the committed registration record.

## Completed native execution

The compressed driver log decompresses and authenticates against its committed checksum. It records kernel 6.18.63, successful multi-user boot, executable presence, the selective dialout membership assertions, and the GUI/mpv/PTY command completing successfully. Artifacts were copied from the guest before the test script finished in 1,717.18 seconds. Cleanup then closed the owned QEMU machine; its signal 15 appears inside the successful cleanup sequence.

The outer host log prints the registered result path. The separately reported outer tool exit 143 must remain recorded, but does not negate the complete driver log, stored artifacts and valid Nix output registration. Conversely, printing a path alone would not establish success; those independent checks are necessary and passed here.

## Wire and IPC audit

The compressed committed serial JSONL is byte-identical to the registered output's JSONL. Its frames concatenate exactly to the registered raw serial binary: 3,737,580 bytes, SHA-256 `7f4bddf34773169274eb4f3a56551028bd36466c4d58195af6960a4dbf842597`.

There are exactly 62,293 frames and 373,758 complete four-digit TCode commands. Every frame contains each of L0/L1/L2/R0/R1/R2 once, with newline termination. Timestamps are finite and monotonic over 866.330334902 seconds. Values respect the configured bounds: L0 codes 3000–6999 and other axes 2000–7999. The recorded zero-speed observation contains 2,002 identical L0 codes, all 3393. The IPC bytes match both the immutable runtime capture and the retained native Linux checkpoint trace.

The parent's single real-time replay completed during this review. `emulator-completed.log` contains the actual PASS for 373,758 commands and all six exact final targets. This review did not replace, accelerate or duplicate that 866-second replay. The replay uses the independently sourced SR6 implementation to validate protocol acceptance and final targets; live mode does not compare every motion frame against a simultaneously running original Windows application. Existing untouched-engine differential fixtures remain separate evidence.

## Limits and overclaim audit

The receipt appropriately identifies historical revision `5acc145`; it cannot validate adjacent discovery, Smart limit or later GUI/lifecycle changes. The guest is heavily emulated, using software CPU/Vulkan rendering. It observed home code 5000 after 34.475 seconds although 0.5-second delay and duration were configured. This establishes eventual exact target observation under that environment, not normal-speed home latency. The receipt explicitly retains this distinction and points to separate desktop timing evidence.

The native workflow runs as root through the NixOS test driver, using an owned kernel PTY. Checking `id -nG` for the configured and unrelated users verifies module group policy; it does not prove an unprivileged user's physical-device access. The README's phrase 'test driver account' should continue to be understood as root and never promoted into an unprivileged serial claim. Physical UART, electrical behavior, real devices, broader permissions/udev policy, Wayland and other native platforms remain separate requirements.

No material overclaim was found in the inspected receipt when read with these explicit limitations. The complete workflow and release gates must remain closed.
