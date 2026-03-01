using System.Text.Json;

internal static class UriResourceProbe
{
    private static int[] Units(string text) => text.Select(unit => (int)unit).ToArray();

    internal static void Run(string input, string output)
    {
        using var writer = new StreamWriter(output, false, new System.Text.UTF8Encoding(false));
        foreach (var line in File.ReadLines(input))
        {
            using var document = JsonDocument.Parse(line);
            var original = new string(document.RootElement.GetProperty("Path").EnumerateArray().Select(unit => (char)unit.GetUInt16()).ToArray());
            try {
                if (!Uri.TryCreate(original, UriKind.RelativeOrAbsolute, out var uri) || !uri.IsAbsoluteUri) {
                    writer.WriteLine("{\"Accepted\":false}");
                    continue;
                }
                var local = uri.LocalPath;
                writer.WriteLine(JsonSerializer.Serialize(new {
                    Accepted = true, File = uri.IsFile, Scheme = uri.IsFile ? null : Units(uri.Scheme),
                    Host = uri.IsFile ? null : Units(uri.Host), Port = uri.IsFile ? (int?)null : uri.Port,
                    LocalPath = Units(local), SameInput = ReferenceEquals(local, original), IsEmpty = ReferenceEquals(local, string.Empty)
                }));
            }
            catch (Exception) { writer.WriteLine("{\"Accepted\":false}"); }
        }
    }
}
