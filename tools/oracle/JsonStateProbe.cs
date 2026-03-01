using System.Reflection;
using System.Globalization;
using System.Text;
using System.Text.Json;
using Newtonsoft.Json;
using JsonSerializer = System.Text.Json.JsonSerializer;

internal static class JsonStateProbe
{
    private sealed record Operation(string Op, string Token, ushort[] Name, bool UpdateIndex);
    private sealed record Input(int? MaxDepth, bool Multiple, Operation[] Operations, ushort[] NegativeSign);
    private sealed class Reader : JsonReader
    {
        public override bool Read() => false;
        internal void Set(JsonToken token, string value, bool updateIndex) => SetToken(token, value, updateIndex);
        internal void Post(bool updateIndex) => typeof(JsonReader).GetMethod("SetPostValueState", BindingFlags.Instance | BindingFlags.NonPublic).Invoke(this, [updateIndex]);
        internal void Based() => SetStateBasedOnCurrent();
        internal string StateName => CurrentState.ToString();
        internal bool Exceeded => (bool)typeof(JsonReader).GetField("_hasExceededMaxDepth", BindingFlags.Instance | BindingFlags.NonPublic).GetValue(this);
        internal int Index {
            get {
                var position = typeof(JsonReader).GetField("_currentPosition", BindingFlags.Instance | BindingFlags.NonPublic).GetValue(this);
                return (int)position.GetType().GetField("Position", BindingFlags.Instance | BindingFlags.NonPublic).GetValue(position);
            }
        }
    }

    internal static void Run(string input, string output)
    {
        using var writer = new StreamWriter(output, false, new UTF8Encoding(false));
        foreach (var line in File.ReadLines(input)) {
            var q = JsonSerializer.Deserialize<Input>(line);
            var culture = (CultureInfo)CultureInfo.InvariantCulture.Clone();
            if (q.NegativeSign is not null) culture.NumberFormat.NegativeSign = new string(q.NegativeSign.Select(c => (char)c).ToArray());
            CultureInfo.CurrentCulture = culture;
            using var reader = new Reader { MaxDepth = q.MaxDepth, SupportMultipleContent = q.Multiple };
            var states = new List<object>();
            foreach (var op in q.Operations) {
                string error = null;
                try {
                    switch (op.Op) {
                        case "Set": reader.Set(Enum.Parse<JsonToken>(op.Token), op.Name is null ? null : new string(op.Name.Select(c => (char)c).ToArray()), op.UpdateIndex); break;
                        case "Post": reader.Post(op.UpdateIndex); break;
                        case "Base": reader.Based(); break;
                        case "Close": reader.Close(); break;
                        default: throw new ArgumentException("Unknown state operation");
                    }
                }
                catch (Exception e) { error = (e is TargetInvocationException t ? t.InnerException : e).GetType().Name; }
                ushort[] path = null;
                string pathError = null;
                try { path = reader.Path.Select(c => (ushort)c).ToArray(); }
                catch (Exception e) { pathError = e.GetType().Name; }
                states.Add(new { Error = error, Path = path, PathError = pathError, reader.Depth, reader.Index,
                    reader.Exceeded, State = reader.StateName, Token = reader.TokenType.ToString() });
            }
            writer.WriteLine(JsonSerializer.Serialize(states));
        }
    }
}
