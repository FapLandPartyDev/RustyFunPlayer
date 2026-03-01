using System.IO.Enumeration;
using System.Text.Json;

internal static class FilePatternProbe
{
    internal static void Run(string input, string output)
    {
        using var writer = new StreamWriter(output, false, new System.Text.UTF8Encoding(false));
        foreach (var line in File.ReadLines(input)) {
            using var document = JsonDocument.Parse(line);
            var root = document.RootElement;
            string Text(string key) => new(root.GetProperty(key).EnumerateArray().Select(u => (char)u.GetUInt16()).ToArray());
            var translated = FileSystemName.TranslateWin32Expression(Text("Pattern"));
            var name = Text("Name");
            writer.WriteLine(JsonSerializer.Serialize(new {
                Translated = translated.Select(c => (ushort)c).ToArray(),
                Sensitive = FileSystemName.MatchesWin32Expression(translated, name, false),
                Insensitive = FileSystemName.MatchesWin32Expression(translated, name, true),
            }));
        }
    }
}
