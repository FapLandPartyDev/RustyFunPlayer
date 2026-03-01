// Generated from unchanged MIT upstream source (Yoooi); do not edit.
using System.Collections.Specialized;
using System.ComponentModel;
using System.IO;
using System.Reflection;
using System.Windows;
using MultiFunPlayer.Common;
using MultiFunPlayer.Script;
using Newtonsoft.Json;
using PropertyChanged;
using Stylet;

namespace MultiFunPlayer.MotionProvider;

internal abstract class AbstractMotionProvider : Screen, IMotionProvider
{
    private readonly DeviceAxis _target;
    private readonly IEventAggregator _eventAggregator;

    public string Name { get; init; }
    [DoNotNotify] public double Value { get; protected set; }

    [JsonProperty] public double Speed { get; set; } = 1;
    [JsonProperty] public double Minimum { get; set; } = 0;
    [JsonProperty] public double Maximum { get; set; } = 1;

    protected AbstractMotionProvider(DeviceAxis target, IEventAggregator eventAggregator)
    {
        _target = target;
        _eventAggregator = eventAggregator;

        Name = GetType().GetCustomAttribute<DisplayNameAttribute>(inherit: false).DisplayName;
    }

    protected override void OnPropertyChanged(string propertyName)
    {
        if (ShouldSyncOnPropertyChanged(propertyName))
            RequestSync();

        base.OnPropertyChanged(propertyName);
    }

    protected virtual bool ShouldSyncOnPropertyChanged(string propertyName) => true;
    protected void RequestSync() => _eventAggregator?.Publish(new SyncRequestMessage(_target));

    public abstract void Update(double deltaTime);

}
