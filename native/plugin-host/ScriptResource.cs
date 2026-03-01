using MultiFunPlayer.Common;

#pragma warning disable IDE0130 // Existing plugin sources bind this namespace.
namespace MultiFunPlayer.Script;

/// <summary>Identity of an assigned script exposed to a managed plugin.</summary>
public interface IScriptResource
{
    /// <summary>The display name reported by the script reader.</summary>
    string? Name { get; }

    /// <summary>The path or repository that supplied the script.</summary>
    string? Source { get; }

    /// <summary>Samples supplied by the script.</summary>
    KeyframeCollection? Keyframes { get; }

    /// <summary>Named intervals in the script.</summary>
    ChapterCollection? Chapters { get; }

    /// <summary>Named positions in the script.</summary>
    BookmarkCollection? Bookmarks { get; }
}

/// <summary>A script assigned from a file or repository.</summary>
public record ScriptResource(string? Name, string? Source) : IScriptResource
{
    /// <summary>Creates an unnamed script resource.</summary>
    public ScriptResource() : this(null, null) { }

    /// <summary>Creates a resource with the supplied collections.</summary>
    public ScriptResource(string? name, string? source, KeyframeCollection? keyframes,
        ChapterCollection? chapters, BookmarkCollection? bookmarks) : this(name, source)
    {
        Keyframes = keyframes;
        Chapters = chapters;
        Bookmarks = bookmarks;
    }

    /// <inheritdoc />
    public virtual KeyframeCollection? Keyframes { get; init; }

    /// <inheritdoc />
    public virtual ChapterCollection? Chapters { get; init; }

    /// <inheritdoc />
    public virtual BookmarkCollection? Bookmarks { get; init; }
}

/// <summary>A script assignment inherited from another configured axis.</summary>
public sealed record LinkedScriptResource : ScriptResource
{
    /// <summary>Shares the name and source of the supplied script assignment.</summary>
    public LinkedScriptResource(IScriptResource linked) : base(linked.Name, linked.Source, linked.Keyframes, linked.Chapters, linked.Bookmarks) { }
}
