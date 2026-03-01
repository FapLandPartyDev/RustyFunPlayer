using System.Collections.Frozen;
using System.Collections.Immutable;
using System.Diagnostics.CodeAnalysis;
using Rfp.PluginHost;

#pragma warning disable IDE0130 // Existing plugin sources bind this namespace.
namespace MultiFunPlayer.Common;

/// <summary>A configured motion axis.</summary>
public sealed class DeviceAxis
{
    private readonly int _index;
    private static FrozenDictionary<string, DeviceAxis> _names = FrozenDictionary<string, DeviceAxis>.Empty;

    private DeviceAxis(AxisDescription axis, int index)
    {
        Name = axis.Name;
        FriendlyName = axis.FriendlyName;
        DefaultValue = BitConverter.UInt64BitsToDouble(axis.DefaultValueBits);
        FunscriptNames = axis.FunscriptNames;
        _index = index;
    }

    /// <summary>The configured TCode identifier.</summary>
    public string Name { get; }

    /// <summary>The user-facing axis name.</summary>
    public string? FriendlyName { get; }

    /// <summary>The configured default value.</summary>
    public double DefaultValue { get; }

    /// <summary>Script names associated with this axis.</summary>
    public IReadOnlyList<string?>? FunscriptNames { get; }

    /// <summary>The active axes in configured order.</summary>
    public static ImmutableArray<DeviceAxis> All { get; private set; } = [];

    /// <summary>Returns the active axis with this exact name, if present.</summary>
    public static DeviceAxis? Parse(string name) => _names.GetValueOrDefault(name);

    /// <summary>Looks up an active axis by its exact name.</summary>
    public static bool TryParse(string name, [NotNullWhen(true)] out DeviceAxis? axis)
    {
        axis = Parse(name);
        return axis is not null;
    }

    /// <inheritdoc/>
    public override string ToString() => Name;

    /// <inheritdoc/>
    public override int GetHashCode() => _index;

    internal static void Initialize(AxisDescription[] axes)
    {
        All = [.. axes.Select((axis, index) => new DeviceAxis(axis, index))];
        _names = All.ToFrozenDictionary(axis => axis.Name, StringComparer.Ordinal);
    }
}
