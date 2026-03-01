# Installed native helper on NixOS

The x86-64 Nix package restored the locked dependencies from fixed-output NuGet archives, built the managed DLL with SDK 10.0.404 and ran it with the packaged .NET 10.0.15 runtime. The guest ran the independent Python peer as `mfp-test` (UID 1000). The peer passed authentication and malformed frames, metadata and companion discovery, source compilation, activation, settings persistence, worker joins, and startup-failure disposal.

Two earlier guest runs reached `plugin.load` and timed out with the Nix store mounted over virtiofs. They used 10-second and 30-second request deadlines respectively. The guest-local Nix store image passed with the same 30-second deadline. All three guests used native x86-64 binaries under QEMU software virtualization. The passing result was `/nix/store/3vybynqg1yrgm2m1yw5nyjzviwsk6sv8-vm-test-run-multifunplayer-plugin-host`.

The independent reviewer matched the guest recipes, Python test and managed build inputs to the source and gave the standalone check a scoped pass. The installed helper DLL SHA-256 was `e2f58b25797fa879101f6b109f6e2b60e9245e0225661371c479484c2bb89b0e`. The reviewer separately ran the unchanged author sample against the Nix store runtime and DLL on the Linux host. Two publishes from different temporary paths produced the same complete file set byte for byte after mapping the managed source path. The installed package includes the application, Roslyn, Newtonsoft.Json and NLog notices. The runtime output retains its Microsoft license and third-party notices. [Lifecycle sample](../plugin-lifecycle-linux/README.md)

Run the same booted check with:

```sh
nix build -L .#checks.x86_64-linux.native-plugin-host
```

This receipt covers the standalone installed helper. It does not establish GPUI or WPF workflow parity, or provide native aarch64, Windows or macOS evidence.
