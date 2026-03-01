using System.Reflection;
using System.Text.Json;

internal static class UriComponentsProbe
{
    internal static void Run(string input, string output)
    {
        const BindingFlags hidden = BindingFlags.NonPublic | BindingFlags.Instance;
        var parse = typeof(Uri).GetMethod("EnsureParseRemaining", hidden);
        var flags = typeof(Uri).GetField("_flags", hidden);
        var text = typeof(Uri).GetField("_string", hidden);
        var info = typeof(Uri).GetField("_info", hidden);
        using var writer = new StreamWriter(output, false, new System.Text.UTF8Encoding(false));
        foreach (var line in File.ReadLines(input))
        {
            using var document = JsonDocument.Parse(line);
            var original = new string(document.RootElement.GetProperty("Path").EnumerateArray().Select(unit => (char)unit.GetUInt16()).ToArray());
            Uri uri;
            bool accepted;
            try { accepted = Uri.TryCreate(original, UriKind.Absolute, out uri); }
            catch (Exception exception) {
                writer.WriteLine(JsonSerializer.Serialize(new { Accepted = false, Exception = exception.GetType().Name }));
                continue;
            }
            if (!accepted) {
                writer.WriteLine("{\"Accepted\":false}");
                continue;
            }
            try { parse.Invoke(uri, null); }
            catch (TargetInvocationException exception) when (exception.InnerException is UriFormatException) {
                writer.WriteLine("{\"Accepted\":false}");
                continue;
            }
            catch (TargetInvocationException exception) {
                writer.WriteLine(JsonSerializer.Serialize(new { Accepted = false, Exception = exception.InnerException.GetType().Name }));
                continue;
            }
            var uriInfo = info.GetValue(uri);
            var offsets = uriInfo.GetType().GetField("Offset", BindingFlags.Public | BindingFlags.Instance).GetValue(uriInfo);
            int Offset(string name) => (ushort)offsets.GetType().GetField(name, BindingFlags.Public | BindingFlags.Instance).GetValue(offsets);
            var working = (string)text.GetValue(uri);
            writer.WriteLine(JsonSerializer.Serialize(new {
                Accepted = true, Flags = Convert.ToUInt64(flags.GetValue(uri)),
                Working = working.Select(unit => (int)unit).ToArray(), SameInput = ReferenceEquals(working, original),
                IsEmpty = ReferenceEquals(working, string.Empty),
                Scheme = Offset("Scheme"), User = Offset("User"), Host = Offset("Host"), Port = Offset("PortValue"),
                Path = Offset("Path"), Query = Offset("Query"), Fragment = Offset("Fragment"), End = Offset("End")
            }));
        }
    }
}
