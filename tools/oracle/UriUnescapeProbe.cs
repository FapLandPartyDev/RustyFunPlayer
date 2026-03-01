using System.Reflection;
using System.Text.Json;

internal static class UriUnescapeProbe
{
    internal static void Run(string input, string output)
    {
        var allocate = typeof(string).GetMethod("FastAllocateString", BindingFlags.NonPublic | BindingFlags.Static);
        var helper = typeof(Uri).Assembly.GetType("System.UriHelper");
        var append = helper.GetMethods(BindingFlags.Static | BindingFlags.NonPublic).Single(method => {
            var parameters = method.GetParameters();
            return method.Name == "UnescapeString" && parameters.Length == 11 && parameters[0].ParameterType == typeof(string) && parameters[3].ParameterType == typeof(char[]);
        });
        var mode = Enum.Parse(append.GetParameters()[8].ParameterType, "Unescape, UnescapeAll");
        using var writer = new StreamWriter(output, false, new System.Text.UTF8Encoding(false));
        foreach (var line in File.ReadLines(input))
        {
            using var document = JsonDocument.Parse(line);
            var value = document.RootElement;
            var text = new string(value.GetProperty("Path").EnumerateArray().Select(unit => (char)unit.GetUInt16()).ToArray());
            if (value.GetProperty("DistinctEmpty").GetBoolean()) {
                if (text.Length != 0) throw new ArgumentException("Distinct empty input must be empty");
                text = (string)allocate.Invoke(null, [0]);
            }
            var result = Uri.UnescapeDataString(text);
            var prefix = value.GetProperty("Prefix").EnumerateArray().Select(unit => (char)unit.GetUInt16()).ToArray();
            object[] arguments = [text, 0, text.Length, prefix, prefix.Length, '\uffff', '\uffff', '\uffff', mode, null, false];
            var appended = (char[])append.Invoke(null, arguments);
            writer.WriteLine(JsonSerializer.Serialize(new {
                Text = result.Select(unit => (int)unit).ToArray(), SameInput = ReferenceEquals(result, text),
                IsEmpty = ReferenceEquals(result, string.Empty), Appended = appended.Take((int)arguments[4]).Select(unit => (int)unit).ToArray()
            }));
        }
    }
}
