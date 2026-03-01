#nullable enable
using System.Reflection;
using System.Text.Json;

internal static unsafe class UriIpv6Probe
{
    private delegate bool Validate(char* input, int start, ref int end);
    private delegate string Canonical(string input, int start, ref bool loopback, ref string? scope);

    internal static void Run(string input, string output)
    {
        var type = typeof(Uri).Assembly.GetType("System.IPv6AddressHelper")
            ?? throw new InvalidOperationException("Pinned runtime IPv6 helper is missing");
        const BindingFlags hidden = BindingFlags.Static | BindingFlags.NonPublic;
        var validate = (type.GetMethod("IsValid", hidden)
            ?? throw new InvalidOperationException("Pinned runtime IPv6 validator is missing")).CreateDelegate<Validate>();
        var canonical = (type.GetMethod("ParseCanonicalName", hidden)
            ?? throw new InvalidOperationException("Pinned runtime IPv6 canonicalizer is missing")).CreateDelegate<Canonical>();
        using var writer = new StreamWriter(output, false, new System.Text.UTF8Encoding(false));
        foreach (var line in File.ReadLines(input))
        {
            using var document = JsonDocument.Parse(line);
            var value = document.RootElement;
            var text = new string(value.GetProperty("Path").EnumerateArray().Select(unit => (char)unit.GetUInt16()).ToArray());
            var start = value.GetProperty("Start").GetInt32();
            var end = value.GetProperty("End").GetInt32();
            if (start < 0 || start + 1 >= end || end > text.Length || text[start] != '[')
                throw new ArgumentException("Probe inputs must supply trusted bracket/start/end bounds");
            var seed = value.GetProperty("Scope");
            string? scope = seed.ValueKind == JsonValueKind.Null ? null : new string(seed.EnumerateArray().Select(unit => (char)unit.GetUInt16()).ToArray());
            var initialScope = scope;
            var loopback = value.GetProperty("Loopback").GetBoolean();
            bool valid;
            fixed (char* pointer = text) valid = validate(pointer, start + 1, ref end);
            string? name = null;
            string? error = null;
            if (valid)
            {
                try { name = canonical(text, start, ref loopback, ref scope); }
                catch (Exception exception) { error = exception.GetType().Name; }
            }
            writer.WriteLine(JsonSerializer.Serialize(new {
                Valid = valid, End = end, Name = name, Error = error, Loopback = loopback,
                Scope = scope?.Select(unit => (int)unit).ToArray(), ScopeIsInput = ReferenceEquals(scope, initialScope)
            }));
        }
    }
}
