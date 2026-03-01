# Native Linux C# lifecycle checkpoint

The helper compiled and ran the author's unchanged `SimplePluginLifecycle.cs` from Gist revision `b84704bd4309d01b4e9cf8e6575a92692b1f80e6`. The source SHA-256 was `d64fbb73f39e15ccf883cfb9ad4ddda83dbc99d9cd0944fd7a3ee53dec272e3a`. It ran as native x86-64 Linux .NET 10.0.15 using SDK 10.0.404. The external source stayed outside the repository. [Pinned author sample](https://gist.github.com/Yoooi0/a5976f75574e09cc683aec01a1df804c/b84704bd4309d01b4e9cf8e6575a92692b1f80e6)

The framed peer observed initialization, settings load, launch, first activation, repeated activation and deactivation, closure, settings save, and disposal in that order. The sample's configured value remained `17`. The closing callback preceded save as described for 1.34.6. [Author's release notes](https://www.patreon.com/yoooi/posts/multifunplayer-6-152637601)

The independent Python peer also exercised UTF-16 source, a declared assembly reference, a nested utility constructor, tracked thread and task joins, external settings edits, malformed settings, a companion-view rejection and failure cleanup. The actual Rust launcher verified three native scenarios. One cancelled an admitted plugin load while its startup callback held an owned loopback connection. Cancelling the request released that connection before the test stopped the Rust owner.

The independent source reviewer found issues involving activation, cleanup ownership, and settings persistence. The component now calls explicit activation hooks, closes or terminates cancelled helpers, reads the latest settings object before saving, and privately stages settings replacement on Unix. Native acceptance here covers helper execution through its control API. The desktop plugin manager, NixOS packaging, original application services and WPF views, and unchanged EroScripts plugin workflows remain open.

Reproduce from the root after `dotnet restore --locked-mode` and `dotnet build --configuration Release --no-restore` in `native/plugin-host`:

```sh
MFP_PLUGIN_LIFECYCLE_SAMPLE=/path/to/SimplePluginLifecycle.cs python3 tools/plugin_host/check.py
cargo test --locked -p mfp-adapters --test native_plugin_host -- --ignored
```

The managed formatter, Rust workspace tests, workspace Clippy with warnings denied, and Python Ruff passed.
