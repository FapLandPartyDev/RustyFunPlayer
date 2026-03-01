using System.Collections;
using System.Collections.Immutable;
using System.Reflection;
using System.Text.Json;
using MultiFunPlayer.Common;

// The actual unchanged DeviceAxisUtils runs against a supplied preordered cache.
// Culture sorting/cache initialization and deferred partial enumeration are separate boundaries.
internal static class NameMatchingProbe
{
    private sealed record Input(ushort[][] Extensions, ushort[] Name, ushort[] Media,
        ushort[][] Names, ushort[][] Aliases, ushort[][][] Axes, bool Unnamed);
    private sealed record Item(int Index, string Name);
    private sealed class Ranked(string[] values) : IComparer<string>
    {
        public int Compare(string left, string right) => string.Equals(left, right, StringComparison.Ordinal)
            ? 0 : Array.IndexOf(values, left).CompareTo(Array.IndexOf(values, right));
    }
    private sealed class TrackedNames(string[] values) : IEnumerable<string>
    {
        public int Index { get; private set; }
        public IEnumerator<string> GetEnumerator()
        {
            for (var i = 0; i < values.Length; i++) { Index = i; yield return values[i]; }
        }
        IEnumerator IEnumerable.GetEnumerator() => GetEnumerator();
    }
    private static string Text(ushort[] units) => units == null ? null : new(units.Select(u => (char)u).ToArray());
    private static object Observe(Func<object> action)
    {
        try { return action(); }
        catch (Exception error) { return new { Error = error.GetType().Name }; }
    }
    internal static void Run(string input, string output)
    {
        var cache = typeof(DeviceAxisUtils).GetField("_funscriptExtensions", BindingFlags.NonPublic | BindingFlags.Static);
        var constructor = typeof(DeviceAxis).GetConstructors(BindingFlags.NonPublic | BindingFlags.Instance).Single();
        DeviceAxis Axis(int i, ushort[][] aliases) => (DeviceAxis)constructor.Invoke([new DeviceAxisSettings {
            Name = $"{(char)('A' + i / 10)}{i % 10}", FunscriptNames = new(aliases.Select(Text)) }]);
        using var writer = new StreamWriter(output, false, new System.Text.UTF8Encoding(false));
        foreach (var line in File.ReadLines(input))
        {
            var q = JsonSerializer.Deserialize<Input>(line);
            var extensions = q.Extensions.Select(Text).ToArray();
            cache.SetValue(null, ImmutableSortedSet.CreateRange(new Ranked(extensions), extensions));
            var name = Text(q.Name); var media = Text(q.Media);
            var names = q.Names.Select(Text).ToArray();
            var axis = Axis(0, q.Aliases); var axes = q.Axes.Select((a, i) => Axis(i, a)).ToArray();
            int[] Indices(IEnumerable<DeviceAxis> result) => result.Select(a => Array.IndexOf(axes, a)).ToArray();
            var basename = Observe(() => {
                var result = DeviceAxisUtils.GetBaseNameWithExtension(name);
                return new { Text = result?.Select(c => (ushort)c).ToArray(),
                    SameInput = ReferenceEquals(result, name), IsEmpty = ReferenceEquals(result, string.Empty) };
            });
            var direct = Observe(() => {
                var tracked = new TrackedNames(names); var result = new List<int>();
                foreach (var item in DeviceAxisUtils.FindNamesMatchingAxis(axis, tracked, media)) {
                    if (!ReferenceEquals(item, names[tracked.Index])) throw new InvalidOperationException("name identity changed");
                    result.Add(tracked.Index);
                }
                return result;
            });
            var generic = Observe(() => {
                var items = names.Select((n, i) => new Item(i, n)).ToArray();
                return DeviceAxisUtils.FindNamesMatchingAxis(axis, items, i => i.Name, media).Select(i => {
                    if (!ReferenceEquals(i, items[i.Index])) throw new InvalidOperationException("item identity changed");
                    return i.Index;
                }).ToArray();
            });
            writer.WriteLine(JsonSerializer.Serialize(new { Base = basename, Names = direct, Generic = generic,
                AxesOnly = Observe(() => Indices(DeviceAxisUtils.FindAxesMatchingName(axes, name))),
                AxesMedia = Observe(() => Indices(DeviceAxisUtils.FindAxesMatchingName(axes, name, media))),
                AxesKind = Observe(() => Indices(DeviceAxisUtils.FindAxesMatchingName(axes, name, q.Unnamed))) }));
        }
    }
}
