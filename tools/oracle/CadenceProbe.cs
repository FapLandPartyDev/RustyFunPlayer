using System.Globalization;
using System.Text.Json;
using MultiFunPlayer.Common;
using MultiFunPlayer.UI.Controls.ViewModels;

internal static class CadenceDispatcher
{
    internal static Action<Action> Queue;
    internal static void OnUIThread(Action action) => Queue(action);
}

namespace MultiFunPlayer.UI.Controls.ViewModels
{
    internal sealed partial class CadenceOracle
    {
        private const double uiUpdateInterval = 1d / 60d;
        private const double mediaLoopUpdateInterval = 1d / 10d;
        private double uiUpdateTime, mediaLoopUpdateTime, deltaTime;
        internal bool ValuesContentVisible;
        internal bool IsPlaying;
        internal double MediaPosition, MediaDuration;
        private bool IsSyncing => false;
        private double SyncProgress => 100;
        private readonly Dictionary<DeviceAxis, AxisState> AxisStates = DeviceAxis.All.ToDictionary(axis => axis, _ => new AxisState());
        internal readonly MediaLoopSegment MediaLoopSegment = new();
        internal readonly List<string> Notifications = [];
        internal Action<object> Published;
        private Stylet.IEventAggregator _eventAggregator => new Sink(Published);
        private sealed class Sink(Action<object> callback) : Stylet.IEventAggregator
        { public void Publish(object message) => callback(message); }
        private void NotifyOfPropertyChange(string property) => Notifications.Add(property);

        internal CadenceOracle()
        {
            foreach (var (axis, state) in AxisStates)
                state.PropertyChanged += (_, message) => Notifications.Add($"{axis.Name}.{message.PropertyName}");
        }

        internal int AfterTick(double elapsed, bool dirty)
        {
            deltaTime = elapsed;
            UpdateUi();
            UpdateMediaLoop();
            return IsPlaying || dirty ? 2 : 10;
        }
    }
}

internal static class CadenceProbe
{
    private static double Number(JsonElement value) => BitConverter.UInt64BitsToDouble(ulong.Parse(value.GetString(), NumberStyles.HexNumber, CultureInfo.InvariantCulture));
    private static double? Optional(JsonElement value) => value.ValueKind == JsonValueKind.Null ? null : Number(value);

    internal static void Run(string input, string output)
    {
        DeviceAxis.InitializeFromDevice(new DeviceSettings { Axes = [new() { Name = "L0", Enabled = true }, new() { Name = "R0", Enabled = true }] });
        using var writer = new StreamWriter(output, false, new System.Text.UTF8Encoding(false));
        foreach (var line in File.ReadLines(input))
        {
            using var document = JsonDocument.Parse(line);
            var oracle = new CadenceOracle();
            var queued = new Queue<Action>();
            var snapshots = new List<object>();
            foreach (var step in document.RootElement.GetProperty("Steps").EnumerateArray())
            {
                oracle.ValuesContentVisible = step.GetProperty("Visible").GetBoolean();
                oracle.IsPlaying = step.GetProperty("Playing").GetBoolean();
                oracle.MediaPosition = Number(step.GetProperty("Position"));
                oracle.MediaDuration = Number(step.GetProperty("Duration"));
                oracle.MediaLoopSegment.Clear();
                oracle.MediaLoopSegment.StartPosition = Optional(step.GetProperty("Start"));
                oracle.MediaLoopSegment.EndPosition = Optional(step.GetProperty("End"));
                var events = new List<object>();
                CadenceDispatcher.Queue = action => {
                    events.Add(new { Kind = "Ui" });
                    if (step.GetProperty("ThrowUi").GetBoolean()) throw new InvalidOperationException();
                    queued.Enqueue(action);
                };
                oracle.Published = message => {
                    if (message is not MediaSeekMessage seek) throw new InvalidOperationException("Unexpected cadence message");
                    events.Add(new { Kind = "Seek", Ticks = seek.Position.Ticks });
                    if (step.GetProperty("ThrowSeek").GetBoolean()) throw new InvalidOperationException();
                };
                int? sleep = null;
                string error = null;
                try { sleep = oracle.AfterTick(Number(step.GetProperty("Elapsed")), step.GetProperty("Dirty").GetBoolean()); }
                catch (Exception exception) { error = exception.GetType().Name; }
                oracle.Notifications.Clear();
                if (step.GetProperty("Flush").GetBoolean())
                    while (queued.TryDequeue(out var action)) action();
                snapshots.Add(new { Sleep = sleep, Error = error, Events = events, Queued = queued.Count, Notifications = oracle.Notifications.ToArray() });
            }
            writer.WriteLine(JsonSerializer.Serialize(snapshots));
        }
    }
}
