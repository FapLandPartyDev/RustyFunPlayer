using System.Globalization;
using System.Reflection;
using System.Text.Json;
using System.Windows;
using MultiFunPlayer.Common;
using MultiFunPlayer.MotionProvider.ViewModels;
using Stylet;

ReferenceDependencies.Verify();
CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
DeviceAxis.InitializeFromDevice(new DeviceSettings {
    OutputPrecision = 4, Axes = [new DeviceAxisSettings { Name = "L0", DefaultValue = .5 }]
});
var cases = new List<object>();
string Bits(double value) => BitConverter.DoubleToUInt64Bits(value).ToString("x16", CultureInfo.InvariantCulture);
foreach (var first in new[] { 1d, 0d, -0d, double.NaN })
foreach (var second in new[] { 1d, 0d, -0d, double.NaN }) {
    var events = new Events();
    var provider = new CustomCurveMotionProvider(DeviceAxis.Parse("L0"), events);
    var steps = new List<object>();
    void Apply(string operation, object input, Action action) {
        string error = null;
        try { action(); } catch (Exception exception) { error = exception.GetType().Name; }
        steps.Add(new {
            Operation = operation, Input = input, Error = error, Value = Bits(provider.Value), Time = Bits(provider.Time),
            Pending = (bool)provider.GetType().GetField("_pendingRefreshFlag", BindingFlags.Instance | BindingFlags.NonPublic).GetValue(provider),
            SyncRequests = events.Count
        });
    }
    Apply("duration", Bits(first), () => provider.Duration = first);
    Apply("points", null, () => provider.Points = [new(.2, .1), new(.8, .9)]);
    Apply("update", Bits(.1), () => provider.Update(.1));
    Apply("looping", false, () => provider.IsLooping = false);
    Apply("duration", Bits(second), () => provider.Duration = second);
    Apply("update", Bits(.1), () => provider.Update(.1));
    cases.Add(new { Steps = steps });
}
File.WriteAllText(args[0], JsonSerializer.Serialize(new {
    Runtime = Environment.Version.ToString(), Weaver = "PropertyChanged.Fody 4.1.0 / Fody 6.9.3",
    Scope = "Original provider source; INotifyPropertyChanged-compatible Screen boundary; no WPF visual lifecycle",
    Cases = cases
}, new JsonSerializerOptions { WriteIndented = true }));

internal sealed class Events : IEventAggregator
{
    internal int Count;
    public void Publish(object message) { if (message is SyncRequestMessage) Count++; }
}
