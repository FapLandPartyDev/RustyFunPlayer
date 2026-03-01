# Motion controls on booted NixOS

The isolated x86-64 NixOS guest built and exercised the native package from commit `5acc145a79de1898e9cdaf9377c3475c1a12265e`. It booted kernel 6.18.63 under QEMU in software CPU emulation. The package was installed through the NixOS module. The driver confirmed the package executable was present, checked the expected dialout group assignments, and ran the X11 GUI, real mpv and serial PTY workflow inside the guest.

The test driver completed successfully in 1,717 seconds and copied the artifacts before closing the owned VM. Nix registered the resulting store object at `/nix/store/6cnsalz2n74iqqa4bxsrjzkbj6lywayq-vm-test-run-multifunplayer-native`. The outer host tool reported exit 143 after the result path had been printed. The stored driver log, completed GUI run and valid result registration identify the test outcome. The earlier PRoot unpack failure remains historical.

The guest emitted 62,293 serial frames and 373,758 commands. Every frame recorded all six axes. The mpv IPC trace is byte-identical to the native Linux checkpoint trace. The recorded speed limit held a single position across 2,002 frames and the paused stroke reached the exact home code of 5000. The heavily emulated run observed that code 34.48 seconds after the GUI pause with a 0.5 s delay and a 0.5 s duration configured. The VM result does not establish normal-speed home latency. The desktop Linux checkpoint measured that separately.

The guest used a PTY and verified user group assignment. The package test ran as root through the NixOS test driver. Physical serial behavior, adjacent discovery, Smart limit and later work require their own validation.

Build subject:

```sh
nix build --offline --no-link --print-out-paths --option sandbox false \
  --cores 2 --max-jobs 1 \
  "git+file://$PWD?rev=5acc145a79de1898e9cdaf9377c3475c1a12265e#checks.x86_64-linux.native-runtime"
```

The host used PRoot to expose its rootless Nix store. The tested application ran inside the NixOS guest. The compressed driver and JSONL files preserve complete logs and original serial timestamps.

The independent SR6 emulator accepted all 373,758 commands at the recorded timestamps and reached every exact final target. The independent workflow review also matched the packaged source and GUI harness to Git, checked the Nix store registration and authenticated the wire artifacts. [Independent receipt review](../../reviews/motion-controls-5acc145-nixos.md)
