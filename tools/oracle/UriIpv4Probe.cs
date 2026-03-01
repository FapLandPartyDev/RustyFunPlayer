using System.Reflection;
using System.Text.Json;

internal static unsafe class UriIpv4Probe
{
    // Delegates invoke the real runtime helpers. Pointers are pinned only for
    // each call and every start/end bound is checked by this raw-unit harness.
    private delegate long Noncanonical(char* input, int start, ref int end, bool notImplicitFile);
    private delegate bool Canonical(char* input, int start, ref int end, bool allowIpv6, bool notImplicitFile);

    internal static void Run(string input, string output)
    {
        var type = typeof(Uri).Assembly.GetType("System.IPv4AddressHelper");
        const BindingFlags hidden = BindingFlags.Static | BindingFlags.NonPublic;
        var noncanonical = type.GetMethod("ParseNonCanonical", hidden).CreateDelegate<Noncanonical>();
        var canonical = type.GetMethod("IsValidCanonical", hidden).CreateDelegate<Canonical>();
        using var writer = new StreamWriter(output, false, new System.Text.UTF8Encoding(false));
        foreach (var line in File.ReadLines(input))
        {
            using var document = JsonDocument.Parse(line);
            var value = document.RootElement;
            var chars = value.GetProperty("Path").EnumerateArray().Select(unit => (char)unit.GetUInt16()).ToArray();
            var notImplicit = value.GetProperty("NotImplicit").GetBoolean();
            var allowIpv6 = value.GetProperty("AllowIpv6").GetBoolean();
            var end = chars.Length;
            var canonicalEnd = chars.Length;
            long address;
            bool valid;
            fixed (char* pointer = chars)
            {
                address = noncanonical(pointer, 0, ref end, notImplicit);
                valid = canonical(pointer, 0, ref canonicalEnd, allowIpv6, notImplicit);
            }
            writer.WriteLine(JsonSerializer.Serialize(new {
                Value = address == -1 ? (long?)null : address, End = end, Canonical = valid, CanonicalEnd = canonicalEnd
            }));
        }
    }
}
