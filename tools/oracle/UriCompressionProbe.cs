using System.Reflection;
using System.Text.Json;

internal static class UriCompressionProbe
{
    private delegate void Compress(char[] path, int start, ref int length, UriParser syntax);

    internal static void Run(string input, string output)
    {
        const BindingFlags hiddenStatic = BindingFlags.NonPublic | BindingFlags.Static;
        var compress = typeof(Uri).GetMethod("Compress", hiddenStatic, [typeof(char[]), typeof(int), typeof(int).MakeByRefType(), typeof(UriParser)]).CreateDelegate<Compress>();
        var knownSyntax = typeof(UriParser).GetMethod("GetSyntax", hiddenStatic);
        var unknownSyntax = typeof(UriParser).GetMethod("FindOrFetchAsUnknownV1Syntax", hiddenStatic);
        var syntaxFlags = typeof(UriParser).GetField("_flags", BindingFlags.NonPublic | BindingFlags.Instance);
        using var writer = new StreamWriter(output, false, new System.Text.UTF8Encoding(false));
        foreach (var line in File.ReadLines(input))
        {
            using var document = JsonDocument.Parse(line);
            var value = document.RootElement;
            var chars = value.GetProperty("Path").EnumerateArray().Select(unit => (char)unit.GetUInt16()).ToArray();
            var start = value.GetProperty("Start").GetInt32();
            var length = value.GetProperty("Length").GetInt32();
            if (start < 0 || start > length || length > chars.Length) throw new ArgumentException("Untrusted path bounds");
            var scheme = value.GetProperty("Scheme").GetString();
            var parser = (UriParser)(knownSyntax.Invoke(null, [scheme]) ?? unknownSyntax.Invoke(null, [scheme]));
            compress(chars, start, ref length, parser);
            writer.WriteLine(JsonSerializer.Serialize(new {
                Path = chars.Take(length).Select(unit => (int)unit).ToArray(), Length = length,
                SyntaxFlags = syntaxFlags.GetValue(parser)
            }));
        }
    }
}
