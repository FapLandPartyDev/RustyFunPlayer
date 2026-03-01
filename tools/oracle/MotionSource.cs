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

namespace MultiFunPlayer.MotionProvider.ViewModels;

[DisplayName("Random")]
[JsonObject(MemberSerialization = MemberSerialization.OptIn)]
internal sealed class RandomMotionProvider : AbstractMotionProvider
{
    private readonly OpenSimplex _noise;
    private double _time;

    [JsonProperty] public int Octaves { get; set; } = 1;
    [JsonProperty] public double Persistence { get; set; } = 1;
    [JsonProperty] public double Lacunarity { get; set; } = 1;

    public RandomMotionProvider(DeviceAxis target, IEventAggregator eventAggregator)
        : base(target, eventAggregator)
    {
        _noise = new OpenSimplex(Random.Shared.NextInt64());
        Speed = 0.3;
    }

    public override void Update(double deltaTime)
    {
        var noise = _noise.Calculate2D(_time, _time, Octaves, Persistence, Lacunarity);
        Value = MathUtils.Map(noise, -1, 1, Minimum, Maximum);
        _time += Speed * deltaTime;
    }

}

public enum PatternType
{
    Triangle,
    Sine,
    DoubleBounce,
    SharpBounce,
    Saw,
    Square
}

[DisplayName("Pattern")]
[JsonObject(MemberSerialization = MemberSerialization.OptIn)]
internal sealed class PatternMotionProvider(DeviceAxis target, IEventAggregator eventAggregator) : AbstractMotionProvider(target, eventAggregator)
{
    private double _time;

    [JsonProperty] public PatternType Pattern { get; set; } = PatternType.Triangle;

    public override void Update(double deltaTime)
    {
        Value = MathUtils.Map(Calculate(), 0, 1, Minimum, Maximum);
        _time += Speed * deltaTime;
    }

    private double Calculate()
    {
        var t = MathUtils.Clamp01(_time % 4 / 4);
        switch (Pattern)
        {
            case PatternType.Triangle: return Math.Abs(Math.Abs(t * 2 - 1.5) - 1);
            case PatternType.Sine: return -Math.Sin(t * Math.PI * 2) / 2 + 0.5;
            case PatternType.DoubleBounce:
                {
                    var x = t * Math.PI * 2 - Math.PI / 4;
                    return -(Math.Pow(Math.Sin(x), 5) + Math.Pow(Math.Cos(x), 5)) / 2 + 0.5;
                }
            case PatternType.SharpBounce:
                {
                    var x = (t + 0.41957) * Math.PI / 2;
                    var s = Math.Sin(x) * Math.Sin(x);
                    var c = Math.Cos(x) * Math.Cos(x);
                    return Math.Sqrt(Math.Max(c - s, s - c));
                }
            case PatternType.Saw: return t;
            case PatternType.Square: return t < 0.5 ? 1 : 0;
            default: return 0;
        }
    }

}

[DisplayName("Custom Curve")]
[JsonObject(MemberSerialization = MemberSerialization.OptIn)]
internal sealed class CustomCurveMotionProvider : AbstractMotionProvider
{
    private readonly Lock _stateLock = new();

    private int _index;
    private KeyframeCollection _keyframes;
    private bool _playing;
    private bool _pendingRefreshFlag;

    [JsonProperty(ObjectCreationHandling = ObjectCreationHandling.Replace)]
    public ObservableConcurrentCollection<Point> Points { get; set; }

    [JsonProperty] public InterpolationType InterpolationType { get; set; }
    [JsonProperty] public double Duration { get; set; } = 10;
    [JsonProperty] public bool IsLooping { get; set; } = true;
    [JsonProperty] public bool SyncOnEnd { get; set; } = true;

    [DependsOn(nameof(Duration))]
    public Rect Viewport => new(0, 0, Duration, 1);

    public double Time { get; private set; }

    public CustomCurveMotionProvider(DeviceAxis target, IEventAggregator eventAggregator)
        : base(target, eventAggregator)
    {
        Points = [new()];
        _pendingRefreshFlag = true;

        ResetState(true);
    }

    protected override bool ShouldSyncOnPropertyChanged(string propertyName)
        => propertyName != nameof(Time);

    public void OnPointsChanged(ObservableConcurrentCollection<Point> oldValue, ObservableConcurrentCollection<Point> newValue)
    {
        if (oldValue != null)
            oldValue.CollectionChanged -= OnPointsCollectionChanged;
        if (newValue != null)
            newValue.CollectionChanged += OnPointsCollectionChanged;

        Interlocked.Exchange(ref _pendingRefreshFlag, true);
    }

    public void OnViewportChanged()
        => Interlocked.Exchange(ref _pendingRefreshFlag, true);

    public void OnIsLoopingChanged()
    {
        lock (_stateLock)
            if (IsLooping)
                _playing = true;
    }

    [SuppressPropertyChangedWarnings]
    private void OnPointsCollectionChanged(object sender, NotifyCollectionChangedEventArgs e)
        => Interlocked.Exchange(ref _pendingRefreshFlag, true);

    public override void Update(double deltaTime)
    {
        if (Points == null || Points.Count == 0)
            return;

        var needsRefresh = Interlocked.CompareExchange(ref _pendingRefreshFlag, false, true);
        if (needsRefresh)
        {
            if (IsLooping && Points.Count != 1)
            {
                var minimumTilePointCount = InterpolationType switch
                {
                    InterpolationType.Makima => 3,
                    InterpolationType.Pchip => 2,
                    _ => 1
                };

                var tileCount = (int)Math.Ceiling(Math.Max(0, (minimumTilePointCount - Points.Count) / (double)Points.Count)) + 1;
                var takeCount = Math.Min(minimumTilePointCount, Points.Count);
                var newKeyframes = new KeyframeCollection(Points.Count + 2 * takeCount * tileCount);
                for (var i = tileCount; i >= 1; i--)
                    foreach (var point in Points.TakeLast(takeCount))
                        newKeyframes.Add(point.X - i * Viewport.Width, point.Y);

                foreach (var point in Points)
                    newKeyframes.Add(point.X, point.Y);

                for (var i = 1; i <= tileCount; i++)
                    foreach (var point in Points.Take(takeCount))
                        newKeyframes.Add(point.X + i * Viewport.Width, point.Y);

                _keyframes = newKeyframes;
            }
            else
            {
                var newKeyframes = new KeyframeCollection(Points.Count + 2)
                {
                    { Viewport.Left, Points[0].Y }
                };

                foreach (var point in Points)
                    newKeyframes.Add(point.X, point.Y);
                newKeyframes.Add(Viewport.Right, Points[^1].Y);

                _keyframes = newKeyframes;
            }
        }

        if (_keyframes == null)
            return;

        lock (_stateLock)
        {
            if (!_playing)
                return;

            if (needsRefresh)
                _index = _keyframes.SearchForIndexBefore(Time);

            if (Time >= Duration || _index + 1 >= _keyframes.Count)
            {
                ResetState(IsLooping);

                if (!IsLooping)
                {
                    if (SyncOnEnd)
                        RequestSync();

                    Value = double.NaN;
                    return;
                }
            }

            _index = _keyframes.AdvanceIndex(_index, Time);
            if (!_keyframes.ValidateIndex(_index) || !_keyframes.ValidateIndex(_index + 1))
                return;

            var newValue = MathUtils.Clamp01(_keyframes.Interpolate(_index, Time, InterpolationType));
            Value = MathUtils.Map(newValue, 0, 1, Minimum, Maximum);
            Time += Speed * deltaTime;
        }
    }

    public void Reset() => ResetState(true);
    private void ResetState(bool playing)
    {
        lock (_stateLock)
        {
            Time = 0;
            _index = -1;
            _playing = playing;
        }
    }

}

[DisplayName("Looping Script")]
[JsonObject(MemberSerialization = MemberSerialization.OptIn)]
internal sealed class LoopingScriptMotionProvider(DeviceAxis target, IEventAggregator eventAggregator) : AbstractMotionProvider(target, eventAggregator)
{
    private double _time;

    private double _scriptStart;
    private double _scriptEnd;
    private int _scriptIndex;

    public IScriptResource Script { get; private set; }

    [JsonProperty] public FileInfo SourceFile { get; set; } = null;
    [JsonProperty] public InterpolationType InterpolationType { get; set; } = InterpolationType.Pchip;

    public void OnSourceFileChanged()
    {
        var result = FunscriptReader.Default.FromFileInfo(SourceFile);
        Script = result.IsMultiAxis
            ? DeviceAxis.TryParse("L0", out var strokeAxis) && result.Resources.TryGetValue(strokeAxis, out var resource)
                ? resource
                : result.Resources.Values.FirstOrDefault()
            : result.Resource;

        _scriptIndex = -1;
        _scriptStart = Script?.Keyframes[0].Position ?? double.NaN;
        _scriptEnd = Script?.Keyframes[^1].Position ?? double.NaN;
        _time = _scriptStart;
    }

    public override void Update(double deltaTime)
    {
        if (Script == null)
            return;

        var keyframes = Script.Keyframes;
        if (keyframes == null || keyframes.Count == 0)
            return;

        if (_time >= _scriptEnd || _scriptIndex + 1 >= keyframes.Count)
        {
            _scriptIndex = -1;
            _time = _scriptStart;
        }

        _scriptIndex = keyframes.AdvanceIndex(_scriptIndex, _time);
        if (!keyframes.ValidateIndex(_scriptIndex) || !keyframes.ValidateIndex(_scriptIndex + 1))
            return;

        var newValue = MathUtils.Clamp01(keyframes.Interpolate(_scriptIndex, _time, InterpolationType));
        Value = MathUtils.Map(newValue, 0, 1, Minimum, Maximum);
        _time += Speed * deltaTime;
    }

}
