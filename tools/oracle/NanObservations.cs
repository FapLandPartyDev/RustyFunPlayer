using System.Globalization;
using System.Text.Json.Nodes;
using System.Windows;
using MultiFunPlayer.Common;
using MultiFunPlayer.Script;
using MultiFunPlayer.UI.Controls.ViewModels;

// Recheck recorded variants; never learn or silently approve new NaN payloads.
internal static class NanObservations
{
    internal static void Verify(string path)
    {
        var fixture = JsonNode.Parse(File.ReadAllText(path));
        var cases = fixture["cases"].AsArray();
        var observed = new HashSet<string>[cases.Count];
        for (var index = 0; index < cases.Count; index++) observed[index] = [];
        void Check()
        {
            for (var index = 0; index < cases.Count; index++) {
                var item = cases[index];
                var actual = Run(item["input"], finite: false);
                if (!JsonNode.DeepEquals(actual, item["before"]) && !JsonNode.DeepEquals(actual, item["after"]))
                    throw new InvalidOperationException($"Unobserved original trace for {item["input"]["name"]}: {actual}");
                observed[index].Add(actual[0]["states"][0]["State"]["ScriptValue"].GetValue<string>());
            }
        }

        Check();
        // Warm the unchanged arithmetic under normal runtime tiering. Scheduling
        // is nondeterministic: seeing both variants is diagnostic, not required.
        for (var index = 0; index < 12000; index++) {
            Run(cases[index % cases.Count]["input"], finite: true);
            if (index % 64 == 0) { Check(); Thread.Sleep(2); }
        }
        Check();
        for (var index = 0; index < cases.Count; index++)
            Console.WriteLine($"Observed original NaNs {cases[index]["input"]["name"]}: {string.Join(",", observed[index].Order())}");
    }

    private static JsonNode Run(JsonNode input, bool finite)
    {
        var engine = new EngineOracle();
        Apply(engine.SyncSettings, input["sync"].AsObject());
        engine.GlobalOffset = Number(input["global"]);
        engine.SetRawMediaPosition(Number(input["position"]));
        foreach (var setup in input["axes"].AsArray()) {
            var axis = DeviceAxis.Parse(setup["id"].GetValue<string>());
            Apply(engine.AxisSettings[axis], setup["settings"].AsObject());
            engine.AxisStates[axis].Value = Number(setup["initial"]["Value"]);
            engine.AxisStates[axis].Speed = Number(setup["initial"]["Speed"]);
            if (finite) engine.AxisSettings[axis].ScriptScale = 1;
            if (setup["frames"] is JsonArray frames) {
                var keyframes = frames.Select(frame => new Keyframe(Number(frame["Position"]), finite ? .25 : Number(frame["Value"])));
                engine.SetRawScript(axis, new ScriptResource("test", "test", new KeyframeCollection(keyframes), null, null));
            }
            engine.MotionProviderManager.Values[axis] = Number(setup["provider"]);
            var actualInitial = System.Text.Json.JsonSerializer.SerializeToNode(EngineTickFixtures.State(engine.AxisStates[axis]));
            if (!JsonNode.DeepEquals(actualInitial, setup["initial"]))
                throw new InvalidOperationException($"Initial state differs for {axis.Name}");
        }
        var result = new JsonArray();
        foreach (var step in input["steps"].AsArray()) {
            engine.IsPlaying = step["playing"].GetValue<bool>();
            engine.PlaybackSpeed = Number(step["speed"]);
            foreach (var axis in DeviceAxis.All) engine.MotionProviderManager.Next[axis] = Number(step["provider"]);
            var dirty = engine.Tick(Number(step["elapsed"]));
            result.Add(System.Text.Json.JsonSerializer.SerializeToNode(new {
                error = (string)null, dirty, position = Bits(engine.MediaPosition),
                states = DeviceAxis.All.Select(axis => new { Axis = axis.Name, State = EngineTickFixtures.State(engine.AxisStates[axis]) }).ToArray(),
                calls = engine.MotionProviderManager.Calls.ToArray()
            }));
        }
        return result;
    }

    private static void Apply(object target, JsonObject fields)
    {
        foreach (var (name, node) in fields) {
            var property = target.GetType().GetProperty(name) ?? throw new InvalidOperationException($"Unknown setting {name}");
            object value = null;
            if (node != null) {
                var type = property.PropertyType;
                if (type == typeof(double)) value = Number(node);
                else if (type == typeof(DeviceAxis)) value = DeviceAxis.Parse(node.GetValue<string>());
                else if (type == typeof(string)) value = node.GetValue<string>();
                else if (type == typeof(bool)) value = node.GetValue<bool>();
                else if (type.IsEnum) value = Enum.Parse(type, node.GetValue<string>());
                else if (type == typeof(ObservableConcurrentCollection<Point>)) {
                    var points = new ObservableConcurrentCollection<Point>();
                    foreach (var point in node.AsArray()) points.Add(new Point(Number(point["Input"]), Number(point["Output"])));
                    value = points;
                } else throw new InvalidOperationException($"Unsupported setting {name}");
            }
            property.SetValue(target, value);
        }
    }

    private static double Number(JsonNode value) => BitConverter.UInt64BitsToDouble(ulong.Parse(value.GetValue<string>(), NumberStyles.HexNumber, CultureInfo.InvariantCulture));
    private static string Bits(double value) => BitConverter.DoubleToUInt64Bits(value).ToString("x16", CultureInfo.InvariantCulture);
}
