using System.Reflection;
using System.Text;
using System.Text.Json;

internal static class UriNormalizationProbe
{
    private delegate string Strip(ReadOnlySpan<char> input, string backing);

    internal static void Run(string input, string output)
    {
        const BindingFlags hidden = BindingFlags.NonPublic | BindingFlags.Static;
        var strip = typeof(Uri).Assembly.GetType("System.UriHelper").GetMethod("StripBidiControlCharacters", hidden).CreateDelegate<Strip>();
        var allocate = typeof(string).GetMethod("FastAllocateString", hidden).CreateDelegate<Func<int, string>>();
        using var writer = new StreamWriter(output, false, new System.Text.UTF8Encoding(false));
        foreach (var line in File.ReadLines(input))
        {
            using var document = JsonDocument.Parse(line);
            var value = document.RootElement;
            var text = new string(value.GetProperty("Path").EnumerateArray().Select(unit => (char)unit.GetUInt16()).ToArray());
            if (value.GetProperty("DistinctEmpty").GetBoolean()) {
                if (text.Length != 0) throw new ArgumentException("Distinct empty input must be empty");
                text = allocate(0);
            }
            string result = null, error = null, parameter = null;
            try {
                result = value.GetProperty("Operation").GetString() switch {
                    "Nfc" => text.Normalize(NormalizationForm.FormC),
                    "StripBacking" => strip(text, text),
                    "StripFresh" => strip(text, null),
                    _ => throw new InvalidOperationException("Unknown text operation")
                };
            }
            catch (ArgumentException exception) {
                error = exception.GetType().Name;
                parameter = exception.ParamName;
            }
            writer.WriteLine(JsonSerializer.Serialize(new {
                Text = result?.Select(unit => (int)unit).ToArray(), Error = error, Parameter = parameter,
                SameInput = ReferenceEquals(result, text), IsEmpty = ReferenceEquals(result, string.Empty)
            }));
        }
    }
}
