# Current Nix package and local Linux desktop checks

The locked x86-64 flake package built and passed its configured tests. All 877 packaged source files match `b45e405` in content and executable mode. The installed wrapper passed the full local X11 mpv and serial workflow. The independent firmware emulator accepted all 9,337 recorded serial commands. The artifact records the package and executable hashes. AArch64 package evaluation and x86-64 guest-test evaluation completed.

The installed wrapper also created a native Wayland toplevel and attached frame buffers in Weston 16. Weston ran nested under a private X server. The application connected directly to the Wayland socket without a `DISPLAY` value. A separate development probe showed that the vendored backend panics when a headless compositor supplies no seat. Wayland interaction checks and support for seatless compositors remain open.

Dependency licenses and source checks passed. The complete booted NixOS workflow receipts cover the earlier source-bound checkpoints. [OFS guest](../ofs-ab7c7f3-nixos/README.md) · [mpv guest](../mpv-e330f1d-nixos/README.md)
