using System.Reflection;
using System.Text.Json;

internal static unsafe class UriIriProbe
{
    private delegate string Transform(char* input, int start, int end, UriComponents component);
    private delegate bool Range(uint value, bool query);
    private delegate bool Needs(string input);

    internal static void Run(string input, string output)
    {
        const BindingFlags hidden = BindingFlags.NonPublic | BindingFlags.Static;
        var helper = typeof(Uri).Assembly.GetType("System.IriHelper");
        var transform = helper.GetMethod("EscapeUnescapeIri", hidden).CreateDelegate<Transform>();
        var range = helper.GetMethod("CheckIriUnicodeRange", hidden, [typeof(uint), typeof(bool)]).CreateDelegate<Range>();
        var needs = typeof(Uri).GetMethod("CheckForUnicodeOrEscapedUnreserved", hidden).CreateDelegate<Needs>();
        var allocate = typeof(string).GetMethod("FastAllocateString", hidden).CreateDelegate<Func<int, string>>();
        using var writer = new StreamWriter(output, false, new System.Text.UTF8Encoding(false));
        foreach (var line in File.ReadLines(input))
        {
            using var document = JsonDocument.Parse(line);
            var value = document.RootElement;
            var text = new string(value.GetProperty("Path").EnumerateArray().Select(unit => (char)unit.GetUInt16()).ToArray());
            if (value.GetProperty("DistinctEmpty").GetBoolean()) {
                if (text.Length != 0) throw new ArgumentException("Distinct empty input must be empty");
                text = allocate(0);
            }
            var start = value.GetProperty("Start").GetInt32();
            var end = value.GetProperty("End").GetInt32();
            if (start < 0 || start > end || end > text.Length) throw new ArgumentException("Untrusted IRI bounds");
            var query = value.GetProperty("Query").GetBoolean();
            string result;
            fixed (char* pointer = text) result = transform(pointer, start, end, query ? UriComponents.Query : UriComponents.Path);
            var units = result.Select(unit => (int)unit).ToArray();
            writer.WriteLine(JsonSerializer.Serialize(new {
                Text = units, UnitsText = units, NeedsTransform = needs(text),
                Allowed = range(value.GetProperty("Value").GetUInt32(), query),
                SameInput = ReferenceEquals(result, text), IsEmpty = ReferenceEquals(result, string.Empty)
            }));
        }
    }
}
