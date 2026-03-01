using MultiFunPlayer.MediaSource.MediaResource;
using MultiFunPlayer.Script;

#pragma warning disable IDE0130 // Existing plugin sources bind this namespace.
namespace MultiFunPlayer.Common;

/// <summary>Assigns resources to axes, clearing axes that have a null resource.</summary>
public sealed record ChangeScriptMessage(IReadOnlyDictionary<DeviceAxis, IScriptResource?> Scripts)
{
    /// <summary>Assigns or clears one axis.</summary>
    public ChangeScriptMessage(DeviceAxis axis, IScriptResource? script)
        : this(new Dictionary<DeviceAxis, IScriptResource?> { [axis] = script }.AsReadOnly()) { }

    /// <summary>Assigns or clears each supplied axis.</summary>
    public ChangeScriptMessage(IEnumerable<DeviceAxis> axes, IScriptResource? script)
        : this(axes.ToDictionary(axis => axis, _ => script).AsReadOnly()) { }
}

/// <summary>Provides the repository's script results for a media resource.</summary>
public sealed record PostScriptSearchMessage(MediaResourceInfo? MediaResource, Dictionary<DeviceAxis, IScriptResource> Scripts);
