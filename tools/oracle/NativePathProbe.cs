using System.Reflection;
using System.Text.Json;
using MultiFunPlayer.MediaSource.MediaResource;

internal static class NativePathProbe
{
    private static int[] Units(string value) => value?.Select(unit => (int)unit).ToArray();

    internal static void Run(string input, string output)
    {
        var parse = typeof(MediaResourceInfoBuilder).GetMethod("TryParsePath", BindingFlags.NonPublic | BindingFlags.Instance);
        using var writer = new StreamWriter(output, false, new System.Text.UTF8Encoding(false));
        foreach (var line in File.ReadLines(input))
        {
            using var document = JsonDocument.Parse(line);
            var value = document.RootElement.GetProperty("Path");
            var path = value.ValueKind == JsonValueKind.Null ? null : new string(value.EnumerateArray().Select(unit => (char)unit.GetUInt16()).ToArray());
            var builder = new MediaResourceInfoBuilder(path);
            object[] arguments = [path, null];
            parse.Invoke(builder, arguments);
            var result = (MediaResourceInfo)arguments[1];
            writer.WriteLine(JsonSerializer.Serialize(new {
                Path = Units(path), Name = Units(Path.GetFileName(path)),
                RootLength = path == null ? (int?)null : Path.GetPathRoot(path.AsSpan()).Length,
                FullyQualified = path == null ? (bool?)null : Path.IsPathFullyQualified(path),
                FileExists = File.Exists(path),
                DirectoryName = path == null ? null : Units(Path.GetDirectoryName(path.AsSpan()).ToString()),
                DirectoryExists = Directory.Exists(path),
                Result = result == null ? null : new { Source = Units(result.Source), Name = Units(result.Name), NameIsInput = ReferenceEquals(result.Name, path) }
            }));
        }
    }
}
