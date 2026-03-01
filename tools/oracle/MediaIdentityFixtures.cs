using MultiFunPlayer.MediaSource.MediaResource;

internal static class MediaIdentityFixtures
{
    private sealed record Context(int Id);
    private static int[] Units(string value) => value?.Select(unit => (int)unit).ToArray();
    private static object Snapshot(MediaResourceInfo value) => new
    {
        Type = (int)value.PathType, value.ModifiedPath, value.OriginalPath,
        value.Source, value.Name, Context = (value.Context as Context)?.Id,
        value.IsFile, value.IsUrl, value.IsModified, value.Path,
        ModifiedPathUnits = Units(value.ModifiedPath), OriginalPathUnits = Units(value.OriginalPath),
        SourceUnits = Units(value.Source), NameUnits = Units(value.Name), PathUnits = Units(value.Path)
    };

    internal static object Generate()
    {
        string[] texts = [null, "", "same", "Same", "a/b", "a\\b", "日本語", "á", "a\u0301", "quoted\"", "line\n", " ", "http://host/file", "file:///tmp/file",
            "\uD800", "\uD801", "\uDC00", "a\uD800b", "\uD800\uD800", "\uDC00\uD800", "\uDBFF\uDFFF", "\uD83D\uDE00", "\uFFFD", "\0"];
        int[] types = [int.MinValue, -1, 0, 1, 2, 42, int.MaxValue];
        var random = new Random(793821);
        MediaResourceInfo Next() => new(
            (MediaResourcePathType)types[random.Next(types.Length)],
            texts[random.Next(texts.Length)], texts[random.Next(texts.Length)],
            texts[random.Next(texts.Length)], texts[random.Next(texts.Length)],
            random.Next(3) == 0 ? null : new Context(random.Next(100)));
        var cases = new List<object>();
        for (var index = 0; index < 4096; index++)
        {
            var left = Next();
            var right = Next();
            if (index % 2 == 0) right = right with { Source = left.Source, Name = left.Name };
            if (index == 0)
            {
                left = left with { Source = "\uD800", Name = "same" };
                right = right with { Source = "\uD801", Name = "same" };
            }
            var clone = left with { };
            cases.Add(new {
                Left = Snapshot(left), Right = Snapshot(right), Equal = left.Equals(right),
                Clone = Snapshot(clone), SharedContext = ReferenceEquals(left.Context, clone.Context),
                EqualHash = !left.Equals(right) || left.GetHashCode() == right.GetHashCode()
            });
        }
        return cases;
    }
}
