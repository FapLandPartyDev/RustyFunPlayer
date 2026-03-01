using System.Diagnostics.CodeAnalysis;
using Rfp.PluginHost;
using MultiFunPlayer.Common;

#pragma warning disable IDE0130 // Existing plugin sources bind this namespace.
namespace MultiFunPlayer.Script;

/// <summary>Reads a funscript with the native playback parser.</summary>
public sealed class FunscriptReader
{
    internal static ApplicationCalls? Application { private get; set; }

    /// <summary>The shared reader for this helper.</summary>
    public static FunscriptReader Default { get; } = new();

    /// <summary>Reads a script from a native path.</summary>
    public ScriptReaderResult FromPath(string path) => FromFileInfo(new FileInfo(path));

    /// <summary>Reads a script from a native file.</summary>
    [SuppressMessage("Performance", "CA1822:Mark members as static",
        Justification = "Existing plugins call the original instance method.")]
    public ScriptReaderResult FromFileInfo(FileInfo file)
    {
        ArgumentNullException.ThrowIfNull(file);
        return Application?.ReadFunscript(file.FullName)
            ?? throw new InvalidOperationException("Application script reader is unavailable");
    }
}

/// <summary>The single-axis or multi-axis resources read from a script.</summary>
public sealed class ScriptReaderResult
{
    internal ScriptReaderResult(string? name, string? source, IScriptResource? resource,
        Dictionary<DeviceAxis, IScriptResource>? resources)
    {
        Name = name;
        Source = source;
        Resource = resource;
        Resources = resources;
    }

    /// <summary>Creates a successful result for a single resource.</summary>
    public static ScriptReaderResult FromSuccess(string? name, string? source, IScriptResource resource) =>
        new(name, source, resource, null);

    /// <summary>Creates a successful result for a set of axes.</summary>
    public static ScriptReaderResult FromSuccess(string? name, string? source, Dictionary<DeviceAxis, IScriptResource> resources) =>
        new(name, source, null, resources);

    /// <summary>The name of the script.</summary>
    public string? Name { get; }

    /// <summary>The directory containing the script.</summary>
    public string? Source { get; }

    /// <summary>The resource for a single-axis script.</summary>
    public IScriptResource? Resource { get; }

    /// <summary>The resources provided by a multi-axis script.</summary>
    public Dictionary<DeviceAxis, IScriptResource>? Resources { get; }

    /// <summary>Indicates that the reader recognized the script.</summary>
    public bool IsSuccess => Resource is not null || Resources is not null;

    /// <summary>Indicates that the script supplied resources identified by axis.</summary>
    public bool IsMultiAxis => Resources?.Count > 0;
}

internal sealed record ReadScriptResource : ScriptResource
{
    private readonly Lazy<ScriptResource> _contents;

    internal ReadScriptResource(string? name, string? source, ulong handle, ApplicationCalls owner) : base(name, source)
    {
        Handle = handle;
        Owner = owner;
        _contents = new Lazy<ScriptResource>(() => Owner.ReadScriptData(Handle));
    }

    internal ulong Handle { get; }
    internal ApplicationCalls Owner { get; }

    public override KeyframeCollection? Keyframes { get => _contents.Value.Keyframes; init => throw new NotSupportedException(); }
    public override ChapterCollection? Chapters { get => _contents.Value.Chapters; init => throw new NotSupportedException(); }
    public override BookmarkCollection? Bookmarks { get => _contents.Value.Bookmarks; init => throw new NotSupportedException(); }
}
