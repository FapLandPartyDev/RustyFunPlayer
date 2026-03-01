using System.Text.Json;
using MultiFunPlayer.Common;

internal static class ScriptDirectoryProbe
{
    private sealed record Input(ushort[] Directory, ushort[] Pattern, bool Library, bool Recursive, bool Ordinal);
    private static string Text(ushort[] units) => new(units.Select(u => (char)u).ToArray());
    private static ushort[] Units(string text) => text.Select(c => (ushort)c).ToArray();
    internal static void Run(string input, string output)
    {
        using var writer = new StreamWriter(output, false, new System.Text.UTF8Encoding(false));
        foreach (var line in File.ReadLines(input))
        {
            var q = JsonSerializer.Deserialize<Input>(line);
            object result;
            try {
                var directory = Text(q.Directory); var pattern = Text(q.Pattern);
                IEnumerable<FileInfo> files = [];
                if (Directory.Exists(directory)) {
                    var info = new DirectoryInfo(directory);
                    files = q.Library ? info.SafeEnumerateFiles(pattern, IOUtils.CreateEnumerationOptions(q.Recursive))
                                      : info.EnumerateFiles(pattern);
                }
                // Controlled comparers isolate enumeration and stable ties from
                // the separately tested CurrentCulture collation boundary.
                IComparer<string> comparer = q.Ordinal ? StringComparer.Ordinal : Comparer<string>.Create((a, b) => 0);
                result = new { Entries = files.OrderBy(f => f.FullName, comparer).Select(f => new {
                    Name = Units(f.Name), Source = Units(f.DirectoryName), FullName = Units(f.FullName) }).ToArray() };
            }
            catch (Exception error) { result = new { Error = error.GetType().Name }; }
            writer.WriteLine(JsonSerializer.Serialize(result));
        }
    }
}
