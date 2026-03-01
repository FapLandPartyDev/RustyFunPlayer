using System.Reflection;
using System.Text.Json;

internal static class UriSchemeProbe
{
    internal static void Run(string input, string output)
    {
        const BindingFlags hidden = BindingFlags.NonPublic | BindingFlags.Instance;
        var flagsType = typeof(Uri).GetNestedType("Flags", BindingFlags.NonPublic);
        var parse = typeof(Uri).GetMethod("ParseScheme", BindingFlags.NonPublic | BindingFlags.Static);
        var scheme = typeof(UriParser).GetProperty("SchemeName", hidden);
        var port = typeof(UriParser).GetProperty("DefaultPort", hidden);
        var syntaxFlags = typeof(UriParser).GetField("_flags", hidden);
        using var writer = new StreamWriter(output, false, new System.Text.UTF8Encoding(false));
        foreach (var line in File.ReadLines(input))
        {
            using var document = JsonDocument.Parse(line);
            var text = new string(document.RootElement.GetProperty("Path").EnumerateArray().Select(unit => (char)unit.GetUInt16()).ToArray());
            object[] arguments = [text, Enum.ToObject(flagsType, 0UL), null];
            var error = parse.Invoke(null, arguments).ToString();
            var flags = Convert.ToUInt64(arguments[1], System.Globalization.CultureInfo.InvariantCulture);
            string implicitFile = null;
            foreach (var name in new[] { "DosPath", "UncPath", "UnixPath" })
                if ((flags & Convert.ToUInt64(Enum.Parse(flagsType, name), System.Globalization.CultureInfo.InvariantCulture)) != 0)
                    implicitFile = name.Replace("Path", "", StringComparison.Ordinal);
            writer.WriteLine(JsonSerializer.Serialize(new {
                Error = error == "None" ? null : error,
                Name = arguments[2] == null ? null : scheme.GetValue(arguments[2]),
                DefaultPort = arguments[2] == null ? null : port.GetValue(arguments[2]),
                SyntaxFlags = arguments[2] == null ? null : syntaxFlags.GetValue(arguments[2]),
                Position = flags & 0xffff, ImplicitFile = implicitFile
            }));
        }
    }
}
