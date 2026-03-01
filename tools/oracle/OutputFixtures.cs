using System.Globalization;
using MultiFunPlayer.Common;
using MultiFunPlayer.OutputTarget;
using MultiFunPlayer.UI.Controls.ViewModels;

namespace MultiFunPlayer.OutputTarget
{
    internal sealed class OutputSerialBoundary
    {
        internal Action OnWrite;
        internal bool Fail;
        internal List<string> Writes { get; } = [];
        public bool IsOpen => true;
        internal void Write(string commands) {
            Writes.Add(commands);
            OnWrite?.Invoke();
            if (Fail) throw new IOException("Fixture transport failure");
        }
    }

    internal sealed class OutputValuesBoundary
    {
        internal Dictionary<DeviceAxis, double> Values = DeviceAxis.All.ToDictionary(axis => axis, _ => .5);
        internal DeviceAxis FailAt;
        internal List<string> Reads { get; } = [];
        internal double GetValue(DeviceAxis axis) {
            Reads.Add(axis.Name);
            if (axis == FailAt) throw new InvalidOperationException("Fixture provider failure");
            return Values[axis];
        }
    }

    internal partial class OutputOracle
    {
        private static readonly NLog.Logger Logger = NLog.LogManager.GetCurrentClassLogger();
        private const string SelectedSerialPortDeviceId = "fixture";
        private readonly OutputValuesBoundary _valueProvider = new();
        internal OutputValuesBoundary Provider => _valueProvider;
        internal Dictionary<DeviceAxis, DeviceAxisSettings> AxisSettings = DeviceAxis.All.ToDictionary(axis => axis, _ => new DeviceAxisSettings());
        private readonly Dictionary<DeviceAxis, double> currentValues = DeviceAxis.All.ToDictionary(axis => axis, _ => double.NaN);
        private readonly Dictionary<DeviceAxis, double> lastSentValues = DeviceAxis.All.ToDictionary(axis => axis, _ => double.NaN);
        internal void Sample(OutputSerialBoundary serial, TCodeThreadFixedUpdateContext context, double elapsed, Action beforeFrame) {
            GetValues(currentValues);
            beforeFrame();
            Fixed(serial, context, elapsed);
        }
        internal object[] Cached() => DeviceAxis.All.Select(axis => (object)new {
            Axis = axis.Name, Current = OutputFixtures.Bits(currentValues[axis]), LastSent = OutputFixtures.Bits(lastSentValues[axis])
        }).ToArray();
    }
}

internal static class OutputFixtures
{
    internal static string Bits(double value) => BitConverter.DoubleToUInt64Bits(value).ToString("x16", CultureInfo.InvariantCulture);
    internal static object[] Generate()
    {
        var cases = new List<object>();
        foreach (var name in new[] { "dirty-and-enabled", "all-and-offload", "provider-failure", "write-failure", "disable-during-write", "change-after-sampling", "polled" }) {
            var oracle = new OutputOracle();
            var context = new TCodeThreadFixedUpdateContext();
            var random = new Random(785313);
            var steps = new List<object>();
            for (var index = 0; index < 128; index++) {
                var elapsed = new[] { .00001, .01, .01025, .033, -.1, 0d }[index % 6];
                var values = DeviceAxis.All.ToDictionary(axis => axis, axis => index < 4 ? .5 : random.NextDouble() * 4 - 2);
                if (index % 11 == 0) values[DeviceAxis.All[0]] = double.NaN;
                if (index % 13 == 0) values[DeviceAxis.All[1]] = double.PositiveInfinity;
                oracle.Provider.Values = values;
                oracle.Provider.Reads.Clear();
                context.SendDirtyValuesOnly = name != "all-and-offload";
                context.OffloadElapsedTime = name == "all-and-offload" || index % 7 == 0;
                foreach (var (axis, settings) in oracle.AxisSettings) {
                    settings.Enabled = index % 5 != 0 || axis != DeviceAxis.All[2];
                    settings.Minimum = index < 4 ? 0 : random.NextDouble() * 2 - 1;
                    settings.Maximum = index < 4 ? 1 : random.NextDouble() * 2;
                }
                var settingsBefore = oracle.AxisSettings.Select(pair => new {
                    Axis = pair.Key.Name, pair.Value.Enabled,
                    Minimum = Bits(pair.Value.Minimum), Maximum = Bits(pair.Value.Maximum)
                }).ToArray();
                var disable = name == "disable-during-write" ? DeviceAxis.All[0] : null;
                oracle.Provider.FailAt = name == "provider-failure" ? DeviceAxis.All[3] : null;
                var serial = new OutputSerialBoundary { Fail = name == "write-failure", OnWrite = () => { if (disable != null) oracle.AxisSettings[disable].Enabled = false; } };
                string error = null;
                var polledAxis = DeviceAxis.All[index % DeviceAxis.All.Length];
                var target = index % 17 == 0 ? double.NaN : values[polledAxis];
                try {
                    if (name == "polled") oracle.Polled(serial, polledAxis, new DeviceAxisAutoHomeEvent(target, elapsed));
                    else oracle.Sample(serial, context, elapsed, () => {
                        if (name != "change-after-sampling") return;
                        oracle.AxisSettings[DeviceAxis.All[0]].Enabled = false;
                        oracle.AxisSettings[DeviceAxis.All[1]].Minimum = .2;
                        oracle.AxisSettings[DeviceAxis.All[1]].Maximum = .8;
                    });
                } catch (IOException) { error = "write"; }
                catch (InvalidOperationException) { error = "provider"; }
                steps.Add(new {
                    Elapsed = Bits(elapsed), Values = DeviceAxis.All.Select(axis => Bits(values[axis])).ToArray(),
                    Settings = settingsBefore, context.SendDirtyValuesOnly, context.OffloadElapsedTime,
                    DisableDuringWrite = disable?.Name, ChangeAfterSampling = name == "change-after-sampling", FailAt = oracle.Provider.FailAt?.Name,
                    FailWrite = serial.Fail, PolledAxis = name == "polled" ? polledAxis.Name : null, PolledTarget = Bits(target),
                    Error = error, Writes = serial.Writes.ToArray(), Reads = oracle.Provider.Reads.ToArray(), Cached = oracle.Cached()
                });
                if (error != null) break;
            }
            cases.Add(new { Name = name, Steps = steps });
        }
        return cases.ToArray();
    }
}
