using System.Reflection;
using System.Reflection.Emit;
using System.Runtime.CompilerServices;
using System.Text.Json;

internal static class UriMinimalProbe
{
    private delegate int Minimal(Uri uri);
    private delegate bool Needs(string input);

    internal static void Run(string input, string output)
    {
        const BindingFlags hiddenStatic = BindingFlags.NonPublic | BindingFlags.Static;
        const BindingFlags hiddenInstance = BindingFlags.NonPublic | BindingFlags.Instance;
        var flagsType = typeof(Uri).GetNestedType("Flags", BindingFlags.NonPublic);
        var parseScheme = typeof(Uri).GetMethod("ParseScheme", hiddenStatic);
        var needs = typeof(Uri).GetMethod("CheckForUnicodeOrEscapedUnreserved", hiddenStatic).CreateDelegate<Needs>();
        var minimal = typeof(Uri).GetMethod("PrivateParseMinimal", hiddenInstance);
        if (Enum.GetUnderlyingType(minimal.ReturnType) != typeof(int)) throw new InvalidOperationException("Pinned minimal error representation changed");
        var bridge = new DynamicMethod("OriginalMinimal", typeof(int), [typeof(Uri)], typeof(Uri), true);
        var il = bridge.GetILGenerator();
        il.Emit(OpCodes.Ldarg_0); il.Emit(OpCodes.Call, minimal); il.Emit(OpCodes.Ret);
        var run = bridge.CreateDelegate<Minimal>();
        var syntaxField = typeof(UriParser).GetField("_flags", hiddenInstance);
        var syntaxName = typeof(UriParser).GetProperty("SchemeName", hiddenInstance);
        var defaultPort = typeof(UriParser).GetProperty("DefaultPort", hiddenInstance);
        var unixFile = typeof(UriParser).GetField("UnixFileUri", hiddenStatic).GetValue(null);
        var allocate = typeof(string).GetMethod("FastAllocateString", hiddenStatic).CreateDelegate<Func<int, string>>();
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
            object[] arguments = [text, Enum.ToObject(flagsType, 0UL), null];
            var schemeError = parseScheme.Invoke(null, arguments);
            ulong flags = Convert.ToUInt64(arguments[1]);
            var parser = (UriParser)arguments[2];
            var working = text;
            string error = null, exceptionName = null;
            var failedScheme = Convert.ToInt32(schemeError) != 0;
            if (!failedScheme) {
                var bits = unchecked((uint)Convert.ToInt32(syntaxField.GetValue(parser)));
                if ((bits & 0x10000000) != 0 && needs(text)) flags |= 0x200000000;
                var uri = (Uri)RuntimeHelpers.GetUninitializedObject(typeof(Uri));
                typeof(Uri).GetField("_string", hiddenInstance).SetValue(uri, text);
                typeof(Uri).GetField("_originalUnicodeString", hiddenInstance).SetValue(uri, (flags & 0x200000000) != 0 ? text : null);
                typeof(Uri).GetField("_syntax", hiddenInstance).SetValue(uri, parser);
                typeof(Uri).GetField("_flags", hiddenInstance).SetValue(uri, Enum.ToObject(flagsType, flags));
                try { var code = run(uri); if (code != 0) error = Enum.ToObject(minimal.ReturnType, code).ToString(); }
                catch (Exception exception) { exceptionName = exception.GetType().Name; }
                flags = Convert.ToUInt64(typeof(Uri).GetField("_flags", hiddenInstance).GetValue(uri));
                parser = (UriParser)typeof(Uri).GetField("_syntax", hiddenInstance).GetValue(uri);
                working = (string)typeof(Uri).GetField("_string", hiddenInstance).GetValue(uri);
            }
            writer.WriteLine(JsonSerializer.Serialize(new {
                SchemeError = failedScheme ? schemeError.ToString() : null, Error = error, Exception = exceptionName,
                Flags = flags, Name = parser == null ? null : syntaxName.GetValue(parser),
                DefaultPort = parser == null ? null : defaultPort.GetValue(parser),
                SyntaxFlags = parser == null ? (uint?)null : unchecked((uint)Convert.ToInt32(syntaxField.GetValue(parser))),
                UnixFileParser = ReferenceEquals(parser, unixFile), Working = working.Select(unit => (int)unit).ToArray(),
                SameInput = ReferenceEquals(working, text), IsEmpty = ReferenceEquals(working, string.Empty)
            }));
        }
    }
}
