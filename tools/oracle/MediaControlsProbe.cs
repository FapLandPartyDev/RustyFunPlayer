using System.Globalization;
using System.Reflection;
using System.Text.Json;
using MultiFunPlayer.Common;
using MultiFunPlayer.Script;
using MultiFunPlayer.UI.Controls.ViewModels;

internal static class MediaControlsProbe
{
    private static double Number(JsonElement value) => BitConverter.UInt64BitsToDouble(ulong.Parse(value.GetString(), NumberStyles.HexNumber, CultureInfo.InvariantCulture));
    private static string Bits(double? value) => value.HasValue ? BitConverter.DoubleToUInt64Bits(value.Value).ToString("x16", CultureInfo.InvariantCulture) : null;

    internal static void Run(string input, string output)
    {
        DeviceAxis.InitializeFromDevice(new DeviceSettings { Axes = [new() { Name = "L0", Enabled = true }, new() { Name = "R0", Enabled = true }] });
        using var writer = new StreamWriter(output, false, new System.Text.UTF8Encoding(false));
        foreach (var line in File.ReadLines(input))
        {
            using var document = JsonDocument.Parse(line);
            var value = document.RootElement;
            var engine = new EngineOracle();
            var scripts = value.GetProperty("Scripts").EnumerateArray().ToArray();
            for (var index = 0; index < DeviceAxis.All.Length; index++) {
                var script = scripts[index];
                if (script.ValueKind == JsonValueKind.Null) continue;
                var keyframes = script.GetProperty("Frames");
                var chapters = script.GetProperty("Chapters");
                var frames = keyframes.ValueKind == JsonValueKind.Null ? null
                    : new KeyframeCollection(keyframes.EnumerateArray().Select(frame => new Keyframe(Number(frame[0]), Number(frame[1]))));
                var chapterCollection = chapters.ValueKind == JsonValueKind.Null ? null
                    : new ChapterCollection(chapters.EnumerateArray().Select(chapter => new Chapter(null, Number(chapter[0]), Number(chapter[1]))));
                engine.SetRawScript(DeviceAxis.All[index], new ScriptResource(null, null, frames, chapterCollection, null));
            }
            var snapshots = new List<object>();
            foreach (var step in value.GetProperty("Steps").EnumerateArray()) {
                engine.MediaDuration = Number(step.GetProperty("Duration"));
                engine.SetRawMediaPosition(Number(step.GetProperty("Position")));
                var indices = step.GetProperty("Indices").EnumerateArray().Select(item => item.GetInt32()).ToArray();
                for (var index = 0; index < indices.Length; index++) engine.AxisStates[DeviceAxis.All[index]].Index = indices[index];
                engine.Events.Seeks.Clear();
                var argument = Number(step.GetProperty("Argument"));
                var other = Number(step.GetProperty("Other"));
                var command = step.GetProperty("Command").GetString();
                string error = null;
                try {
                    if (command == "time") Invoke("SeekMediaToTime", argument);
                    else if (command == "percent") Invoke("SeekMediaToPercent", argument);
                    else if (command == "script-start") Invoke("SeekMediaToScriptStart", argument, step.GetProperty("OnlyBefore").GetBoolean());
                    else if (command == "gap") {
                        var axes = step.GetProperty("Axes");
                        var selected = axes.ValueKind == JsonValueKind.Null ? null : axes.EnumerateArray().Select(axis => DeviceAxis.All[axis.GetInt32()]).ToArray();
                        typeof(EngineOracle).GetMethod("SkipGap", BindingFlags.NonPublic | BindingFlags.Instance, null, [typeof(IEnumerable<DeviceAxis>), typeof(double)], null).Invoke(engine, [selected, argument]);
                    }
                    else if (command == "start") engine.SetMediaLoopStart(argument);
                    else if (command == "end") engine.SetMediaLoopEnd(argument);
                    else if (command == "loop") engine.SetMediaLoop(argument, other);
                    else if (command == "chapter") engine.SetMediaLoopFromCurrentChapter();
                    else if (command == "clear") engine.ClearMediaLoop();
                    else throw new InvalidOperationException("Unknown control command");
                }
                catch (Exception exception) { error = (exception is TargetInvocationException reflected ? reflected.InnerException : exception).GetType().Name; }
                snapshots.Add(new { Error = error, Seeks = engine.Events.Seeks.Select(seek => seek.Position.Ticks).ToArray(), Start = Bits(engine.MediaLoopSegment.StartPosition), End = Bits(engine.MediaLoopSegment.EndPosition) });
                void Invoke(string name, params object[] arguments) => typeof(EngineOracle).GetMethod(name, BindingFlags.NonPublic | BindingFlags.Instance).Invoke(engine, arguments);
            }
            writer.WriteLine(JsonSerializer.Serialize(snapshots));
        }
    }
}
