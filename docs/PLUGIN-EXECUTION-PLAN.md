# Native plugin execution and historical compatibility review

The packaged Linux application starts the .NET 10 helper directly. Verified workflows include the author's unchanged lifecycle, shortcut and companion view examples and the independently reviewed EroScripts script-link plugin. Portable plugin contracts, GPUI rendering of companion views, and their dependent Linux workflows remain release requirements. Plugins requiring the WindowsDesktop runtime or a Windows-only dependency are outside the Linux release scope. [Current compatibility and evidence](PLUGIN-COMPATIBILITY.md) · [Nix helper package](../nix/plugin-host.nix)

## Historical public 1.32.1 compatibility review

The initial audit below records the earlier runtime and packaging state and the Windows-specific fixtures it examined.

The next real execution target should be the unchanged ManagerBridge source at pinned commit9051befc52878eb0b02891bc4229ed76c8c8d2b3, SHA256c8053b02a2a6ca87e0c5f8f48e871362b3321d51800957e13d79be8da85274e8. Its first useful end-to-end slice is compile/load/start → owned loopback /ping → /clear → synchronous ChangeScriptMessage → Rust owner applied acknowledgement → stop/unload. Then extend the same unchanged instance through /load and PostScriptSearch mutation. GGG is the next view/control target; it adds substantially more dependencies and nondeterministic timed motion.

This is a plan, not passing plugin evidence. No plugin was compiled, loaded or executed in this review. Only trusted PE metadata inspection ran. Current production capabilities contain runtime-control only; the helper has no Roslyn/API assembly references, managed plugin instances, service injection, dispatcher, object table or plugin call owner. Both C# and Rust control loops deliberately process requests sequentially and cannot be reused as blocking callback executors.

A dependency correction must precede new reference claims

The verified public1.32.1 framework-dependent archive at /tmp/rfp-axis-control-review/original-release.zip has SHA25696018fc98d1c49f9ba6731691c2c05dde789cefe4e2473a5fb77837b4a5e13f2. Its MultiFunPlayer.dll SHA25617fe2172b49590e67f588f2a3fee7ffd23341bc8faa0866efeb983f6cfea292c matches the prior verified native Windows reference. Metadata was read directly from extracted bytes without loading Windows assemblies.

| Component | Actual package/product | CLR assembly identity |
| --- | --- | --- |
| MultiFunPlayer |1.32.1.36c08fb |MultiFunPlayer,1.32.1.0,unsigned |
| Roslyn Common/CSharp |4.14.0; product4.14.0-3.25262.10+8edf7bcd… |Microsoft.CodeAnalysis[.CSharp],4.14.0.0,31bf3856ad364e35 |
| Newtonsoft.Json |**13.0.4+4e13299d4b0ec96bd4df9954ef646bd2d1b5bf2a** |Newtonsoft.Json,13.0.0.0,30ad4fe6b2a6aeed |
| NLog |5.5.1+afa9a204… |NLog,5.0.0.0,5120e14c03d0593c |
| Stylet |1.3.7+6992976d1d567acfb832fc80085dbb5f894078e5 |Stylet,1.3.7.0,unsigned |
| Windows desktop types |runtimeconfig Microsoft.WindowsDesktop.App9.0.0 |PresentationCore/PresentationFramework/WindowsBase,9.0.0.0,31bf3856ad364e35 |

The upstream csproj specifies Newtonsoft.Json13.*, NLog5.*, Roslyn4.* and Stylet1.*. The shipped deps selects13.0.4; Buttplug.Net.NewtonsoftJson0.1.0-ci0094 also requires13.0.4. The historical oracle independently pinned13.0.3. Actual13.0.4 DLL SHA256a28c251dfe36d881e9e2462e171441b8b0ec156fe3f452602c9149b1b9efe05b differs from historical13.0.3 SHA25622c649f75fce5be7c7ccda8880473b634ef69ecf33f5d1ab8ad892caf47d5a07. AssemblyVersion alone cannot detect this discrepancy. Official13.0.4 notes include constructor parsing and reflection-factory changes. Historical reports/fixtures must remain attributed to13.0.3 until independently compared against the actual binary; do not relabel them.

Exact first-target API requirements

assembly-metadata.json contains decoded actual release signatures and assembly references. ManagerBridge needs these canonical managed types and real behavior:

| Surface | Members used by the unchanged source |
| --- | --- |
| PluginBase/Stylet.Screen |protected OnInitialize override; StartTask(Func<CancellationToken,Task>); HandleMessage(PostScriptSearchMessage); PublishMessage(ChangeScriptMessage/MediaChangePathMessage); inherited CreateView returning UIElement; genuine Screen Parent, display/lifecycle and Close behavior; InternalInitialize/InternalDispose and settings ordering |
| DeviceAxis |static TryParse(string,out DeviceAxis); canonical configured singleton objects; original names and identity |
| Reader/resources |FunscriptReader.Default; inherited AbstractScriptReader.FromPath(string); ScriptReaderResult.IsSuccess/Resource; IScriptResource and concrete original collection types, including mutable KeyframeCollection/ChapterCollection/BookmarkCollection |
| Messages |MediaChangePathMessage(string); ChangeScriptMessage(DeviceAxis,IScriptResource), exposing IReadOnlyDictionary; PostScriptSearchMessage(MediaResourceInfo,Dictionary<DeviceAxis,IScriptResource>) with that same mutable dictionary; MediaResourceInfo.Path/OriginalPath |
| WPF |Application.Current; Application.Dispatcher; Dispatcher.CheckAccess(); Dispatcher.Invoke(Action). The namespace import System.Windows.Threading must also bind. UIElement's actual signature scope is PresentationCore. |
| Libraries/BCL |Newtonsoft JObject/JArray/JProperty parsing/casts/enumeration; NLog Logger methods; File/FileInfo/Path; TcpListener/TcpClient/NetworkStream; encoding, cancellation, tasks and standard collections |

The source does not override CreateView, expose JsonProperty settings, register actions or read properties. That reduces exercised behavior, not the original compiler's required type surface or injection lifecycle. Original PluginCompiler injects EventAggregator, ShortcutManager, ShortcutActionRunner and PropertyManager. Wire real services, or keep load explicitly blocked; no null injection, empty registry substitutes or silent no-op providers. A compile-only result must not be labeled successful plugin loading.

Use one canonical shared contract assembly/instance set across collectible plugin contexts. Preserve the actual original MultiFunPlayer identity for the managed API, with the native-compatible Stylet/WPF contract implementation kept explicit. A System.Windows namespace in an arbitrary assembly is not binary compatibility with existing WindowsDesktop references. Source-only first-target success cannot approve binary-only //#r dependencies. Original Stylet is a WPF-dependent Windows binary; it cannot supply a Linux dispatcher by being copied next to the helper. Reimplementing its required native-backed behavior needs independent tests, including released woven PluginBase property notifications. Runtime-compiled plugin sources themselves are not Fody-woven by the original compiler.

Compilation must preserve the baseline

Keep Roslyn4.14.0, regular C# source, original generated global usings, class/constructor discovery, exported subtype selection, assembly name Plugin_<filename>, Release unless debugger-attached, warning level4 without making user warnings errors, original source path and embedded portable PDB text. Preserve UTF8/16/32 BOM handling and //#r resolution order: assembly name, path relative to plugin file, then supplied path. Do not use later #:plugin/#:reference syntax as the baseline. ManagerBridge has no //#r directives; GGG explicitly requests System.Net.HttpListener and System.Net.WebSockets.

ReferenceCache snapshots already loaded assemblies once. Loading every trusted platform assembly is a different compile surface. Capture the actual first-compile manifest from the real Windows process, including file/assembly identities and hashes; deps/PE references alone do not prove what was loaded. An isolated controlled observer can inspect the already-created private cache after a genuine original compile, but it must not load dependencies before that first compile and change the result. Preserve relative resolution and dependency sharing. Current .NET10 transport health does not establish plugin behavior parity against the original .NET9 process.

Required runtime execution structure

Use an independent framed reader/writer and correlation registry, with a separate reentrant call owner and logical managed UI dispatcher. A managed call awaiting Rust must still permit nested Rust→managed callbacks and dispatcher work needed to finish that call. Do not hold a GPUI entity borrow, engine lock, writer lock or object-table lock across plugin code. Application.Current must exist; returning null to bypass ManagerBridge's Invoke path is not compatibility. CheckAccess must be true on the managed dispatcher and false on the listener task; Invoke must finish only after the delegate and its synchronous nested work finish.

The managed EventAggregator owns the original handler snapshot and subscriber order. Represent the Rust core as a synchronous subscriber proxy in that same order. A separate phase sending to Rust before/after all managed subscribers breaks nested ScriptChanged publication and retained message identity. PluginBase runs synchronous handler first, then waits for its ValueTask handler, preserving original exception/cancellation boundaries. Baseline dispatch does not invoke its declared MediaReset/PreScriptSearch override hooks.

Keep canonical session DeviceAxis objects, messages, dictionaries, resources and nested collections. PostScriptSearch.Scripts is a real Dictionary: ManagerBridge directly Remove/indexer-assigns it. All subscribers and retained references must see the same instance and prior mutations. Keep doubles as exact bits and strings as rawUTF16 when crossing IPC; generic JSON values are insufficient for lossless CLR object identity. The transport needs ownership/generation and failure/cancellation semantics before adding a plugin execute method.

Do not invalidate all objects produced by a stopped plugin. ManagerBridge's assigned default ScriptResource is a canonical host type and must remain in the engine after the plugin stops. Plugin instance/delegates belong to its generation; DeviceAxis belongs to the session; engine-retained host resources can outlive the producer. A plugin-defined resource type legitimately prevents cooperative unload while retained. No process restart can prove collectible unloading.

Deterministic acceptance cases for this first target

| Stage | Required evidence and failure conditions |
| --- | --- |
| Pins/compiler |Source bytes unchanged; full API/reference/runtime manifest; actual compile diagnostics; no source rewriting or empty API stubs. Negative compiler controls for constructor/class/qualified-base/directive/BOM behavior remain separate from the real fixture. |
| View/lifecycle |CreateView runs through the original UI-dispatch stage and returns null with no companion XAML. Inject services before InternalInitialize; subscribe before OnInitialize; mark Running before settings loading. Saving precedes Close then InternalDispose in1.32.1. |
| Owned loopback start |Install fixture/config only under an owned writable temporary Plugins directory; configure a test port via managerbridge.json; wait for actual /ping because StartTask is asynchronous. Run with all physical outputs disconnected or captured by existing emulators. |
| Clear |POST /clear for L0/R0 plus unknown axis: valid axes publish null ChangeScript messages in input order, unknown axis does nothing. HTTP success must follow Rust owner application and synchronous nested callbacks, not just queueing. Empty/omitted axes clear nothing. |
| Load |Owned single-axis file loads via the real reader path and yields exact resource bits/identity. Multi-axis file can have IsSuccess=true but Resource=null; ManagerBridge must not be enhanced to assign Resources. Missing/blank/null paths warn/return without immediate publication. |
| Remembered state |A null/blank /load script records a future clear but does not immediately clear an existing axis. /clear clears immediately. New nonblank scope resets prior desired/cleared sets; blank scope leaves existing scope unchanged. |
| Final-version order | Implement the current repository/search/application order and .NET 10 plugin API directly. Preserve 1.32.1 observations as reference; retain legacy order only for a real supported plugin dependency. No obsolete intermediate phase is required. |
| Reentrancy |Worker→Dispatcher.Invoke→Publish ChangeScript→Rust owner→ScriptChanged→managed subscriber→nested request must complete without lock/borrow deadlock, preserving the same axis/resource/message objects and exception boundaries. |
| Identity |Two subscribers retain one search dictionary; modifications remain observable later. Linked resources share collections; independently read resources remain distinct. Stop keeps assigned host resources alive. Test retained references, late callbacks and stale plugin-generation calls. |
| Stop/unload |Cancel while accepting, with a partially received client, and during synchronous dispatch. ManagerBridge's per-client Task.Run is untracked by PluginBase: prove settling/weak-reference unloading, preserving actual baseline races instead of claiming stronger behavior without a version decision. Release service/event/dispatcher/object-table roots; process exit alone is not unload proof. |
| Packaging |Nix package includes the helper, reviewed runtime/managed dependencies and license notices; executable lookup works without developer environment variables. Keep plugin/config directories writable outside the Nix store; preserve ManagerBridge's AppContext.BaseDirectory/Plugins then CurrentDirectory/Plugins search order through real paths. |

Nix packaging currently contains no dotnet/helper payload or wrapper path, and the GPUI app has no plugin observers/host integration. These are blockers, not transport test failures.

GGG next-stage obligations

The pinned42556-byte GggRhythmBridge.cs SHA256aa4813ec6c540ef155bbbeb1ee86ded6489245fe99cf952d021f8bd71e076996 explicitly targets1.32.1. It caches L0/R0/R1/R2 during static initialization, so initialize all canonical axes before instance/type activation. Its real CreateView requires PluginViewBase, StackPanel/Panel.Children, TextBlock, CheckBox, Slider, ComboBox, Button, Thickness and alignment/margins; changes must raise correct events and synchronous readback. Status updates use Dispatcher.BeginInvoke. It starts two loopback HttpListener/WebSocket servers and a timed motion task, reads Axis::Value and awaits typed Axis::Value::Set(DeviceAxis,double,double). It needs GPUI-backed control objects and action/property semantics before execution can pass. Its README's auto-home feature is absent from these pinned source bytes; do not implement README-only behavior as the oracle.

Licensing/provenance limits

Manager repository metadata currently declares AGPL-3.0; the pinned commit's tree contains no license file, while current main has one. Retain the existing restricted external-fixture treatment; no source or compiled fixture enters the MIT product. GGG's downloaded source/README contain no license grant; keep them external as well. This report copies neither plugin into production and infers no MIT rights.

Historical full plugin/WPF/product acceptance remains FAIL/open. Tested scoped commits are authorized before full parity; this report does not block unrelated milestone commits.


Packaging and evidence gates remain mandatory: ship the native helper plus its supported.NET runtime through the Nix package, use a writable user-owned Plugins/config directory rather than the Nix store, retain locked compiler/API dependencies and exact fixture hashes, and test Linux/NixOS startup with no Wine. Current native/plugin-host is absent from the Nix package source/install surface. ManagerBridge checks AppContext.BaseDirectory/Plugins then current-directory/Plugins for managerbridge.json; original PluginContainer separately uses <pluginname>.config.json beside the source. Keep these two settings files distinct. Run the unchanged fixture with an empty own settings file first, then test nonempty settings against the original Newtonsoft cache/unload behavior.

First-source success must not broaden advertised compatibility to arbitrary WPF, companion XAML, binary-only dependencies or the full plugin API. Keep the fixture outside the MIT application/source distribution. GGG remains external/unknown-license; the Manager repository is currently labeledAGPL-3.0, while its pinned historical tree has no root license declaration. These facts do not authorize copying either source into the product.

Primary platform and identity references: [WPF project](https://github.com/dotnet/wpf/blob/main/README.md), [AssemblyLoadContext identity/version behavior](https://learn.microsoft.com/en-us/dotnet/core/dependency-loading/understanding-assemblyloadcontext), [cooperative unloading](https://learn.microsoft.com/en-us/dotnet/standard/assembly/unloadability). The actual13.0.4release records constructor and reflection changes in its [official release notes](https://github.com/JamesNK/Newtonsoft.Json/releases/tag/13.0.4).
