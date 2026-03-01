# Independent managed companion three-state checkbox review

**Scoped pass.** Exact native GPUI ELF `7516f557823f1684ea712f7ccb5f4d2da91bfcb3f1a05131a8be3982557d90db` and .NET 10 helper `e98d284e5b153a655d823b527143b10474cedeea1081cff318317f7d59e053a6` matched their frozen digests. The launcher matched as well. All 14 frozen sources were reconstructed from base `54d377d` and the candidate patch and matched the source manifest. The maintained GUI test changed in the working tree for coordinate calibration. Its earlier live checksum mismatch and exact reconstruction are both recorded. This review made only scratch edits.

WPF 9 uses the three-state cycle true → null → false → true. An ordinary two-state toggle skips null from true, while a property set to null externally moves to false on its next click. Mouse and keyboard activation share the framework behavior. [WPF 9 ToggleButton](https://github.com/dotnet/wpf/blob/v9.0.0/src/Microsoft.DotNet.Wpf/src/PresentationFramework/System/Windows/Controls/Primitives/ToggleButton.cs#L312-L323)

## Native GPUI and real C# setters

Two controls on one nullable C# property began checked. Clicking the three-state control wrote null and both painted mixed dashes. Native focused Space wrote false and both painted empty boxes. A further click wrote true and both redrew checks. Clicking the two-state sibling from that shared true wrote false directly. A managed toolbar action wrote null, repainted both mixed marks, and the subsequent two-state click wrote false. An independent ordinary Boolean checkbox still responded to pointer and Space. A separate three-state property's setter received null and deliberately discarded it. The visual retained the getter's checked state. The exact observed setter order and expanded crops of the two checked, mixed and empty marks are in `native-retry/`.

The first GUI fixture used incorrect widget spacing. Its archived screenshot shows the actual 15-pixel rows. The calibrated retry used the same exact ELF/helper pair and exited normally.

## Independent helper protocol and compatibility

A local two-channel framed peer called the real native .NET 10.0.15 helper with view access. The optional `threeState` descriptor appeared only for the declared three-state widgets. The legacy two-state `plugin.view-toggle-checkbox` name and string argument remained intact and produced its original transition. The new cycle method used the same string shape and wrote the expected values. The application received exactly the authoritative property readback, including null and the still-true getter after the fixture setter discarded its null request.

The helper returned false with zero update callbacks for a two-state gesture on a three-state-only binding, a cycle on a Boolean/two-state-only binding, a text-only property and an unknown binding. A non-string gesture payload was rejected with code -32602. The helper also rejected a three-state declaration bound to a non-nullable Boolean and an invalid IsThreeState value. It then shut down normally. See `protocol-wire.json` and `protocol-helper.log`.

My exact candidate also ran the independently hash-checked unchanged author companion with real mpv and Serial. Its maintained SR6 replay accepted 19,284 commands. See `author-maintained/`.

This review covers declarative direct writable bool and nullable bool, their two-way value display and action routing, and three-state input only on nullable properties. Dynamic WPF markup, programmatically created views, installed NixOS, physical peripherals and matched Windows runtime styling remain outside this scope.
