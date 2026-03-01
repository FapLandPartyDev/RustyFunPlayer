# Upstream baseline inventory

Audited 2026-11-17. Source baseline: public release **1.32.1**, commit `36c08fbb99ac9398a63ff1cca1bbf68cd2228a94`. Latest publicly claimed Patreon release: **1.34.6**. These are different baselines.

Source: https://github.com/Yoooi0/MultiFunPlayer

No feature is accepted merely because source was imported or a build succeeds.

The authenticated Windows release manifest pins Newtonsoft.Json 13.0.4 and NLog
5.5.1. The source project uses a floating `13.*` JSON dependency; earlier oracles
independently selected 13.0.3 and NLog 5.4.0. Those historical results retain their
tested scope and require revalidation against the shipped dependencies.

- [ ] Match the authenticated release dependency versions and DLL hashes in the behavioral oracles, and revalidate dependency-sensitive behavior and fixtures against those actual release pins.

## Source inventory

- `App.xaml`: 0 C# files, 1 XAML files.
- `App.xaml.cs`: 1 C# files, 0 XAML files.
- `AssemblyInfo.cs`: 1 C# files, 0 XAML files.
- `Bootstrapper.cs`: 1 C# files, 0 XAML files.
- `Common`: 23 C# files, 0 XAML files.
- `FodyWeavers.xml`: 0 C# files, 0 XAML files.
- `Input`: 16 C# files, 0 XAML files.
- `MediaSource`: 20 C# files, 14 XAML files.
- `MotionProvider`: 8 C# files, 4 XAML files.
- `RustyFunPlayer.csproj`: 0 C# files, 0 XAML files.
- `OutputTarget`: 13 C# files, 9 XAML files.
- `Plugin`: 5 C# files, 1 XAML files.
- `Property`: 2 C# files, 0 XAML files.
- `RootView.xaml`: 0 C# files, 1 XAML files.
- `RootViewModel.cs`: 1 C# files, 0 XAML files.
- `Script`: 12 C# files, 3 XAML files.
- `Settings`: 59 C# files, 0 XAML files.
- `Shortcut`: 20 C# files, 0 XAML files.
- `UI`: 71 C# files, 44 XAML files.

## Adapter and workflow acceptance checklist

### Media sources

- [ ] `DeoVRMediaSource` — port, expose full configuration, exercise connect/use/disconnect/reconnect and persistence.
  Restored on 2026-11-26 after the 2026-11-19 exclusion. Protocol, control and settings tests pass. Real headset players, matched visuals and installed NixOS remain open. [Historical prototype evidence](../parity/evidence/vr-players-linux/README.md)
- [ ] `EmbyMediaSource` — port, expose full configuration, exercise connect/use/disconnect/reconnect and persistence.
  [Reviewed real server, native GPUI, Serial and credential restart](../parity/evidence/media-servers-linux/README.md). Full settings and shortcut surfaces, matched visuals and installed NixOS remain open.
- [ ] `HereSphereMediaSource` — port, expose full configuration, exercise connect/use/disconnect/reconnect and persistence.
  Restored on 2026-11-26 after the 2026-11-19 exclusion, without the HereSphere script repository. Protocol, resource fallback and settings tests pass. Real headset players, matched visuals and installed NixOS remain open. [Historical prototype evidence](../parity/evidence/vr-players-linux/README.md)
- [ ] `InternalMediaSource` — port, expose full configuration, exercise connect/use/disconnect/reconnect and persistence.
  [Reviewed Linux repository and playlist workflow](../parity/evidence/internal-playlist-linux/README.md). The full shortcut and property surfaces and matched original visuals remain open.
- [ ] `JellyfinMediaSource` — port, expose full configuration, exercise connect/use/disconnect/reconnect and persistence.
  [Reviewed real server, native GPUI, Serial and credential restart](../parity/evidence/media-servers-linux/README.md). Real Android and TV clients, full settings and shortcut surfaces, matched visuals and installed NixOS remain open.
- [ ] `MpcMediaSource` — port, expose full configuration, exercise connect/use/disconnect/reconnect and persistence.
  Native Linux passed endpoint editing, auto-connect, state, commands and reconnect with an HTTP fixture and bounded Serial output. A real peer, matched visuals and the full action/property surface remain open. [Linux MPC evidence](../parity/evidence/mpc-http-linux/README.md)
- [ ] `MpvMediaSource` — port, expose full configuration, exercise connect/use/disconnect/reconnect and persistence.
- [ ] `OfsMediaSource` — port, expose full configuration, exercise connect/use/disconnect/reconnect and persistence.
- [ ] `PlexMediaSource` — port, expose full configuration, exercise connect/use/disconnect/reconnect and persistence.
- [ ] `PotPlayerMediaSource` — port, expose full configuration, exercise connect/use/disconnect/reconnect and persistence.
  Excluded under the Linux scope on 2026-11-19.
- [ ] `VlcMediaSource` — port, expose full configuration, exercise connect/use/disconnect/reconnect and persistence.
- [ ] `WhirligigMediaSource` — port, expose full configuration, exercise connect/use/disconnect/reconnect and persistence.
  [Reviewed Linux TimeCodeServer protocol fixture through Serial](../parity/evidence/whirligig-linux/README.md)

### Outputs

- [ ] `ButtplugOutputTarget` — port, expose full configuration, exercise connect/use/disconnect/reconnect and persistence.
  [Reviewed real Intiface, GPUI map, Fixed and Polled motion, and restart](../parity/evidence/intiface-linux/README.md). Broader device, shortcut and fault behavior, matched visuals and installed NixOS remain open.
- [ ] `FileOutputTarget` — port, expose full configuration, exercise connect/use/disconnect/reconnect and persistence.
  [Native Linux Funscript and CSV checkpoint](../parity/evidence/file-recording-linux/README.md)
- [ ] `PipeOutputTarget` — port, expose full configuration, exercise connect/use/disconnect/reconnect and persistence.
  The Linux FixedUpdate milestone covers .NET pipe interoperability, exact playback, reconnect, removal and persistence. PolledUpdate, additional target instances, native platform checks and matched visuals remain open. [FixedUpdate evidence](../parity/evidence/pipe-fixed-linux/README.md)
- [ ] `SerialOutputTarget` — port, expose full configuration, exercise connect/use/disconnect/reconnect and persistence.
- [ ] `TcpOutputTarget` — port, expose full configuration, exercise connect/use/disconnect/reconnect and persistence.
  [Native Linux TCP FixedUpdate checkpoint](../parity/evidence/tcp-fixed-linux/README.md)
- [ ] `TheHandyOutputTarget` — port, expose full configuration, exercise connect/use/disconnect/reconnect and persistence.
- [ ] `UdpOutputTarget` — port, expose full configuration, exercise connect/use/disconnect/reconnect and persistence.
- [ ] `WebSocketOutputTarget` — port, expose full configuration, exercise connect/use/disconnect/reconnect and persistence.
  The Linux FixedUpdate milestone covers playback, TLS, disconnect and persistence. Secure connections reject some legacy server certificates the original accepted, an accepted deviation. PolledUpdate, additional target instances and matched visuals remain open. [FixedUpdate evidence](../parity/evidence/websocket-fixed-linux/README.md) · [Installed WSS evidence](../parity/evidence/shortcut-wss-24c6ddb-nixos/README.md) · [TLS deviation](DEPENDENCIES.md)

### Motion providers

- [ ] `CustomCurveMotionProvider` — port, expose full configuration, exercise connect/use/disconnect/reconnect and persistence.
- [ ] `LoopingScriptMotionProvider` — port, expose full configuration, exercise connect/use/disconnect/reconnect and persistence.
- [ ] `PatternMotionProvider` — port, expose full configuration, exercise connect/use/disconnect/reconnect and persistence.
- [ ] `RandomMotionProvider` — port, expose full configuration, exercise connect/use/disconnect/reconnect and persistence.

### Repositories

- [ ] `LocalScriptRepository` — port, expose full configuration, exercise connect/use/disconnect/reconnect and persistence.
- [ ] `StashScriptRepository` — port, expose full configuration, exercise connect/use/disconnect/reconnect and persistence.
- [ ] `XBVRScriptRepository` — port, expose full configuration, exercise connect/use/disconnect/reconnect and persistence.

### Script engine

- [ ] Funscript reader/writer, malformed scripts, deterministic ordering and duplicate timestamps.
- [ ] Axis naming, aliases, device presets, custom devices and protocol precision.
  [Native custom alias, precision and recovery](../parity/evidence/device-profiles-linux/README.md)
- [ ] Linear, step, PCHIP and Makima interpolation.
- [ ] Per-axis and global offset, inversion, scaling and output range.
- [ ] Axis linking and priority, no circular links, bypass all/none.
- [ ] Random, pattern, custom curve and script provider blending and gap fill.
- [ ] Per-axis speed limit and smart limit curves.
- [ ] Auto-home, vibration home defaults and sync/soft start triggers.
- [ ] FixedUpdate and PolledUpdate, additional elapsed time, cancellation and pacing.
- [ ] Libraries, matching names, path modifiers, script lock and manual load/reload/clear.
- [ ] Internal playlist, shuffle, next/previous, pause, seek, speed, AB and chapter looping.
- [ ] Chapters, bookmarks, autoskip and gap skipping.

### Interface

- [ ] Compact 600px vertical layout and horizontal orientation.
- [ ] Source/output add, remove, order, tabs, toolbars and expandable configuration.
- [ ] Axis tabs, all axis controls and script file drag/drop.
- [ ] Timeline heatmap, range/heat, preview, chapters and bookmarks.
- [ ] Settings: device editor/import/export, input, shortcuts, general, theme.
  [Native Device Settings and persistence checkpoint](../parity/evidence/device-profiles-linux/README.md)
- [ ] Curve editors and previews, status colors, dialogs, errors and notifications.
- [ ] Keyboard/mouse/gamepad capture, press/release/hold/click/toggle and axis gestures.
- [ ] Action search, configuration, ordering, async sequences and disabled actions.
- [ ] Dark/light themes, accent, scaling and accessibility.
- [ ] Plugin manager, compile errors, start/stop and plugin view tabs.

### Plugins

- [ ] Source compilation, assembly references, loading/unloading and file watcher changes.
- [ ] Plugin lifecycle, cancellation, owned threads/tasks and settings persistence.
- [ ] Action registration, invocation, properties and message subscriptions.
- [ ] Unmodified external EroScripts logic plugins with real messages and effects.
- [ ] Unmodified external plugin views, synchronous calls, object identity and UI interactions.
- [ ] Explicit compatibility diagnostics for Windows-only plugin dependencies.

### Additional contracts identified by adversarial audit

- [ ] Local discovery reads adjacent and library ZIP archives and their contained funscripts in the public 1.32.1 baseline.
- [ ] Inbound serial and UDP TCode: fragmented/newline-buffered button gestures (`#`), unsigned axes (`@`), signed axes (`$`), deltas, capture/assignment and resulting shortcut actions.
- [ ] Import original configurations and reproduce all 44 baseline migrations, registered object types, output/device identities, null settings and migration ordering using original fixtures.
- [ ] Preserve encrypted-secret behavior: Windows user-scoped DPAPI compatibility and explicit native Linux credential storage/import handling; an unavailable Windows key must not be treated as successfully decrypted data.
- [ ] Inventory and test every action/property name, generic argument/return type, default, null-axis meaning, synchronous completion, ordering, output instance ID and registration/unregistration behavior.
- [ ] File recording includes CSV and funscript formats, separate axis files, change-only samples, elapsed recording time, valid finalization and exclusion from auto-connect.
- [ ] Plugin view activation includes inherited OnInitialActivate/OnActivate/OnDeactivate callbacks, tab selection, property notifications, binding conversions, resource lookup and toolbar/status content.
- [ ] UI acceptance includes each binding's two-way effects, guards, visibility/state transitions, dynamic styles, focus and lifecycle behavior; structural node coverage alone is insufficient.

### Platforms and packaging

- [ ] Native Rust/GPUI Linux build with no Wine or WindowsDesktop runtime.
- [ ] Native Windows and macOS compile/run validation.
- [ ] Nix flake with locked inputs and reproducible dependency closure.
- [ ] NixOS runtime smoke test in an actual NixOS environment.
- [ ] Read-only installation with XDG config/data/cache and explicit portable mode.
- [ ] mpv Unix socket IPC, Windows named pipe IPC and executable discovery.
- [ ] Native serial enumeration, /dev/serial/by-id, permissions and reconnect.
- [ ] Native keyboard/mouse/gamepad input and documented Wayland capabilities.
- [ ] Single-instance/startup/shutdown, cancellation and persistent configuration.
- [ ] AGPL-3.0-or-later port license, corresponding source for distributed builds, and preserved upstream and dependency notices.


Rust rewrite reset: all checkboxes remain unverified. Prior Avalonia experiments do not satisfy these requirements.
