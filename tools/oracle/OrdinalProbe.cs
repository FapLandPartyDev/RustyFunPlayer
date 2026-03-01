using System.Text.Json;

internal static class OrdinalProbe
{
    internal static void Run(string input, string output)
    {
        using var writer = new StreamWriter(output, false, new System.Text.UTF8Encoding(false));
        foreach (var line in File.ReadLines(input)) {
            using var document = JsonDocument.Parse(line);
            var value = document.RootElement;
            string Text(string name) => new(value.GetProperty(name).EnumerateArray().Select(unit => (char)unit.GetUInt16()).ToArray());
            var left = Text("Left");
            var right = Text("Right");
            writer.WriteLine(JsonSerializer.Serialize(new {
                Equals = string.Equals(left, right, StringComparison.OrdinalIgnoreCase),
                EndsWith = left.EndsWith(right, StringComparison.OrdinalIgnoreCase)
            }));
        }
    }
}
