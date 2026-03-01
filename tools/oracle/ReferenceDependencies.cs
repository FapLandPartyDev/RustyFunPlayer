using System.Reflection;
using System.Security.Cryptography;

// Actual DLLs from the authenticated native 1.32.1 capture:
// reference/windows-1.32.1/native-initial/reference-summary.json.
// AssemblyVersion alone cannot distinguish Newtonsoft.Json 13.0.3/13.0.4.
internal static class ReferenceDependencies
{
    internal static void Verify()
    {
        Verify(typeof(Newtonsoft.Json.JsonConvert).Assembly,
            "a28c251dfe36d881e9e2462e171441b8b0ec156fe3f452602c9149b1b9efe05b");
        Verify(typeof(NLog.LogManager).Assembly,
            "0b96c27373786d9ae27e2a26e00d890adff5adfc4d3f0ee0bd1ae2a958292860");
    }

    private static void Verify(Assembly assembly, string expected)
    {
        using var stream = File.OpenRead(assembly.Location);
        var actual = Convert.ToHexString(SHA256.HashData(stream)).ToLowerInvariant();
        if (actual != expected)
            throw new InvalidDataException($"Loaded {assembly.GetName().Name} differs from the authenticated MFP release: {actual}");
    }
}
