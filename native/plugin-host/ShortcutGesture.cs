using System.Text.Json.Serialization;
using MultiFunPlayer.Input;

namespace Rfp.PluginHost;

[JsonPolymorphic(TypeDiscriminatorPropertyName = "kind")]
[JsonDerivedType(typeof(EmptyShortcutGesture), "empty")]
[JsonDerivedType(typeof(ToggleShortcutGesture), "toggle")]
[JsonDerivedType(typeof(AxisShortcutGesture), "axis")]
internal abstract record ShortcutGesture
{
    internal abstract IInputGestureData ToGestureData();
}

internal sealed record EmptyShortcutGesture : ShortcutGesture
{
    internal override IInputGestureData ToGestureData() => EmptyInputGestureData.Default;
}

internal sealed record ToggleShortcutGesture([property: JsonRequired] bool State,
    [property: JsonRequired] bool IsInitialState) : ShortcutGesture
{
    internal override IInputGestureData ToGestureData() => new ToggleInputGestureData(State, IsInitialState);
}

internal sealed record AxisShortcutGesture([property: JsonRequired] ulong ValueOrDeltaBits,
    [property: JsonRequired] ulong DeltaTimeBits, [property: JsonRequired] bool IsAbsolute) : ShortcutGesture
{
    internal override IInputGestureData ToGestureData() => new AxisInputGestureData(
        BitConverter.UInt64BitsToDouble(ValueOrDeltaBits), BitConverter.UInt64BitsToDouble(DeltaTimeBits), IsAbsolute);
}

internal sealed record ShortcutRequest(string Name, [property: JsonRequired] double? Value, ShortcutGesture? Gesture);
