# Independent ordinary-user NixOS mpv/PTY receipt review

Scoped verdict: **PASS for the historical ordinary-user native NixOS workflow at Git `e330f1d76c78616ada2fbcc18dc5cbe62da863d3`**, including its default adjacent alternate-name fallback. Full final-version behavior, visual parity, plugins, physical devices and release remain OPEN/FAIL. No later working-tree feature is covered by this package receipt.

This review did not launch a VM, application or native peer. It independently checked the completed guest evidence and ran the recorded-time external SR6 replay to actual completion. Production source remained read-only; verification scripts, command records, copied observations and compressed evidence are retained here.

## Exact source, package and registered output

A fresh Git archive was compared with the supplied build snapshot: **all 1,808 files match**, including executable mode and any link identity, with no missing or additional files. The immutable package source `/nix/store/08cc00mdsa8hw0lcj4ikp0qc58xxz7zs-source` contains exactly the **877 files selected by the package's fileset**; every one matches that Git revision. All three immutable GUI harness files also match. The comparison checks bytes rather than trusting a revision label; per-file manifests and the reproducible comparison script are retained.

The package derivation `zy3gaa5529y5nqs0mg7d0ssdwiinabbx-multifunplayer-0.1.0.drv` names that source and output `/nix/store/325zl54mx7m687i1z8v3250a7vlba5fh-multifunplayer-0.1.0`. The built system profile's application symlink selects that exact package. Its unwrapped executable SHA256 is `2c0bb12fe8e2626c668280aadfba6856343a3aed72fc67a6a9ac2f86f9492d0a`.

The runtime derivation names registered result `/nix/store/6j4mp6hsv99shxysmliywhpdylvpjzjw-vm-test-run-multifunplayer-mpv-native-user`. Independent Nix registration queries succeeded against a transactionally consistent, read-only SQLite backup of the active database used for the parent's build. Queries against the stale original portable database initially failed to open that database; the private backup was used rather than changing the parent's database. `nix store verify --no-trust` then successfully checked the source, package and runtime-result contents against their registered NAR hashes. The result NAR hash is `sha256-8JoZqZmdrXibGjM4A35RyfKBSU9NmgEnh1a+EKzziFU=`. Command records, database provenance, registration and derivation JSON, and verification output are retained here.

## Completed boot and ordinary-user execution

The driver log records native NixOS kernel 6.18.63, successful multi-user boot and the application installed through the NixOS module. Its selective group assertions require `mfp-test` in `dialout` and `unrelated` outside that group. The GUI/mpv/serial harness is invoked through `runuser -u mfp-test`; the guest PAM log explicitly records **UID 1000**. The immutable executable is not a setuid launcher. This is an ordinary-user run, unlike the earlier historical root-driven receipt.

The exact source harness checks native GPUI rendering and controls, real mpv IPC play/pause/seeks, script loading, bookmarks/chapters, axis and motion controls, serial connect/disconnect/reconnect, persistence and restart, adjacent discovery, Clear/Reload, stale FIFO-read suppression, return-to-media and a bracketed alternate filename with uppercase `.FUNSCRIPT`. The native command completed successfully in 738.00 seconds; artifacts were copied before the complete test script finished in 794.17 seconds. Cleanup then terminated its owned QEMU instance normally. The success assertion is the driver's completed `must succeed` command and finished test script, not an invented standalone PASS line in that driver log.

The `repository-alternate.png` screenshot independently shows the connected MPV source, loaded uppercase-extension alternate, script curve/chapter marker and connected serial output. It establishes rendered application content, not matched-original visual parity. The preserved application warning about absent XInput mouse pointers did not prevent the synthetic X11 input workflow.

The PTY was created and opened by the ordinary-user harness itself. This proves unprivileged use of an owned kernel PTY. The separate dialout group checks prove the configured module policy; they do **not** establish access to a physical UART/USB device, real firmware, electrical behavior or every udev/permissions setup.

## Capture, settings and independent replay

The **43,897 frames / 263,382 commands** concatenate exactly to the captured raw serial binary: **2,633,838 bytes**, SHA256 `a6d1744e1d616cf9bcffffdcf6c69c7d274efd853d0cc89292760abf75fa8206`. Every frame has each of L0/L1/L2/R0/R1/R2 once in the expected order, four-digit values, valid optional interval syntax and newline termination. Every timestamp is finite and monotonic over **517.067102603 seconds**. All values remain within configured limits: L0 3000–6999 and the other axes 2000–7999. Actual observed ranges are recorded in `wire-audit.json`.

The captured zero-speed test contains 553 identical L0 values, all 3323. The Smart-limit frozen observation contains 21 values, all exactly 5999. Saved settings preserve L0's 30–70% range, Step interpolation, configured home timing and edited Smart-limit Speed-mode curve/target. The harness then restarts the actual application, reconnects using its saved serial path/range settings, checks the initial exact center command, restores the Step/Smart-limit popup state, closes normally and observes serial EOF.

The **16 mpv IPC messages / 837 bytes** match a separately reconstructed expected trace byte for byte and also match the retained historical NixOS trace. The SHA256 is `f86d34e1502c9bf0c15ce6d5f84e52338dbb6f159cf985a860883db41d866218`. This is exact IPC-byte validation for the exercised controls, not a claim of all media-adapter workflows.

I launched a separate replay through the pinned external Eroscripts SR6 implementation using `tools/emulator/verify.ts`. It waited for the recorded relative packet timings; the approximately 517-second capture was not accelerated. I waited for the actual process result: **exit 0, PASS for all 263,382 commands and all six exact final targets**. `emulator.log` and `replay-command.json` record this independent completed run. This proves protocol acceptance, configured range checks and final firmware targets for this recorded stream. Live replay does not compare every motion value with a simultaneously running original Windows application; the original-engine differential fixtures remain separate evidence.

## Timing and remaining acceptance limits

This guest ran under QEMU TCG after KVM was unavailable, with the software lavapipe Vulkan driver. It observed home code 5000 **9.621 seconds** after the pause observation began, although the configured delay and duration were **0.5 seconds each**. The test establishes eventual exact target observation in that slow environment. It does not pass normal-speed home latency, physical motion timing or real-time I/O cadence. Capture timestamps are line-observation times and can reflect buffered reads; they must not be promoted into per-command electrical emission measurements.

The tested revision includes only its implemented default adjacent-filename fallback, not full script-group selection/persistence, complete library/search/index behavior, all sources or plugins. The new plugin-inspection working tree is outside this exact package. No new original-Windows visual comparison, native Wayland, Windows/macOS port, hardware serial run or full release was performed by this review. Those gates remain required.
