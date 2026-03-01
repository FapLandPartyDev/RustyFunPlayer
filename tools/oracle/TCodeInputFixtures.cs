using System.Globalization;
using MultiFunPlayer.Input.TCode;
using Stylet;

internal static class TCodeInputFixtures
{
    private sealed class Events : IEventAggregator
    {
        internal List<object> Values = [];
        internal int? ThrowAt;
        internal int Count;
        internal Action<object> OnPublish;
        public void Publish(object message) {
            static string Bits(double value) => BitConverter.DoubleToUInt64Bits(value).ToString("x16", CultureInfo.InvariantCulture);
            Values.Add(message switch {
                TCodeButtonGesture button => new { Kind = "button", Name = button.Button, State = (bool?)button.State, Value = (string)null, Delta = (string)null, Elapsed = (string)null },
                TCodeAxisGesture axis => new { Kind = "axis", Name = axis.Axis, State = (bool?)null, Value = Bits(axis.Value), Delta = Bits(axis.Delta), Elapsed = Bits(axis.DeltaTime) },
                _ => throw new InvalidOperationException("Unexpected gesture")
            });
            Count++;
            OnPublish?.Invoke(message);
            if (Count == ThrowAt) throw new InvalidOperationException("Fixture input observer failure");
        }
    }
    internal static object[] LiveCulture()
    {
        var saved = CultureInfo.CurrentCulture;
        try
        {
            return new[] { "negative-sign", "positive-digit-sign" }.Select(name =>
            {
                var culture = (CultureInfo)CultureInfo.InvariantCulture.Clone();
                CultureInfo.CurrentCulture = culture;
                var events = new Events();
                events.OnPublish = message =>
                {
                    if (message is not TCodeButtonGesture) return;
                    if (name == "negative-sign")
                        culture.NumberFormat.NegativeSign = culture.NumberFormat.NegativeSign == "-" ? "--" : "-";
                    else
                        culture.NumberFormat.PositiveSign = "1";
                };
                using var processor = new TCodeInputProcessor(events);
                string[] inputs = name == "negative-sign"
                    ? ["#switch:1\n$n:-1\n", "", "$n:-2\n"]
                    : ["#switch:1\n#later:1\n", ""];
                var steps = new List<object>();
                foreach (var input in inputs)
                {
                    events.Values.Clear();
                    string error = null;
                    try { processor.Parse(input); }
                    catch (Exception exception) { error = exception.GetType().Name; }
                    steps.Add(new { Input = input, Error = error, Events = events.Values.ToArray() });
                }
                return (object)new { Name = name, Steps = steps };
            }).ToArray();
        }
        finally
        {
            CultureInfo.CurrentCulture = saved;
        }
    }
    internal static object[] Generate()
    {
        var cases = new List<object>();
        string[][] fragments = [
            ["#button:", "1\n", "#button:0\n"],
            ["@L0:0\n@L0:32767\n$R0:0\n$R0:-32768\n", "@L0:32767\n$R0:32767\n", "@L0:1\n$R0:-99999\n"],
            ["$x:-1 @x:1 #b:1\n", "#b:1\n#b:1\n", "@x:0 $x:0\n"],
            ["#a:2 #b:1 @x:-1 @y:123456 $z:123456\n", "@:1 #:\n@x:1\r\n", "junk\n\n"],
            ["@a:١\n", "@b:2\n", ""],
            ["@😀:2 $α:-4 #😃:1\n", "@😀:4\n", "@😀:1\n"],
            ["@a:0\n@b:5\n#ok:1\n", "@a:2\n", "\n"],
            ["#a\0b:1 @c\0d:1 $é:-3\n", "@c\0d:0\n", "\n"],
            ["@x:𝟘\n@y:2\n", "$x:-０\n", "#a:11\n"]
        ];
        void Run(string[] chunks, int? throwAt, string cultureName = "") {
            var previousCulture = CultureInfo.CurrentCulture;
            CultureInfo.CurrentCulture = CultureInfo.GetCultureInfo(cultureName);
            var events = new Events { ThrowAt = throwAt };
            using var processor = new TCodeInputProcessor(events);
            var steps = new List<object>();
            foreach (var input in chunks) {
                string error = null;
                events.Values.Clear();
                try { processor.Parse(input); } catch (Exception exception) { error = exception.GetType().Name; }
                steps.Add(new { Input = input, Error = error, Events = events.Values.ToArray() });
            }
            cases.Add(new {
                Culture = cultureName, AsciiMinusAllowed = int.TryParse("-1", out _),
                ThrowAt = throwAt, Steps = steps
            });
            CultureInfo.CurrentCulture = previousCulture;
        }
        foreach (var chunks in fragments) foreach (var throwAt in new int?[] { null, 1, 3 }) Run(chunks, throwAt);
        var random = new Random(338101);
        string[] names = ["L0", "x", "name with spaces", "@nested", "foo:bar", "é", "😀", "#", ""];
        for (var sample = 0; sample < 80; sample++) {
            var text = new System.Text.StringBuilder();
            for (var index = 0; index < 12; index++) {
                text.Append("#@$"[random.Next(3)]).Append(names[random.Next(names.Length)]).Append(':');
                text.Append(random.Next(-99999, 100000).ToString(CultureInfo.InvariantCulture));
                text.Append(index % 3 == 0 ? '\n' : ' ');
            }
            text.Append('\n');
            var input = text.ToString();
            var chunks = new List<string>();
            var start = 0;
            // Split only at Unicode scalar boundaries: adapter decoding is a separate contract.
            foreach (var rune in input.EnumerateRunes()) {
                var size = rune.Utf16SequenceLength;
                chunks.Add(input.Substring(start, size));
                start += size;
            }
            Run(chunks.ToArray(), sample % 3 == 0 ? 2 : null);
        }
        foreach (var culture in new[] { "en-US", "sv-SE", "fi-FI", "ar-SA", "fa-IR" }) {
            Run(["$x:-1\n", "@y:1\n", ""], null, culture);
            Run(["$x:-0\n", "$x:1\n", "$x:-99999\n"], null, culture);
        }
        return cases.ToArray();
    }
    internal static object[] Serial()
    {
        byte[][][] cases = [
            [Enumerable.Range(0, 256).Select(value => (byte)value).Append((byte)'\n').ToArray()],
            [[(byte)'#', 255, 128, (byte)':', (byte)'1', (byte)'\n'],
             [(byte)'@', 233, (byte)':', (byte)'1', (byte)'\n'],
             [(byte)'$', 255, (byte)':', (byte)'-', (byte)'1', (byte)'\n']],
            [System.Text.Encoding.UTF8.GetBytes("#😀:1\n@😀:123\n$é:-4\n"),
             System.Text.Encoding.UTF8.GetBytes("@😀:0\n$é:0\n")]
        ];
        return cases.Select(chunks => {
            var events = new Events();
            using var processor = new TCodeInputProcessor(events);
            var steps = new List<object>();
            foreach (var bytes in chunks) {
                var text = System.Text.Encoding.ASCII.GetString(bytes);
                events.Values.Clear();
                processor.Parse(text);
                steps.Add(new { Bytes = bytes.Select(value => (int)value).ToArray(), Text = text, Events = events.Values.ToArray() });
            }
            return (object)new { Steps = steps };
        }).ToArray();
    }

}
