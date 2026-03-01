using System.Collections;

#pragma warning disable IDE0130 // Existing plugin sources bind this namespace.
namespace MultiFunPlayer.Common;

/// <summary>One normalized script sample at a position in seconds.</summary>
public sealed record Keyframe(double Position, double Value);

/// <summary>Ordered script samples. The first sample at a timestamp wins.</summary>
public sealed class KeyframeCollection : IReadOnlyList<Keyframe>
{
    private static readonly IComparer<Keyframe> PositionComparer =
        Comparer<Keyframe>.Create((left, right) => left.Position.CompareTo(right.Position));
    private readonly List<Keyframe> _items;

    /// <summary>Creates an empty collection.</summary>
    public KeyframeCollection() : this(0) { }

    /// <summary>Creates an empty collection with the supplied initial capacity.</summary>
    public KeyframeCollection(int capacity) => _items = new List<Keyframe>(capacity);

    /// <summary>Creates a collection from samples in any order.</summary>
    public KeyframeCollection(IEnumerable<Keyframe> frames) =>
        _items = [.. frames.Order(PositionComparer).DistinctBy(frame => frame.Position)];

    /// <inheritdoc />
    public int Count => _items.Count;

    /// <inheritdoc />
    public Keyframe this[int index] => _items[index];

    /// <summary>Inserts a sample while preserving time order.</summary>
    public void Add(Keyframe keyframe)
    {
        ArgumentNullException.ThrowIfNull(keyframe);
        var index = _items.BinarySearch(keyframe, PositionComparer);
        if (index < 0 || double.IsNaN(keyframe.Position))
        {
            _items.Insert(index < 0 ? ~index : index, keyframe);
        }
    }

    /// <summary>Inserts a sample at a position in seconds.</summary>
    public void Add(double position, double value) => Add(new Keyframe(position, value));

    /// <summary>Inserts a sample at a time position.</summary>
    public void Add(TimeSpan position, double value) => Add(position.TotalSeconds, value);

    /// <inheritdoc />
    public IEnumerator<Keyframe> GetEnumerator() => _items.GetEnumerator();

    IEnumerator IEnumerable.GetEnumerator() => GetEnumerator();
}
