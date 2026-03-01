using System.Reflection;
using System.Reflection.Emit;
using System.Runtime.CompilerServices;
using System.Text.Json;

internal static unsafe class UriAuthorityProbe
{
    private delegate int Check(Uri uri, char* input, int start, int length, ref int error, ref ulong flags, UriParser parser, ref string host);

    internal static void Run(string input, string output)
    {
        const BindingFlags hidden = BindingFlags.NonPublic | BindingFlags.Static;
        const BindingFlags fields = BindingFlags.NonPublic | BindingFlags.Instance;
        var method = typeof(Uri).GetMethod("CheckAuthorityHelper", fields);
        var parameters = method.GetParameters();
        if (parameters.Length != 7 || Enum.GetUnderlyingType(parameters[3].ParameterType.GetElementType()) != typeof(int)
            || Enum.GetUnderlyingType(parameters[4].ParameterType.GetElementType()) != typeof(ulong))
            throw new InvalidOperationException("Pinned authority enum representation changed");
        // The enum refs use their exact underlying primitive representation.
        // This test-only bridge calls the real runtime method without copying
        // its body; direct refs also retain partial state when it throws.
        var bridge = new DynamicMethod("OriginalAuthority", typeof(int), [typeof(Uri), typeof(char*), typeof(int), typeof(int), typeof(int).MakeByRefType(), typeof(ulong).MakeByRefType(), typeof(UriParser), typeof(string).MakeByRefType()], typeof(Uri), true);
        var il = bridge.GetILGenerator();
        for (short index = 0; index < 8; index++) il.Emit(OpCodes.Ldarg, index);
        il.Emit(OpCodes.Call, method);
        il.Emit(OpCodes.Ret);
        var check = bridge.CreateDelegate<Check>();
        var errorType = method.GetParameters()[3].ParameterType.GetElementType();
        var known = typeof(UriParser).GetMethod("GetSyntax", hidden);
        var unknown = typeof(UriParser).GetMethod("FindOrFetchAsUnknownV1Syntax", hidden);
        var syntaxField = typeof(UriParser).GetField("_flags", fields);
        if (Enum.GetUnderlyingType(syntaxField.FieldType) != typeof(int))
            throw new InvalidOperationException("Pinned syntax flags representation changed");
        using var writer = new StreamWriter(output, false, new System.Text.UTF8Encoding(false));
        foreach (var line in File.ReadLines(input))
        {
            using var document = JsonDocument.Parse(line);
            var value = document.RootElement;
            var text = new string(value.GetProperty("Path").EnumerateArray().Select(unit => (char)unit.GetUInt16()).ToArray());
            var start = value.GetProperty("Start").GetInt32();
            var length = value.GetProperty("Length").GetInt32();
            if (start < 0 || start > length || length > text.Length) throw new ArgumentException("Untrusted authority bounds");
            var scheme = value.GetProperty("Scheme").GetString();
            var rawSyntax = value.GetProperty("RawSyntax");
            UriParser parser;
            if (rawSyntax.ValueKind == JsonValueKind.Null) parser = (UriParser)(known.Invoke(null, [scheme]) ?? unknown.Invoke(null, [scheme]));
            else {
                parser = new GenericUriParser(GenericUriParserOptions.Default);
                syntaxField.SetValue(parser, Enum.ToObject(syntaxField.FieldType, rawSyntax.GetUInt32()));
            }
            var uri = (Uri)RuntimeHelpers.GetUninitializedObject(typeof(Uri));
            typeof(Uri).GetField("_string", fields).SetValue(uri, text);
            typeof(Uri).GetField("_originalUnicodeString", fields).SetValue(uri, text);
            typeof(Uri).GetField("_syntax", fields).SetValue(uri, parser);
            ulong flags = value.GetProperty("Flags").GetUInt64();
            int error = 0;
            int? end = null;
            string host = null, exceptionName = null;
            try { fixed (char* pointer = text) end = check(uri, pointer, start, length, ref error, ref flags, parser, ref host); }
            catch (Exception exception) { exceptionName = exception.GetType().Name; }
            writer.WriteLine(JsonSerializer.Serialize(new {
                End = end, Flags = flags, Error = error == 0 ? null : Enum.ToObject(errorType, error).ToString(),
                Exception = exceptionName, NewHost = host?.Select(unit => (int)unit).ToArray(),
                NewHostSameInput = ReferenceEquals(host, text), NewHostEmpty = ReferenceEquals(host, string.Empty),
                // Compare RawSyntax as its unchanged 32-bit policy word.
                SyntaxFlags = unchecked((uint)Convert.ToInt32(syntaxField.GetValue(parser)))
            }));
        }
    }
}
