# Retained Linux 1.32.1 release review

**Full release gate fails.** Independent review completed the scoped visual, package and playback checks. The reviewed Rust/GPUI archives and installed NixOS package are pinned to `e2546df31525a14e9d2e6ca16960a9d1f98b77f0`. The subsequent Serial discovery repair has its own standalone and package-evaluation evidence.

## Verified scope

| Scope | Result |
| --- | --- |
| x86-64 portable | All 14 matched Windows 1.32.1 states passed the minor-deviation standard. Native X11, AT-SPI actions and the managed helper passed the exercised workflows. |
| ARM64 portable | The exact package passed the managed desktop lifecycle and strict source-scan fixture as a normal user on Ubuntu under QEMU. |
| Installed NixOS playback | Real mpv and unchanged OpenFunScripter passed as UID 1000. SR6 accepted 370,434 commands at their recorded cadence and matched all six final targets. |
| Installed NixOS sources and credentials | Eleven of twelve cases passed in the official group. Its Chromium playback case passed separately with a local Nix store image and the stock browser launcher. |
| Installed output transports | Three focused retries on the unchanged `a73d68a` package passed. SR6 accepted 235,866 fixed-rate commands and Tempest verified six v0.4 cubic moves. The earlier full-group nonzero result retains its original scope. |
| Hosted repositories | All three XBVR modes and the Stash hosted workflow passed on exact `e2546df` with unchanged native peers, real mpv and Serial through restart. SR6 accepted 4,434 commands. |
| Missing sysfs | The integrated serial fallback returns an empty list for an absent tty class and preserves typed I/O errors otherwise. A standalone probe verified exact PTY reads and writes. Both flake architectures evaluated after integration. |

[Portable packages, visuals and accessibility](../portable-e2546df-linux/README.md) · [Installed priority playback](../installed-playback-e2546df/README.md) · [Installed source suite](../installed-sources-e2546df/README.md) · [Installed output transports](../installed-output-transports-a73d68a/README.md) · [Stash evidence](../stash-e2546df-linux/README.md) · [XBVR evidence](../xbvr-e2546df-linux/README.md) · [Serial repair](../serial-missing-sysfs-linux/README.md)

## Open requirements

- The source scan passed on native x86-64 and emulated Ubuntu ARM64. Two emulated x86-64 NixOS runs missed the strict retry-log deadline. The socket trace located delays before the first retry connect and after the last socket return. The exact scheduling cause is still open. [Installed timing evidence](../installed-playback-e2546df/README.md)
- The Random panel matches the original 1–8 octave range. The original shortcut and saved profiles can specify higher integers. The native real-time cap at 256 keeps per-update work bounded. Full exact support for the original integer range remains open. [Random provider evidence](../random-provider-shortcuts-linux/README.md)
- The original shared-profile instance policy needs stock runtime confirmation. Source predicts both implementations admit a second desktop and can overwrite earlier settings from a stale session. Native file locking protects each migration and save transaction.
- Wider control interactions, some retained workflows, installed ARM64 NixOS execution and physical device timing still need direct evidence. The pinned package notices and Corresponding Source are complete for the reviewed archives. Release promotion requires canonical acceptance of both exact packages.

The Linux gate reports **2,205 unresolved records** across 2,143 control attestations, 61 workflow attestations and the independent review. The count includes controls and workflows with scoped evidence. Both distribution acceptance entries remain open.

The independent source review, the earlier gate result, and the Serial integration checks are preserved together. The current checkout still fails the same Linux gate. [Current gate output](checkout-linux-baseline.log) · [Review and test receipts](review-sources.tar.gz)
