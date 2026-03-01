using System.Reflection;
using System.Text.Json;

internal static unsafe class UriDnsProbe
{
    private delegate bool Validate(ReadOnlySpan<char> input, bool iri, bool notImplicit, out int length);
    private delegate bool UncValidate(char* input, int start, ref int end, bool notImplicit);

    internal static void Run(string input, string output)
    {
        var type = typeof(Uri).Assembly.GetType("System.DomainNameHelper");
        var validate = type.GetMethod("IsValid", BindingFlags.Static | BindingFlags.Public).CreateDelegate<Validate>();
        var uncType = typeof(Uri).Assembly.GetType("System.UncNameHelper");
        var uncValidate = uncType.GetMethod("IsValid", BindingFlags.Static | BindingFlags.Public).CreateDelegate<UncValidate>();
        using var writer = new StreamWriter(output, false, new System.Text.UTF8Encoding(false));
        foreach (var line in File.ReadLines(input))
        {
            using var document = JsonDocument.Parse(line);
            var value = document.RootElement;
            var text = new string(value.GetProperty("Path").EnumerateArray().Select(unit => (char)unit.GetUInt16()).ToArray());
            var valid = validate(text, value.GetProperty("Iri").GetBoolean(), value.GetProperty("NotImplicit").GetBoolean(), out var length);
            var uncEnd = text.Length;
            bool uncValid;
            fixed (char* pointer = text) uncValid = uncValidate(pointer, 0, ref uncEnd, value.GetProperty("NotImplicit").GetBoolean());
            writer.WriteLine(JsonSerializer.Serialize(new { Valid = valid, Length = length, UncValid = uncValid, UncEnd = uncEnd }));
        }
    }
}
