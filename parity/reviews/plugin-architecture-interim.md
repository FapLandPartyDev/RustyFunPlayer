# Native plugin helper architecture: adversarial review

Date: 2026-11-17. Reviewer: independent parity reviewer. Verdict: **FAIL / architecture unproven**.

Scope: the proposed native .NET 9 helper using Roslyn 4.14.0, public MultiFunPlayer 1.32.1 contracts, GPUI-backed control/dispatcher services, stable object IDs and synchronous reentrant IPC. This is research and design review, not execution acceptance. No production implementation was changed, no plugin was executed, and discarded Avalonia evidence was not used. The user has authorized this helper; the application and rendering remain Rust/GPUI.

## Assessment

This is a defensible direction for source compatibility, provided that the helper owns genuine managed plugin instances and their managed object graph. Installing .NET, copying PluginBase, or sending control descriptions over IPC is insufficient. The hard boundary is a managed compatibility implementation of WPF/Stylet semantics backed by GPUI, together with observable object identity and synchronous completion. Arbitrary WPF functionality is not supplied by the proposed transport. Every supported control, member and lifecycle behavior needs implementation and evidence; an unsupported member cannot silently become a no-op.

The public binary dependency information recorded in `docs/PLUGIN-COMPATIBILITY.md` supports the initial net9/Roslyn4.14.0/Stylet1.3.7 baseline. This review inspected the preserved public source and Stylet tag v1.3.7, commit `6992976d1d567acfb832fc80085dbb5f894078e5`, at `/tmp/mfp-stylet`. No Windows reference implementation was run. Current 1.34 plugin directives, .NET10 requirements and later lifecycle changes belong to the later version profile, after the required baseline commit.

## Blocking architecture requirements

### 1. Versioned ordering must be explicit

Public 1.32.1 `ScriptRepositoryManager.BeginSearchForScripts` invokes `callback(result)` and only then publishes `PostScriptSearchMessage` (lines 45–47). The 1.33.5 changelog explicitly changes PostScriptSearch to precede application. Preserve the former in the baseline; implement the latter only in the later milestone. The message transport must wait for synchronous and awaited asynchronous plugin callbacks and retain their actual dictionary effects, but this does not authorize changing when the engine applies the search result.

Public 1.32.1 `PluginContainer` initializes the instance, marks it Running, and then loads settings. On disposal it saves settings before `Close()`, followed by `InternalDispose()`. Stylet's Close triggers deactivation/OnClose and clears the attached View. The later lifecycle moves Close before settings saving and adds OnLaunch. A helper must not silently apply the latest order to baseline plugins.

Declared callbacks are not proof they are invoked: public PluginBase declares MediaReset and PreScriptSearch callbacks, but its actual dispatch chain contains neither. Differential tests must record actual 1.32.1 behavior before treating those declarations as execution contracts.

### 2. Choose canonical managed objects, not equivalent JSON values

Keep canonical managed instances for DeviceAxis, script resources, KeyframeCollection, chapters/bookmarks, view models, controls, event delegates, dictionaries and nested shared collections. Resource equality is not reference equality; linked resources intentionally share their collections. DeviceAxis is a reference-identity class with a process-local ID, and Parse returns the initialized singleton for a selected device. Initialize axes before plugin static fields execute; GGG caches four axes in static readonly fields.

Object IDs require session/plugin-generation ownership, canonicalization, reference lifetimes, explicit invalidation and stale-call rejection. Reusing an ID across a recompile must never invoke a replacement instance accidentally. A handle table that roots every object indefinitely prevents unloading. A handle table that releases objects when they leave the visible UI breaks retained references and event closures.

PostScriptSearchMessage contains a concrete Dictionary, not an interceptable remote interface. ManagerBridge performs direct Remove and indexer assignment. Retain one canonical dictionary during dispatch; every subscriber must see prior subscriber mutations. Complete the transaction only after all relevant callbacks finish, then apply changes at the version-correct orchestration point. Never replace the dictionary behind another plugin's retained reference.

Resources may remain referenced and be modified later: baseline KeyframeCollection already exposes Add despite implementing IReadOnlyList. A one-time callback diff cannot cover subsequent mutations. Define managed ownership plus observed mutation/version propagation to Rust. Test shared collections, repeated references, retained references, replacement, null versus absent axes, and mutations originating on background tasks. Preserve exact doubles, nonfinite values, TimeSpan precision and concrete argument types across the boundary.

### 3. Reentrancy must include UI and action execution

Stylet EventAggregator.Publish executes synchronously on the caller's thread. Its dispatch snapshots handlers before invoking them, specifically to allow nested publication and subscription. PluginBase then invokes its synchronous handler followed by its asynchronous handler, waiting on the latter. Serializing callbacks on a nonreentrant worker changes this behavior or deadlocks.

The mandatory adversarial cycle is GPUI event -> helper C# event -> synchronous action/property request to Rust -> Rust event -> helper callback -> managed dispatcher request. The transport needs independent frame reading/writing, correlation and parent-call IDs, routing of replies and nested requests, a defined logical dispatcher, and completion/error/cancellation semantics. A single RPC reader that runs plugin callbacks cannot also read the reply awaited by those callbacks.

Never hold a Rust engine lock, GPUI entity update borrow, managed object-table lock, or output lock across arbitrary plugin code or a blocking IPC request. GPUI main-thread affinity must remain intact. CheckAccess must identify the managed UI execution context correctly; invoking a UI delegate inline on any worker is not a dispatcher implementation. Maintain separate semantics for synchronous Invoke/Send and asynchronous BeginInvoke/Post, including order, returned operation and exception propagation. Setting Application.Current to null merely makes ManagerBridge skip dispatch and does not establish compatibility.

Bound transport pressure without dropping reliable events, callbacks or completions. Coalesce rendering updates only where intermediate updates are unobservable; do not coalesce event-producing control changes. A timeout or helper crash is a failed operation, never a successful completion or a synthetic default property value.

### 4. A C# control object model is required

Unmodified plugins create CLR controls, attach event delegates and read their properties before and inside callbacks. Provide real managed control objects backed by GPUI nodes, not a compiler that rewrites plugin source. Preserve parent/child and content identity, property defaults/coercion, event sender/arguments, subscriptions and removal, control dispatcher access, and synchronous reads after writes. GPUI input must first update canonical managed control state, then invoke the matching event on its dispatcher. Programmatic changes must raise the events WPF would raise.

The GGG fixture requires UIElement, PluginViewBase, Panel/StackPanel.Children, TextBlock, CheckBox, Button, Slider, ComboBox.Items/SelectedIndex/SelectedItem, Thickness, HorizontalAlignment, Checked/Unchecked/Click/ValueChanged, and Dispatcher.BeginInvoke. Its ValueChanged handler synchronously reads slider.Value and updates a label. It relies on slider range, tick frequency, snapping, sizing and margins. Test real GPUI interactions, status updates and motion effects, including runtime changes and disposal; a static reconstruction screenshot cannot pass.

Companion XAML adds a separate contract: namespace/type resolution, DataContext inheritance, Binding and TwoWay updates, INotifyPropertyChanged, collection notifications, value converters, StaticResource/DynamicResource, styles/triggers, dependency properties, content/templates, Stylet action target and CanX guards, command/event arguments, and view attachment/Loaded notifications. The author's current sample additionally exercises MaterialDesign resources/icons and PluginViewBase toolbar/status dependency properties. Parsing XML into approximate widgets is insufficient.

Original Stylet binaries require Windows WPF assemblies; they cannot simply run against net9 on Linux. Decide explicitly how the native-compatible Stylet implementation and WPF compatibility types are built and resolved. CLR type identity includes assembly/load-context identity. A System.Windows namespace inside an arbitrary assembly does not satisfy a precompiled dependency expecting those types from WindowsDesktop assemblies. One canonical contract assembly must be shared with collectible plugin contexts; loading a second PluginBase or DeviceAxis makes assignability and generic action matching fail. Binary-only Windows plugins remain a separate, unproven obligation.

### 5. Actions, properties and settings must remain typed

PluginBase exposes synchronous and ValueTask action overloads through five arguments, gesture-aware registration, live AvailableActions/AvailableProperties and settings-builder delegates. Preserve argument type identity, nullability, action names, default factories, numeric coercion, labels/descriptions, item sources and their live-versus-copy behavior. These builders themselves create UI requirements; registration cannot discard their metadata.

Baseline ShortcutActionRunner.Invoke blocks even with invokeDirectly=false: it queues to its action thread and waits for completion. InvokeAsync awaits the same queue; direct calls run on the calling thread. A queued gesture sequence awaits each action before the next. Wrong typed manual actions can silently do nothing; property lookup/type errors can throw. Do not replace all of these with fire-and-forget or automatic JSON type coercion. GGG's awaited Axis::Value::Set call completes when the action has been applied, not when the physical timed move finishes.

Nested queued action deadlocks are a known later fix (1.34 forces nested actions direct). Record baseline and upgraded behavior explicitly instead of conflating them. Preserve original exception boundaries where applicable; avoid introducing blanket success after failures. Helper process/transport errors need separate diagnostics from plugin compile errors, plugin callback errors and missing action behavior.

Settings require Newtonsoft JObject semantics and JsonProperty opt-in, derived overrides, retained unrelated keys and correct read/load/save order. Original serialization can pin plugin types in Newtonsoft caches (PluginBase comments acknowledge this). Reusing a process-wide resolver cache is an unload risk. Store companion configuration in the writable plugin directory or a defined compatible writable mapping; ManagerBridge probes both AppContext.BaseDirectory/Plugins and current-directory/Plugins for managerbridge.json. Nix store installation cannot be used as that writable directory.

### 6. Compilation and unload need their own acceptance matrix

Match source decoding for UTF8/16/32 BOMs, generated global usings, original source paths and embedded source/PDB diagnostics. Baseline uses regular C# compilation and the comment directive `//#r "assembly or path"`; it does not use the latest `#:plugin` discovery or `#:reference` syntax. Source syntax/class/constructor recognition and exported PluginBase subtype selection need versioned tests, including negative cases. Runtime Roslyn compilation does not automatically apply the app's Fody weaving to plugin source.

The original reference cache is initialized once from already loaded assemblies. A minimal helper loads fewer assemblies than the original application, so copying this method changes which unmodified plugins compile. Define and pin the equivalent reference surface, explicit directive resolution order, relative plugin paths, external dependencies and load-context policy. GGG explicitly references HttpListener and WebSockets. ManagerBridge deliberately uses TcpListener because HttpListener was not implicitly loaded in the original process.

Compiler creation/binding runs on the UI thread before dependency injection and InternalInitialize. Baseline CreateView takes precedence over companion XAML, and the result must derive from PluginViewBase. Do not reorder these stages casually. Serialize/coalesce watcher generations so a removed or replaced file cannot install a stale compilation result. Cover companion-XAML creation/removal, rename, folder depth, repeated changes and a compile failure after a working generation.

On stop, detach subscriptions/bindings/events and dispatcher work, invalidate action registrations, cancel owned work, await it without blocking the UI work it still needs, dispose settings/metadata references and release the entire plugin generation. Original code has known disposal issues later fixed; reproducing source text alone does not provide reliable cleanup. External plugins can start work outside StartTask: ManagerBridge uses untracked per-client Task.Run operations. Cancel/settle those before claiming unload, and do not assume every plugin obeys the helper's owned-task list.

AssemblyLoadContext.Unload only initiates cooperative unloading. Verify with weak references after dropping delegates, generic caches, exceptions, type metadata, view models, event sources, handle-table entries and pending dispatcher callbacks. Never use helper process restart as evidence that collectible plugin unloading works. Never claim forced thread termination. If a plugin fails to settle, report it and retain FAIL rather than blocking the entire application indefinitely.

Stylet Screen contributes inherited behavior beyond SetAndNotify: IsActive/ScreenState, guarded transitions, initial activation once per view lifetime, deactivation before close, View attachment and OnViewLoaded, Parent/RequestClose, validation and dispatched notifications. Preserve SetAndNotify's EqualityComparer<T>.Default behavior and configurable PropertyChangedDispatcher. ObservableConcurrentCollection captures SynchronizationContext and sends collection events synchronously; a no-op synchronization shim changes both thread and reentrancy semantics.

## External fixtures inspected

### ManagerBridge

External directory: `/tmp/mfp-external-plugins/manager-bridge`. Repository: https://github.com/Enderbeacon/funscript-manager . Pinned commit: `9051befc52878eb0b02891bc4229ed76c8c8d2b3`; source: https://raw.githubusercontent.com/Enderbeacon/funscript-manager/9051befc52878eb0b02891bc4229ed76c8c8d2b3/resources/mfp-plugin/ManagerBridge.cs . Discovery: https://discuss.eroscripts.com/t/338101 . AGPL source remains external; no source copied into the MIT application.

Contracts: cancellable TcpListener service; HTTP ping/load/clear; FunscriptReader.Default.FromPath; ChangeScriptMessage and MediaChangePathMessage; managed dispatcher Invoke; canonical DeviceAxis and IScriptResource; mutation of PostScriptSearchMessage.Scripts. It compares scoped file paths using .NET path semantics and probes plugin-relative configuration locations.

Its comments assume PostScriptSearch mutation precedes application. That is a 1.33.5+ behavior, not the preserved public 1.32.1 order. A successful later-profile run cannot be credited as baseline equivalence. First establish its actual baseline behavior with original bytes, then compare the same behavior on the port; later test the improved version contract separately.

### GGG Rhythm Bridge

Discovery: https://discuss.eroscripts.com/t/341863 . Public download: https://mega.nz/folder/bxFHVI4Q#vkfY8YRCsgqr5zkXcBJ55g . Anonymous Mega API enumeration and download succeeded. Only `GggRhythmBridge.cs` and `README_EN.md` were downloaded; no game executable, game resource pack, credentials or external messages were used.

External directory: `/tmp/mfp-external-plugins/ggg-bridge`. Mega file handle `K91xHA5L`, filename `GggRhythmBridge.cs`, length 42556 bytes, SHA256 `aa4813ec6c540ef155bbbeb1ee86ded6489245fe99cf952d021f8bd71e076996`. README length 2817 bytes, SHA256 `b39515fa1c52546f6ad9981cb384e78db371b247651223b85adb66b1a0fc8cce`. These immutable content hashes pin the inspected bytes; the public folder itself can change.

Source header and README explicitly target MultiFunPlayer 1.32.1. No license declaration appears in either downloaded file; rights/redistribution remain unspecified. Keep both external and do not infer MIT from public download availability or upstream MultiFunPlayer's license. No execution has occurred.

The plugin creates a PluginViewBase around a control tree in CreateView (lines 210–257); it uses ordinary C# event lambdas and Dispatcher.BeginInvoke (896–905). OnInitialize starts two HttpListener/WebSocket listeners on loopback ports 18766/18767 and a motion task. Motion reads Axis::Value and awaits Axis::Value::Set. Testing its own buttons and synthetic loopback note/instruction messages can exercise real plugin behavior without the paid game; that is plugin integration evidence, not evidence of full game integration.

The README mentions automatic home disabling/restoration and an associated checkbox, but those are absent from the inspected source. Use source/runtime evidence rather than README claims as this fixture's expected contract. The fixture does not validate companion XAML, action registration, settings persistence or mutable search dictionaries; use separate unmodified fixtures and controlled contract probes for those areas.

## Required first evidence before any compatibility acceptance

1. Compile both pinned original sources in the native helper unchanged, with recorded reference set, compiler version and source hashes. Capture real errors rather than fixing the fixtures and calling them unmodified.
2. Prove ManagerBridge HTTP load/clear, dispatcher invocation and post-search mutation/identity against an actual version-correct reference run. Include overlapping media searches and two subscribers that observe each other's mutations.
3. Render and interact with unmodified GGG's actual GPUI-backed control objects: toggle enabled, select each note, operate both sliders and instruction buttons, observe async status, exercise both WebSocket connections, compare resulting typed actions and TCode output.
4. Test nested bidirectional calls and synchronous/async dispatcher completion without deadlock; include a callback that invokes an action which publishes a message back to that same plugin and one other plugin.
5. Prove activation/settings/start/stop ordering, exceptions at each stage, recompilation during queued work, cancellation with connected clients, action cleanup and weak-reference unload without a process restart.
6. Add a companion-XAML fixture with binding, resources, styles and action guards. Pass source- and runtime-matched visual/interaction comparisons; no migrated fixture or fabricated controls can substitute.

Overall compatibility and first-commit acceptance remain **FAIL**. This report grants no requirement waiver.

## Primary references

- Preserved source: `reference/upstream/Source/MultiFunPlayer/Plugin/{PluginBase,PluginCompiler,PluginContainer,PluginManager}.cs`, `Plugin/PluginViewBase.xaml.cs`, `Common/{Messages,DeviceAxis,KeyframeCollection,ObservableConcurrentCollection}.cs`, `Script/IScriptResource.cs`, `Script/Repository/ScriptRepositoryManager.cs`, `Shortcut/{IShortcutActionRunner,IShortcutAction,IShortcutSettingBuilder}.cs`, `Property/{IPropertyManager,IPropertyDelegate}.cs`.
- Stylet1.3.7: https://github.com/canton7/Stylet/tree/v1.3.7 ; `Screen.cs`, `Execute.cs`, `PropertyChangedBase.cs`, `EventAggregator.cs`, `ViewManager.cs` inspected locally at the tag above.
- Later ordering/lifecycle changes: https://www.patreon.com/yoooi/posts/multifunplayer-122740969 and https://www.patreon.com/yoooi/posts/multifunplayer-6-152637601 .
- Current author plugin examples: https://gist.github.com/Yoooi0/a5976f75574e09cc683aec01a1df804c .
- Cooperative unload constraints: https://learn.microsoft.com/en-us/dotnet/standard/assembly/unloadability .
- WPF dispatcher affinity/completion semantics: https://learn.microsoft.com/en-us/dotnet/desktop/wpf/advanced/threading-model .
