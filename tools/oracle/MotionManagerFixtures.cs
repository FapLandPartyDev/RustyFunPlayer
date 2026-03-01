using System.Globalization;
using System.Reflection;
using MultiFunPlayer.Common;
using MultiFunPlayer.MotionProvider;
using MultiFunPlayer.MotionProvider.ViewModels;
using Stylet;

namespace MultiFunPlayer.MotionProvider
{
    // Construction replaces reflection/factory discovery only. Get/Update methods
    // are unchanged upstream source in MotionManagerSource.cs.
    internal sealed partial class MotionManagerOracle
    {
        private readonly Dictionary<Type, string> _motionProviderNames;
        private readonly Dictionary<DeviceAxis, Dictionary<string, IMotionProvider>> _motionProviders;
        private readonly Dictionary<DeviceAxis, double> _values;
        internal MotionManagerOracle(Dictionary<DeviceAxis, Dictionary<string, IMotionProvider>> providers)
        {
            _motionProviders = providers;
            _motionProviderNames = providers.Values.SelectMany(map => map.Values).Select(provider => provider.GetType())
                .Distinct().ToDictionary(type => type, type => type.GetCustomAttribute<System.ComponentModel.DisplayNameAttribute>().DisplayName);
            _values = DeviceAxis.All.ToDictionary(a => a, _ => double.NaN);
        }
    }
}

internal static class MotionManagerFixtures
{
    private sealed class Events : IEventAggregator
    {
        internal CustomCurveMotionProvider Curve;
        internal bool Throw;
        internal List<string> Values = [];
        public void Publish(object message) {
            if (message is not SyncRequestMessage) return;
            Values.Add(Bits(Curve.Value));
            if (Throw) throw new InvalidOperationException("Fixture manager observer failure");
        }
    }
    private static string Bits(double value) => BitConverter.DoubleToUInt64Bits(value).ToString("x16", CultureInfo.InvariantCulture);
    internal static object Generate()
    {
        var events = new Events();
        var providers = DeviceAxis.All.Select((axis, index) => (axis, index)).ToDictionary(pair => pair.axis, pair => {
            var random = new RandomMotionProvider(pair.axis, events);
            random.GetType().GetField("_noise", BindingFlags.Instance | BindingFlags.NonPublic).SetValue(random, new OpenSimplex(23006 + pair.index));
            IMotionProvider[] values = [random, new PatternMotionProvider(pair.axis, events),
                new CustomCurveMotionProvider(pair.axis, events), new LoopingScriptMotionProvider(pair.axis, events)];
            return values.ToDictionary(provider => provider.Name);
        });
        var manager = new MotionManagerOracle(providers);
        var stroke = DeviceAxis.Parse("L0");
        var curve = manager.GetMotionProvider<CustomCurveMotionProvider>(stroke);
        curve.Duration = .1;
        curve.Points = [new(0, .4), new(.1, .6)];
        curve.OnPointsChanged(null, curve.Points);
        curve.IsLooping = false;
        curve.OnIsLoopingChanged();
        events.Curve = curve;
        var steps = new List<object>();
        void Apply(string operation, string axisName = "L0", string name = null, double elapsed = 0) {
            var axis = DeviceAxis.Parse(axisName);
            string error = null;
            try {
                if (operation == "update") manager.Update(axis, name, elapsed);
                else if (operation == "reset") curve.Reset();
                else if (operation == "throw") events.Throw = true;
                else if (operation == "recover") events.Throw = false;
            } catch (Exception exception) { error = exception.GetType().Name; }
            steps.Add(new {
                Operation = operation, Axis = axisName, Name = name, Elapsed = Bits(elapsed), Error = error,
                Cached = new[] { "L0", "R0" }.Select(id => Bits(manager.GetValue(DeviceAxis.Parse(id)))).ToArray(),
                Values = new[] { "L0", "R0" }.Select(id => new[] { "Random", "Pattern", "Custom Curve", "Looping Script" }
                    .Select(provider => Bits(manager.GetMotionProvider(DeviceAxis.Parse(id), provider).Value)).ToArray()).ToArray(),
                SyncValues = events.Values.ToArray()
            });
        }
        Apply("initial"); Apply("update", name: "unknown", elapsed: .2);
        Apply("update", name: "Pattern", elapsed: .2); Apply("update", name: "Random", elapsed: .2);
        Apply("update", name: "Pattern", elapsed: .2); Apply("update", name: "Looping Script", elapsed: .2);
        Apply("update", name: "Custom Curve", elapsed: .2); Apply("throw");
        Apply("update", name: "Custom Curve", elapsed: .2); Apply("recover");
        Apply("update", name: "Custom Curve", elapsed: .2); Apply("reset");
        Apply("update", name: "Custom Curve", elapsed: .2); Apply("update", name: "Custom Curve", elapsed: .2);
        Apply("update", name: "unknown", elapsed: .2);
        Apply("update", "R0", "Random", .2); Apply("update", "R0", "Pattern", .2);
        Apply("update", name: "Pattern", elapsed: .2); Apply("update", name: "Random", elapsed: .2);
        return new { Seed = 23006, Steps = steps };
    }
}
