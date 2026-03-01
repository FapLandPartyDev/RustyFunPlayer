using System.Text.Json;
using MultiFunPlayer.MediaSource.MediaResource;

internal static class MediaResourceProbe
{
    private static int[] Units(string text) => text?.Select(unit => (int)unit).ToArray();

    internal static void Run(string input, string output)
    {
        using var writer = new StreamWriter(output, false, new System.Text.UTF8Encoding(false));
        foreach (var line in File.ReadLines(input))
        {
            using var document = JsonDocument.Parse(line);
            var value = document.RootElement.GetProperty("Path");
            var original = value.ValueKind == JsonValueKind.Null ? null
                : new string(value.EnumerateArray().Select(unit => (char)unit.GetUInt16()).ToArray());
            try {
                var resource = new MediaResourceInfoBuilder(original).Build();
                object result = null;
                if (resource != null) {
                    string[] fields = [resource.OriginalPath, resource.ModifiedPath, resource.Source, resource.Name, resource.Path];
                    result = new {
                        Type = (int)resource.PathType, OriginalPath = Units(resource.OriginalPath), ModifiedPath = Units(resource.ModifiedPath),
                        Source = Units(resource.Source), Name = Units(resource.Name),
                        StringAliases = fields.SelectMany(left => fields.Select(right => ReferenceEquals(left, right))).ToArray()
                    };
                }
                writer.WriteLine(JsonSerializer.Serialize(new { Error = (string)null, Result = result }));
            }
            catch (Exception exception) { writer.WriteLine(JsonSerializer.Serialize(new { Error = exception.GetType().Name, Result = (object)null })); }
        }
    }
}
