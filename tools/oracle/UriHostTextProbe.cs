using System.Reflection;
using System.Text.Json;

internal static class UriHostTextProbe
{
    private delegate string Lower(ReadOnlySpan<char> input);
    private delegate string Canonical(string input, int start, int end, ref bool loopback);

    internal static void Run(string input, string output)
    {
        const BindingFlags hidden = BindingFlags.NonPublic | BindingFlags.Static;
        var assembly = typeof(Uri).Assembly;
        var lower = assembly.GetType("System.UriHelper").GetMethod("SpanToLowerInvariantString", BindingFlags.Public | BindingFlags.Static).CreateDelegate<Lower>();
        var canonical = assembly.GetType("System.DomainNameHelper").GetMethod("ParseCanonicalName", hidden | BindingFlags.Public).CreateDelegate<Canonical>();
        var allocate = typeof(string).GetMethod("FastAllocateString", hidden).CreateDelegate<Func<int, string>>();
        using var writer = new StreamWriter(output, false, new System.Text.UTF8Encoding(false));
        foreach (var line in File.ReadLines(input))
        {
            using var document = JsonDocument.Parse(line);
            var value = document.RootElement;
            var text = new string(value.GetProperty("Path").EnumerateArray().Select(unit => (char)unit.GetUInt16()).ToArray());
            var identity = value.GetProperty("Identity").GetString();
            if (identity == "EmptyDistinct") {
                if (text.Length != 0) throw new ArgumentException("Distinct empty input must be empty");
                text = allocate(0);
            }
            else if (identity == "Localhost") {
                if (text != "localhost") throw new ArgumentException("Localhost identity requires exact literal value");
                text = "localhost";
            }
            else if (identity != "Normal") throw new ArgumentException("Unknown input identity");
            var start = value.GetProperty("Start").GetInt32();
            var end = value.GetProperty("End").GetInt32();
            if (start < 0 || start > end || end > text.Length) throw new ArgumentException("Untrusted text bounds");
            var loopback = value.GetProperty("Loopback").GetBoolean();
            var result = value.GetProperty("Operation").GetString() switch {
                "Lower" => lower(text.AsSpan(start, end - start)),
                "Canonical" => canonical(text, start, end, ref loopback),
                "Substring" => text.Substring(start, end - start),
                _ => throw new ArgumentException("Unknown text operation")
            };
            writer.WriteLine(JsonSerializer.Serialize(new {
                Text = result.Select(unit => (int)unit).ToArray(), Loopback = loopback,
                SameInput = ReferenceEquals(result, text), SameEmpty = ReferenceEquals(result, string.Empty),
                SameLocalhost = ReferenceEquals(result, "localhost")
            }));
        }
    }
}
