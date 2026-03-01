# Existing plugin contracts

The author's unchanged headless lifecycle, numeric shortcut, companion view and EroScripts script-link samples pass their native Linux workflows. Complete compatibility includes existing community plugins, additional callbacks and broader WPF view contracts in GPUI. The user approved the native .NET helper on 2026-11-17. The application and interface are Rust/GPUI. The .NET oracle is separate test infrastructure.

Linux release coverage includes portable C# plugin contracts and companion views the app renders through GPUI. Direct dependencies on the WindowsDesktop runtime or another Windows-only dependency are outside that scope. The fixture table preserves the original dependency and failure evidence for future reference. [Linux scope and acceptance](PORT-PLAN.md)

The author’s [current examples](https://gist.github.com/Yoooi0/a5976f75574e09cc683aec01a1df804c) also require view activation callbacks, data binding, property notifications, resource lookup and view content. Those requirements belong alongside compile/load/start/stop, cancellation, actions, properties and message subscriptions.

## Public fixtures identified by review

| Candidate | Actual evidence | Compatibility obligation |
| --- | --- | --- |
| [AutoConfigureL1](https://discuss.eroscripts.com/t/23006/1942) | The unchanged marked source passed native Linux link, clear and Xdnd workflows with real mpv and independently replayed Serial TCode. | Broader script resource interfaces, event ordering across plugins and an upstream 1.34.6 runtime comparison remain open. |
| [Funscript Manager / ManagerBridge](https://discuss.eroscripts.com/t/338101) | The unchanged legacy plugin ran against native mpv and Serial. `/ping`, `/load`, `/clear`, ordinary profile lookup, script search notification and shutdown have scoped Linux coverage. [Pinned source](https://github.com/Enderbeacon/funscript-manager/blob/9051befc52878eb0b02891bc4229ed76c8c8d2b3/resources/rfp-plugin/ManagerBridge.cs) · [Evidence](../parity/evidence/plugin-manager-bridge-linux/README.md) | Cross-plugin mutation of one result dictionary, thread-affine dispatch, combined video and script switch ordering, original runtime comparison and installed NixOS validation remain open. |
| [GGG Rhythm Bridge](https://discuss.eroscripts.com/t/341863) | Unchanged source ran in the Linux helper. Loopback clients exercised both WebSockets, managed controls, status changes and multi-axis action requests. | In-game and physical device runs remain open. Use the axes required by the release, L0, R0, R1 and R2. |
| [Tomin’s Playable Fap Hero](https://discuss.eroscripts.com/t/228765) | Unchanged v1.3.2 C# and XAML ran in the Linux helper. The connect button, bound selections, HTTP playback input, live script assignments and clock requests passed against a simulated application owner. | In-game and physical device runs remain open. The plugin refers to L0, L1, L2, R0, R1 and R2. |
| [Castle of Temptation EDI release](https://discuss.eroscripts.com/t/111118/95) | The standalone EDI build is published with setup steps and script downloads. | Use the EDI build with the native [EDI source](EDI.md). |
| [ServerPlugin](https://discuss.eroscripts.com/t/23006/1262) | The original post labels the attachment currently broken and describes a nonworking GUI | Establish its behavior in upstream before using it as positive evidence. A repaired or migrated copy cannot prove unmodified compatibility. |
| [EoM3000](https://discuss.eroscripts.com/t/154265/4) | Public source uses older AsyncPluginBase/PluginSettingsBase APIs | Record the supported upstream version. Failure against 1.32.1 alone is not evidence of a port regression. |

The ManagerBridge repository is AGPL. Keep its test fixture external and retain its license; keep its source separate from the port.

## Consequences for the implementation

A delayed stream of JSON notifications cannot preserve synchronous shared-object mutation by itself. The host needs explicit completion, ordering, identity and mutation semantics. A plugin without its own view may still call WPF dispatch APIs. A plugin with a view also requires actual controls, binding conversions, callbacks and resources; displaying its name in a tab does not satisfy that contract.

Each fixture needs pinned original bytes, a license record, supported upstream version, an upstream behavior run, and an unmodified port run with matching messages, object effects, lifecycle and UI interactions. No fixture currently meets that complete acceptance requirement.

## Verified public binary dependencies

The public 1.32.1 framework-dependent archive was inspected without running Windows code. Its runtime configuration targets net9.0 and Microsoft.NETCore.App 9.0.0; its plugin compiler dependencies are Microsoft.CodeAnalysis.CSharp 4.14.0 and Stylet 1.3.7. The self-contained asset's 10.0.102 label is not the target framework. The archive SHA-256 is `96018fc98d1c49f9ba6731691c2c05dde789cefe4e2473a5fb77837b4a5e13f2`.

The pinned external ManagerBridge fixture is commit `9051befc52878eb0b02891bc4229ed76c8c8d2b3`. Its AGPL source stays outside the port repository. Test setup downloads the published file and verifies its SHA-256 before execution.

The external GGG source SHA-256 is `aa4813ec6c540ef155bbbeb1ee86ded6489245fe99cf952d021f8bd71e076996`. Its license is unspecified, so it also remains outside the port repository. Its programmatic view includes check boxes, sliders, combo boxes and buttons with synchronous event handlers and dispatcher calls. The external Tomin v1.3.2 C# and XAML SHA-256 values are `897292a8ce6c05435ce2ebb3e9cc524b6f766f8329b8b5aa0a97eb7019e7f4b3` and `004f9934406c440dc0803b575f3b8f9c218b57d0c38a871f546590d4f436445b`.

## Native runtime boundary

The production helper project targets .NET 10 and pins SDK 10.0.404. Rust starts it directly with runtime 10.0.15 or a newer 10.0 patch, sends bootstrap configuration through its private stdin, and authenticates its loopback connection with a random 256-bit token. Length-prefixed control frames use a separate socket so plugin stdout and stderr cannot corrupt framing. Rust owns the helper and terminates it when a request is cancelled or reaches its deadline. The original behavior oracle uses .NET 9.0.0.

Native Linux startup, runtime discovery and clean shutdown have passed, along with fragmented UTF-8 frames, full-width request IDs and malformed or oversized frame checks. CI schedules the boundary checks on Linux, Windows and macOS. Hosted execution remains open. Managed formatting, nullable analysis and recommended analyzers are enforced with warnings as errors.

The independent .NET 10 migration review exercised genuine 10.0.14, 10.0.15 and 11.0.0 runtimes. Startup and handshake validation reject unsupported families and patches, including a launcher that overrides the requested runtime. A private same-source comparison against .NET 9 matched 58 protocol cases after checking each actual framework version separately. This validates the current control protocol, not C# plugin execution.

Bootstrap input is bounded and strict UTF-8. Its deadline also covers an open stdin pipe without a newline. Unrelated local peers cannot consume the single startup attempt: incomplete authentication candidates expire, and a test fills all sixteen candidate slots before connecting the genuine helper. Shutdown requires an explicit positive acknowledgement and process exit; cancellation/drop ownership was separately reviewed on Linux. Windows/macOS adapter tests type-check, but this is not native runtime evidence for those systems.

The helper accepts the current `#:plugin` entry point and legacy source with one `PluginBase` class and its original reference comments. It reads optional metadata and ordered reference declarations and finds a same-stem XAML file. It preserves UTF-8, UTF-16 and UTF-32 BOM support. The earlier marked-source tests used the unchanged lifecycle and view samples. [Historical inspection evidence](../parity/evidence/plugin-inspection-linux/README.md)

An interrupted inspection closes the sequential control connection so the next call cannot consume a stale reply. The caller can start a new helper after cancellation. Native tests cover that behavior and the original startup and shutdown checks. [Inspection evidence](../parity/evidence/plugin-inspection-linux/README.md)

## Headless lifecycle

One helper process compiles and runs one active source plugin. The exercised contract includes settings callbacks, first and repeat activation, deactivation, closing before saving, and joining work started through `StartTask` and `StartThread` before disposal. Settings use the same-stem `.config.json` file. As in the original, an empty or damaged settings file loads as empty settings, and a failing `HandleSettings` is logged without stopping the plugin. Shortcut actions and playback or script handlers have no deadline; a stop or reload waits 5 seconds for one before it stops the helper. The helper reports compile failures and unsupported companion markup at load. The managed process executes the plugin with the user's permissions and starts in the active profile directory for relative lookups.

The scoped Rust API and independent wire tests pass on native Linux .NET 10.0.15. Plugins can publish path, play, pause, seek and playback-speed messages through the supported media adapters. The real mpv and OFS workflows have separate test coverage. The incoming position handler passed a live round trip through mpv, exact-tick and force-seek checks, and cancellation with settings saved. Delivery is ordered within each subscribing helper. A subscriber that falls behind the bounded queue faults visibly. Ordering among multiple subscribers and overloaded-plugin behavior still need compatibility coverage. Shared object identity and mutation, actions and properties, other messages, legacy source and binary contracts, GPUI-backed views, and broader runs of unchanged EroScripts plugins remain open. [Lifecycle evidence](../parity/evidence/plugin-lifecycle-linux/README.md) · [Media controls evidence](../parity/evidence/plugin-media-controls-linux/README.md) · [Position callback evidence](../parity/evidence/plugin-position-linux/README.md)

The `plugin-host` flake package supplies the framework-dependent assembly and a pinned native runtime. The booted x86-64 NixOS check passed under an ordinary user. The app wrapper supplies the packaged assembly and runtime paths. [NixOS package evidence](../parity/evidence/plugin-host-nixos/README.md)

The desktop searches `Plugins` beside `settings.json` at startup and recompiles when a source or its companion file changes. The Plugins title button opens the status and manual Compile controls. Development launches can set `RFP_PLUGIN_HOST_DLL` to the built helper. Portable bundles provide the helper and native runtime beside the executable. The desktop falls back to `dotnet` on `PATH` when there is no bundled runtime. [Desktop evidence](../parity/evidence/plugin-desktop-linux/README.md) · [Watcher evidence](../parity/evidence/plugin-watcher-linux/README.md) · [Portable bundle evidence](../parity/evidence/plugin-portable-linux/README.md)

The Shortcut tab can capture a native serial TCode button and assign an action registered by the author's unchanged `SimplePlugin.cs`. Button Press settings and action arguments restore after restart. The action receives the exact configured value and changes the threshold for a real mpv seek. The tested registration scope covers the numeric argument used by this sample. The helper also supports the typed live axis value property and motion action used by the view sample. [Native shortcut evidence](../parity/evidence/plugin-shortcut-linux/README.md) · [Managed axis evidence](../parity/evidence/plugin-axis-linux/README.md)

## Script assignment callbacks

The unchanged AutoConfigureL1 example receives a typed script assignment and invokes the original axis scale and offset action names. The playback owner binds those effects to the current axis assignment, and the helper drains actions admitted by the callback before acknowledging it. Native link target changes, priority with no target, clearing a link, direct Xdnd assignment and settings persistence passed with real mpv and Serial TCode on Linux and in the installed NixOS workflow. [Linux script-link evidence](../parity/evidence/script-links-linux/README.md) · [Installed plugin evidence](../parity/evidence/script-links-nixos/README.md)

ManagerBridge reads funscripts through the same Rust parser as a desktop drop. The helper can assign or clear a configured axis and waits for playback-owner acknowledgement. Installed scripts keep their native resources after the helper stops. `PostScriptSearchMessage` carries the selected media and script metadata after repository assignment and follows the matching `ScriptChangedMessage` on the same helper queue. Its dictionary is shared by that helper's synchronous and asynchronous handlers. Resource collections, shared result objects across helpers and callback-generated effects after replacement in the same media session remain unverified. [ManagerBridge evidence](../parity/evidence/plugin-manager-bridge-linux/README.md)

## Companion views

The native GPUI strip renders the author's unchanged companion view with stack layout, text, buttons, icons, nullable visibility, property-change bindings, and connection-status colors. The managed helper invokes the original button and view lifecycle callbacks. The live test exercised real mpv and exact serial TCode motion, followed by disconnection and manual recompile. Unsupported markup reports a load error. General WPF resources and custom controls, complete multi-tab navigation, additional application actions and properties, and wider independent community evidence remain open. [Companion view evidence](../parity/evidence/plugin-view-linux/README.md)

Companion CheckBox controls support direct two-way bindings to public writable Boolean and nullable Boolean properties. The native widget handles keyboard activation, shows the mixed mark for a managed null, and follows the original two-state transition from null to false. Tests exercised same-property ownership across tabs, reconnection and same-path reload. Three-state companion check boxes cycle through all three values on the managed owner. [Checkbox evidence](../parity/evidence/plugin-checkbox-linux/README.md)

## Programmatic controls and live scripts

A returned `PluginViewBase` takes precedence over companion XAML. The GPUI bridge renders managed stack panels, text, buttons, check boxes, sliders and combo boxes. Inputs update the managed control on its dispatcher before invoking its event handlers. The companion adapter also binds combo box selections to managed objects and supports button handlers that return `Task`.

Plugins can publish observations of the media clock, read its current state, receive desktop playback commands and assign in-memory script resources with keyframes, chapters and bookmarks. The native playback owner applies the same script-assignment path used for file-backed resources. On Unix, the app creates a profile-relative `plugins` alias for `Plugins` when that spelling is available, which lets existing static-asset paths resolve.

Build and check the helper from its project directory so the pinned SDK is selected:

```sh
cd native/plugin-host
dotnet restore --locked-mode
dotnet build --configuration Release --no-restore
dotnet format --no-restore --verify-no-changes --severity info
```

Then, from the repository root, run `cargo test --locked -p rfp-adapters --test native_plugin_host -- --ignored` and `python3 tools/plugin_host/check.py`. `RFP_DOTNET` can select an explicit executable for the required runtime. Set `RFP_PLUGIN_LIFECYCLE_SAMPLE` to the pinned original source path to include its native execution.
