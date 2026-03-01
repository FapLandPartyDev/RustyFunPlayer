using System.Globalization;
using System.Reflection;
using System.Text.Json;

internal static class UriIpv6FormatProbe
{
    private delegate string Format(string input, int start, ref bool loopback, ref string scope);

    internal static void Run(string input, string output)
    {
        var type = typeof(Uri).Assembly.GetType("System.IPv6AddressHelper");
        var format = type.GetMethod("ParseCanonicalName", BindingFlags.Static | BindingFlags.NonPublic).CreateDelegate<Format>();
        using var writer = new StreamWriter(output, false, new System.Text.UTF8Encoding(false));
        foreach (var line in File.ReadLines(input))
        {
            using var document = JsonDocument.Parse(line);
            var words = document.RootElement.GetProperty("Words").EnumerateArray().Select(word => word.GetUInt16()).ToArray();
            if (words.Length != 8) throw new InvalidOperationException("Expected eight IPv6 words");
            var text = "[" + string.Join(':', words.Select(word => word.ToString("x", CultureInfo.InvariantCulture))) + "]";
            var loopback = false;
            string scope = null;
            var name = format(text, 0, ref loopback, ref scope);
            writer.WriteLine(JsonSerializer.Serialize(new { Name = name, Loopback = loopback, Scope = scope }));
        }
    }
}
