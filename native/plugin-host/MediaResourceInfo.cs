#pragma warning disable IDE0130 // Existing plugin sources bind this namespace.
namespace MultiFunPlayer.MediaSource.MediaResource;

/// <summary>Distinguishes filesystem paths from URLs.</summary>
public enum MediaResourcePathType
{
    /// <summary>A URL.</summary>
    Url,

    /// <summary>A filesystem path.</summary>
    File,
}

/// <summary>The path and matching information for a media resource.</summary>
public sealed record MediaResourceInfo(MediaResourcePathType PathType, string? ModifiedPath,
    string? OriginalPath, string? Source, string? Name, object? Context)
{
    /// <summary>Indicates a filesystem path.</summary>
    public bool IsFile => PathType == MediaResourcePathType.File;

    /// <summary>Indicates a network or application URL.</summary>
    public bool IsUrl => PathType == MediaResourcePathType.Url;

    /// <summary>Indicates that a media path rule was applied.</summary>
    public bool IsModified => ModifiedPath is not null;

    /// <summary>The path after applying any media path rule.</summary>
    public string? Path => ModifiedPath ?? OriginalPath;
}
