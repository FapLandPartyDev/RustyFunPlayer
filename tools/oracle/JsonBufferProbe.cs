using System.Reflection;
using System.Text;
using System.Text.Json;
using Newtonsoft.Json;
using JsonSerializer = System.Text.Json.JsonSerializer;

internal static class JsonBufferProbe
{
    private sealed record Operation(string Op, int Value, bool Append);
    private sealed record Input(ushort[] Chars, int MaxChunk, int[] ErrorCalls, int[] ZeroCalls, Operation[] Operations);
    private sealed record ReadEvent(int Requested, int? Returned, int Position, string Error);
    private sealed class Source(Input input) : TextReader
    {
        internal int Position;
        internal List<ReadEvent> Reads = [];
        public override int Read(char[] buffer, int index, int count)
        {
            var call = Reads.Count;
            if (input.ErrorCalls.Contains(call)) {
                Reads.Add(new(count, null, Position, "IOException"));
                throw new IOException("injected character read failure");
            }
            var read = input.ZeroCalls.Contains(call) ? 0 : Math.Min(count, input.Chars.Length - Position);
            if (input.MaxChunk > 0) read = Math.Min(read, input.MaxChunk);
            for (var i = 0; i < read; i++) buffer[index + i] = (char)input.Chars[Position + i];
            Position += read;
            Reads.Add(new(count, read, Position, null));
            return read;
        }
    }
    private const BindingFlags Private = BindingFlags.Instance | BindingFlags.NonPublic;
    private static object Field(JsonTextReader reader, string name) => typeof(JsonTextReader).GetField(name, Private).GetValue(reader);
    private static object Call(JsonTextReader reader, string name, Type[] types, params object[] args) =>
        typeof(JsonTextReader).GetMethod(name, Private, null, types, null).Invoke(reader, args);
    internal static void Run(string input, string output)
    {
        using var writer = new StreamWriter(output, false, new UTF8Encoding(false));
        foreach (var line in File.ReadLines(input)) {
            var q = JsonSerializer.Deserialize<Input>(line);
            using var source = new Source(q);
            using var reader = new JsonTextReader(source) { DateParseHandling = DateParseHandling.None };
            Call(reader, "EnsureBuffer", []);
            var states = new List<object>();
            foreach (var op in q.Operations) {
                object result = null;
                string error = null;
                try {
                    switch (op.Op) {
                        case "Read": result = Call(reader, "ReadData", [typeof(bool), typeof(int)], op.Append, op.Value); break;
                        case "Ensure": result = Call(reader, "EnsureChars", [typeof(int), typeof(bool)], op.Value, op.Append); break;
                        case "Comment":
                            Call(reader, "ParseComment", [typeof(bool)], true);
                            result = ((string)reader.Value).Select(c => (ushort)c).ToArray();
                            break;
                        case "Keyword":
                        case "KeywordCtor":
                        case "MatchValue":
                            var stateField = typeof(JsonReader).GetField("_currentState", Private);
                            stateField.SetValue(reader, Enum.Parse(stateField.FieldType, op.Op == "KeywordCtor" ? "Constructor" : "Start"));
                            string[] words = ["true", "false", "null", "undefined", "NaN", "Infinity", "-Infinity", "new"];
                            result = Call(reader, op.Op == "MatchValue" ? "MatchValue" : "MatchValueWithTrailingSeparator", [typeof(string)], words[op.Value]);
                            break;
                        case "String":
                            var readType = typeof(JsonTextReader).Assembly.GetType("Newtonsoft.Json.ReadType");
                            Call(reader, "ParseString", [typeof(char), readType], (char)op.Value, Enum.Parse(readType, "Read"));
                            result = ((string)reader.Value).Select(c => (ushort)c).ToArray();
                            break;
                        case "Number":
                            Call(reader, "ShiftBufferIfNeeded", []);
                            var start = (int)Field(reader, "_charPos");
                            Call(reader, "ReadNumberIntoBuffer", []);
                            var end = (int)Field(reader, "_charPos");
                            result = ((char[])Field(reader, "_chars")).Skip(start).Take(end - start).Select(c => (ushort)c).ToArray();
                            break;
                        case "Shift": Call(reader, "ShiftBufferIfNeeded", []); break;
                        case "Advance":
                            var pos = (int)Field(reader, "_charPos");
                            var used = (int)Field(reader, "_charsUsed");
                            typeof(JsonTextReader).GetField("_charPos", Private).SetValue(reader, pos + Math.Min(op.Value, used - pos));
                            break;
                        default: throw new ArgumentException("unknown buffer operation");
                    }
                }
                catch (TargetInvocationException e) { error = e.InnerException.GetType().Name; }
                var chars = (char[])Field(reader, "_chars");
                var count = (int)Field(reader, "_charsUsed");
                states.Add(new {
                    Result = result, Error = error, Position = (int)Field(reader, "_charPos"),
                    LineStart = (int)Field(reader, "_lineStartPos"), LineNumber = (int)Field(reader, "_lineNumber"), Capacity = chars.Length,
                    Eof = (bool)Field(reader, "_isEndOfFile"),
                    Chars = chars.Take(count).Select(c => (ushort)c).ToArray()
                });
            }
            writer.WriteLine(JsonSerializer.Serialize(new { States = states, Reads = source.Reads, source.Position }));
        }
    }
}
