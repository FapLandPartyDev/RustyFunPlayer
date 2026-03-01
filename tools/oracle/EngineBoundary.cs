// Test-only WPF/Fody/clock/provider boundaries. EngineSource.cs retains the algorithms verbatim.
using System.ComponentModel;
using MultiFunPlayer.Common;
using MultiFunPlayer.Script;
using System.Windows;

namespace Stylet
{
    internal abstract class PropertyChangedBase;
    internal abstract class Screen : PropertyChangedBase
    {
        protected virtual void OnPropertyChanged(string propertyName) { }
    }
    internal interface IEventAggregator { void Publish(object message); void Publish(object message, string channel) => Publish(message); }
}
namespace PropertyChanged
{
    [AttributeUsage(AttributeTargets.Class)]
    internal sealed class AddINotifyPropertyChangedInterfaceAttribute : Attribute;
    [AttributeUsage(AttributeTargets.Property)]
    internal sealed class DoNotNotifyAttribute : Attribute;
    [AttributeUsage(AttributeTargets.Property)]
    internal sealed class DependsOnAttribute(params string[] propertyNames) : Attribute
    {
        public string[] PropertyNames { get; } = propertyNames;
    }
    [AttributeUsage(AttributeTargets.Method)]
    internal sealed class SuppressPropertyChangedWarningsAttribute : Attribute;
}
namespace MultiFunPlayer.Common
{
    internal sealed class ObservableConcurrentCollection<T> : System.Collections.ObjectModel.ObservableCollection<T>
    {
        public ObservableConcurrentCollection() { }
        public ObservableConcurrentCollection(IEnumerable<T> elements) : base(elements) { }
    }
    // Original Messages.cs overloads: new() means null/all, while an explicit
    // empty params array means no axes. A params-only stub loses that contract.
    public sealed record SyncRequestMessage(IReadOnlyList<DeviceAxis> Axes = null)
    {
        public SyncRequestMessage(params DeviceAxis[] axes) : this(axes?.AsEnumerable()) { }
        public SyncRequestMessage(IEnumerable<DeviceAxis> axes) : this(axes?.ToList().AsReadOnly()) { }
    }
    internal sealed record MediaPositionChangedMessage(TimeSpan Position, bool ForceSeek = false);
    internal sealed record MediaPlayingChangedMessage(bool IsPlaying);
    internal sealed record MediaSpeedChangedMessage(double Speed);
    internal sealed record ScriptChangedMessage(DeviceAxis Axis, IScriptResource Script);

    // Only Set is used by the extracted update algorithm. Scheduling and polling
    // remain separate integration requirements; this boundary captures emitted values.
    internal sealed class BroadcastEvent<T> where T : class
    {
        public T Value { get; private set; }
        public int Count { get; private set; }
        public void Set(T value) { Value = value; Count++; }
    }
}
namespace MultiFunPlayer.UI.Controls.ViewModels
{
    [DisplayName("Random")]
    internal sealed class RandomMotionProvider;

    internal sealed partial class AxisState
    {
        public event PropertyChangedEventHandler PropertyChanged;
    }

    internal sealed class ControlledMotionProviders
    {
        public Dictionary<DeviceAxis, double> Values { get; } = [];
        public Dictionary<DeviceAxis, double> Next { get; } = [];
        public HashSet<DeviceAxis> Updated { get; } = [];
        public List<object> Calls { get; } = [];
        public void Update(DeviceAxis axis, string name, double deltaTime)
        {
            Updated.Add(axis);
            Calls.Add(new { Axis = axis.Name, Name = name, Elapsed = BitConverter.DoubleToUInt64Bits(deltaTime).ToString("x16", System.Globalization.CultureInfo.InvariantCulture) });
            Values[axis] = Next.GetValueOrDefault(axis, double.NaN);
        }
        public double GetValue(DeviceAxis axis) => Values.GetValueOrDefault(axis, double.NaN);
    }

    internal sealed partial class EngineOracle
    {
        private static readonly NLog.Logger Logger = NLog.LogManager.GetCurrentClassLogger();
        private double deltaTime;
        internal sealed class LifecycleEvents : Stylet.IEventAggregator
        {
            public List<ScriptChangedMessage> Changes { get; } = [];
            public List<MediaSeekMessage> Seeks { get; } = [];
            internal bool Throw;
            internal Action<ScriptChangedMessage> Callback;
            public void Publish(object message) {
                if (message is MediaSeekMessage seek) { Seeks.Add(seek); return; }
                if (message is not ScriptChangedMessage change) return;
                Changes.Add(change);
                Callback?.Invoke(change);
                if (Throw) throw new InvalidOperationException("Fixture script observer failure");
            }
        }
        internal LifecycleEvents Events { get; } = new();
        private Stylet.IEventAggregator _eventAggregator => Events;
        public double MediaDuration { get; set; }
        public MultiFunPlayer.MediaSource.MediaResource.MediaResourceInfo MediaResource { get; set; }
        public List<MultiFunPlayer.MediaSource.MediaResource.Modifier.IMediaPathModifier> MediaPathModifiers { get; } = [];
        // The synchronous ReloadAxes prelude is retained in LifecycleSource.cs.
        // Search dispatch, result application and completion remain a boundary.
        internal Action<EngineOracle> ReloadBoundary;
        internal bool SyncBypass => _syncBypass;
        public MediaLoopSegment MediaLoopSegment { get; } = new();
        public bool IsSyncing => AxisStates.Values.Any(state => state.SyncTime > 0);
        public double SyncProgress => !IsSyncing ? 100 : GetSyncProgress(AxisStates.Values.Max(state => state.SyncTime), SyncSettings.Duration) * 100;
        private void NotifyOfPropertyChange(string property) { }
        internal void AssignScript(DeviceAxis axis, IScriptResource script) => SetScript(axis, script);
        internal void RefreshLinks(params DeviceAxis[] axes) => UpdateLinkScriptFor(axes);
        internal void ResetClock() => InvalidateMediaState();
        internal void Synchronize(bool value, params DeviceAxis[] axes) => ResetSync(value, axes);
        internal double InternalPosition => _internalMediaPosition;
        internal void SetSyncBypassForFixture(bool value) => _syncBypass = value;
        private double _internalMediaPosition;
        private bool _syncBypass = false;
        public bool IsPlaying { get; set; }
        public double PlaybackSpeed { get; set; } = 1;
        public double MediaPosition { get; set; }
        public double GlobalOffset { get; set; }
        public SyncSettings SyncSettings { get; } = new();
        public ControlledMotionProviders MotionProviderManager { get; } = new();
        public Dictionary<DeviceAxis, AxisModel> AxisModels { get; } = DeviceAxis.All.ToDictionary(axis => axis, axis => new AxisModel(axis));
        public Dictionary<DeviceAxis, AxisState> AxisStates { get; }
        public Dictionary<DeviceAxis, AxisSettings> AxisSettings { get; }
        public Dictionary<DeviceAxis, KeyframeCollection> AxisKeyframes { get; }
        public Dictionary<DeviceAxis, ChapterCollection> AxisChapters => AxisModels.ToDictionary(pair => pair.Key, pair => pair.Value.Script?.Chapters);
        private readonly Dictionary<DeviceAxis, AxisStateUpdateContext> contexts;

        public EngineOracle()
        {
            AxisStates = AxisModels.ToDictionary(pair => pair.Key, pair => pair.Value.State);
            AxisSettings = AxisModels.ToDictionary(pair => pair.Key, pair => pair.Value.Settings);
            AxisKeyframes = AxisModels.ToDictionary(pair => pair.Key, pair => pair.Value.Script?.Keyframes);
            contexts = AxisModels.ToDictionary(pair => pair.Key, pair => new AxisStateUpdateContext(pair.Value));
        }
        // Raw state injection intentionally omits production lifecycle notifications,
        // lock/link handling, index invalidation and synchronization resets.
        public void SetRawScript(DeviceAxis axis, IScriptResource script)
        {
            AxisModels[axis].Script = script;
            AxisKeyframes[axis] = script?.Keyframes;
        }
        public void SetRawMediaPosition(double position) => _internalMediaPosition = MediaPosition = position;
        public bool Tick(double elapsed)
        {
            foreach (var (axis, model) in AxisModels) AxisKeyframes[axis] = model.Script?.Keyframes;
            deltaTime = elapsed;
            MotionProviderManager.Updated.Clear();
            MotionProviderManager.Calls.Clear();
            return UpdateValues();
        }
    }
}
