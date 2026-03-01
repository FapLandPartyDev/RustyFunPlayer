#pragma warning disable IDE0130 // Existing plugin sources bind this namespace.
namespace MultiFunPlayer.Input;

/// <summary>Data supplied by a shortcut gesture.</summary>
public interface IInputGestureData;

/// <summary>A gesture with no additional values.</summary>
public interface IEmptyInputGestureData : IInputGestureData;

/// <summary>A toggle gesture with its current and initial state.</summary>
public interface IToggleInputGestureData : IInputGestureData
{
    /// <summary>The state after the gesture.</summary>
    bool State { get; }

    /// <summary>Whether this is the first reported state.</summary>
    bool IsInitialState { get; }
}

/// <summary>An absolute axis position or a relative movement.</summary>
public interface IAxisInputGestureData : IInputGestureData
{
    /// <summary>The normalized absolute position or signed relative movement.</summary>
    double ValueOrDelta { get; }

    /// <summary>The time interval in seconds.</summary>
    double DeltaTime { get; }

    /// <summary>Whether the gesture supplies an absolute position.</summary>
    bool IsAbsolute { get; }

    /// <summary>Whether the gesture supplies a relative movement.</summary>
    bool IsRelative => !IsAbsolute;

    /// <summary>Applies the position or scaled movement to a current value.</summary>
    double ApplyTo(double value, double deltaModifier = 1);
}

internal sealed record EmptyInputGestureData : IEmptyInputGestureData
{
    internal static readonly EmptyInputGestureData Default = new();
}

internal sealed record ToggleInputGestureData(bool State, bool IsInitialState) : IToggleInputGestureData;

internal sealed record AxisInputGestureData(double ValueOrDelta, double DeltaTime, bool IsAbsolute) : IAxisInputGestureData
{
    public double ApplyTo(double value, double deltaModifier = 1) =>
        IsAbsolute ? ValueOrDelta : value + ValueOrDelta * deltaModifier;
}
