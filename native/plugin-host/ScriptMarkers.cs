using System.Collections;

#pragma warning disable IDE0130 // Existing plugin sources bind this namespace.
namespace MultiFunPlayer.Script;

/// <summary>A named interval in seconds.</summary>
public sealed record Chapter(string? Name, double StartPosition, double EndPosition);

/// <summary>A named position in seconds.</summary>
public sealed record Bookmark(string? Name, double Position);

/// <summary>Ordered script chapters.</summary>
public sealed class ChapterCollection : IReadOnlyList<Chapter>
{
    private readonly List<Chapter> _items = [];

    /// <summary>Creates an empty collection.</summary>
    public ChapterCollection() { }

    /// <summary>Creates a collection from named intervals.</summary>
    public ChapterCollection(IEnumerable<Chapter> chapters)
    {
        foreach (var chapter in chapters)
        {
            Add(chapter);
        }
    }

    /// <summary>Inserts an interval, trimming overlaps at its edges.</summary>
    public bool Add(Chapter chapter)
    {
        ArgumentNullException.ThrowIfNull(chapter);
        var (name, start, end) = chapter;
        if (start > end)
        {
            (start, end) = (end, start);
        }
        if (_items.Any(item => item.StartPosition >= start && item.EndPosition <= end))
        {
            return false;
        }
        var from = _items.Find(item => start >= item.StartPosition && start <= item.EndPosition);
        var to = _items.Find(item => end >= item.StartPosition && end <= item.EndPosition);
        if (from is not null && ReferenceEquals(from, to))
        {
            return false;
        }
        start = from?.EndPosition ?? start;
        end = to?.StartPosition ?? end;
        var index = _items.FindIndex(item => item.StartPosition >= start);
        _items.Insert(index < 0 ? _items.Count : index, new Chapter(name, start, end));
        return true;
    }

    /// <inheritdoc />
    public int Count => _items.Count;

    /// <inheritdoc />
    public Chapter this[int index] => _items[index];

    /// <inheritdoc />
    public IEnumerator<Chapter> GetEnumerator() => _items.GetEnumerator();

    IEnumerator IEnumerable.GetEnumerator() => GetEnumerator();
}

/// <summary>Ordered script bookmarks.</summary>
/// <remarks>Creates a collection from named positions.</remarks>
public sealed class BookmarkCollection(IEnumerable<Bookmark> bookmarks) : IReadOnlyList<Bookmark>
{
    private readonly List<Bookmark> _items = [.. bookmarks.OrderBy(bookmark => bookmark.Position)];

    /// <summary>Creates an empty collection.</summary>
    public BookmarkCollection() : this([]) { }

    /// <inheritdoc />
    public int Count => _items.Count;

    /// <inheritdoc />
    public Bookmark this[int index] => _items[index];

    /// <inheritdoc />
    public IEnumerator<Bookmark> GetEnumerator() => _items.GetEnumerator();

    IEnumerator IEnumerable.GetEnumerator() => GetEnumerator();
}
