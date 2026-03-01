using System.Globalization;
using System.Reflection;
using System.Windows;
using MultiFunPlayer.Common;
using MultiFunPlayer.MotionProvider;
using MultiFunPlayer.MotionProvider.ViewModels;
using Stylet;

// Fody and views are outside this numeric boundary. Invoke the original refresh
// hooks explicitly when configuration changes; only explicit RequestSync calls
// are captured here. Randomness is seeded by replacing the instance noise field.
internal static class MotionFixtures
{
    private sealed class Events : IEventAggregator
    {
        internal int Count;
        internal AbstractMotionProvider Provider;
        internal bool Throw;
        internal List<string> Values = [];
        public void Publish(object message) {
            if (message is not SyncRequestMessage) return;
            Count++;
            Values.Add(BitConverter.DoubleToUInt64Bits(Provider.Value).ToString("x16", CultureInfo.InvariantCulture));
            if (Throw) throw new InvalidOperationException("Fixture sync observer failure");
        }
    }

    internal static object[] Generate()
    {
        var cases = new List<object>();
        var axis = DeviceAxis.Parse("L0");
        static string Bits(double value) => BitConverter.DoubleToUInt64Bits(value).ToString("x16", CultureInfo.InvariantCulture);
        static object Frames(KeyframeCollection frames) => frames?.Select(frame => new[] { Bits(frame.Position), Bits(frame.Value) }).ToArray();
        static object Field(object instance, string name) => instance.GetType().GetField(name, BindingFlags.Instance | BindingFlags.NonPublic)?.GetValue(instance);
        void Run(string kind, long seed, Action<Action<string, object, Action>, AbstractMotionProvider> configure)
        {
            var events = new Events();
            AbstractMotionProvider provider = kind switch {
                "random" => new RandomMotionProvider(axis, events),
                "pattern" => new PatternMotionProvider(axis, events),
                "curve" => new CustomCurveMotionProvider(axis, events),
                "script" => new LoopingScriptMotionProvider(axis, events),
                _ => throw new InvalidOperationException(kind)
            };
            if (provider is RandomMotionProvider)
                provider.GetType().GetField("_noise", BindingFlags.Instance | BindingFlags.NonPublic).SetValue(provider, new OpenSimplex(seed));
            events.Provider = provider;
            var steps = new List<object>();
            void Apply(string operation, object input, Action action)
            {
                string error = null;
                if (operation == "syncThrows") events.Throw = (bool)input;
                try { action(); } catch (Exception exception) { error = exception.GetType().Name; }
                var time = provider is CustomCurveMotionProvider curve ? curve.Time : (double)Field(provider, "_time");
                steps.Add(new {
                    Operation = operation, Input = input, Error = error, Value = Bits(provider.Value), Time = Bits(time),
                    Index = Field(provider, provider is LoopingScriptMotionProvider ? "_scriptIndex" : "_index"),
                    Playing = Field(provider, "_playing"), PendingRefresh = Field(provider, "_pendingRefreshFlag"),
                    Frames = provider is LoopingScriptMotionProvider script ? Frames(script.Script?.Keyframes) : Frames((KeyframeCollection)Field(provider, "_keyframes")),
                    SyncRequests = events.Count, SyncValues = events.Values.ToArray()
                });
            }
            configure(Apply, provider);
            cases.Add(new { Kind = kind, Seed = seed.ToString(CultureInfo.InvariantCulture), Steps = steps });
        }
        foreach (var pattern in new[] { -1, 0, 1, 2, 3, 4, 5, 99 })
        foreach (var speed in new[] { -1d, 0, .3, 1, 5 })
            Run("pattern", 0, (apply, provider) => {
                var patternProvider = (PatternMotionProvider)provider;
                apply("pattern", pattern, () => patternProvider.Pattern = (PatternType)pattern);
                apply("speed", Bits(speed), () => provider.Speed = speed);
                apply("range", new[] { Bits(.15), Bits(.85) }, () => { provider.Minimum = .15; provider.Maximum = .85; });
                foreach (var elapsed in Enumerable.Range(0, 40).Select(index => index % 7 == 0 ? 0d : index % 11 == 0 ? -.125 : .137))
                    apply("update", Bits(elapsed), () => provider.Update(elapsed));
            });
        foreach (var seed in new[] { 0L, 1, -1, 23006, long.MinValue, long.MaxValue })
        foreach (var octaves in new[] { 0, 1, 3 })
            Run("random", seed, (apply, provider) => {
                var random = (RandomMotionProvider)provider;
                apply("noise", new[] { Bits(octaves), Bits(.5), Bits(2) }, () => { random.Octaves = octaves; random.Persistence = .5; random.Lacunarity = 2; });
                foreach (var elapsed in new[] { 0d, .01, .02, .1, .4, -.5, 1, 10, 100 })
                    apply("update", Bits(elapsed), () => provider.Update(elapsed));
            });
        Point[][] pointSets = [ [new(0, .3)], [new(0, 0), new(1, 1)],
            [new(.2, .1), new(.4, .8), new(.8, .2)],
            [new(.8, .8), new(.2, .1), new(.2, .9), new(1.5, .5)], [], null ];
        foreach (var points in pointSets)
        foreach (var interpolation in Enum.GetValues<InterpolationType>())
        foreach (var looping in new[] { false, true })
            Run("curve", 0, (apply, provider) => {
                var curve = (CustomCurveMotionProvider)provider;
                void SetPoints(Point[] values) => apply("points", values?.Select(point => new[] { Bits(point.X), Bits(point.Y) }).ToArray(), () => {
                    var old = curve.Points;
                    curve.Points = values == null ? null : new ObservableConcurrentCollection<Point>();
                    if (values != null) foreach (var point in values) curve.Points.Add(point);
                    curve.OnPointsChanged(old, curve.Points);
                });
                apply("duration", Bits(1), () => { curve.Duration = 1; curve.OnViewportChanged(); });
                apply("interpolation", interpolation.ToString(), () => curve.InterpolationType = interpolation);
                apply("looping", looping, () => { curve.IsLooping = looping; curve.OnIsLoopingChanged(); });
                SetPoints(points);
                for (var index = 0; index < 14; index++) apply("update", Bits(.137), () => curve.Update(.137));
                apply("reset", null, curve.Reset);
                apply("update", Bits(.3), () => curve.Update(.3));
                apply("looping", !looping, () => { curve.IsLooping = !looping; curve.OnIsLoopingChanged(); });
                apply("interpolation", "Makima", () => curve.InterpolationType = InterpolationType.Makima);
                apply("update", Bits(.5), () => curve.Update(.5));
                SetPoints([new(.1, .2), new(.5, .9), new(.9, .1)]);
                for (var index = 0; index < 5; index++) apply("update", Bits(.3), () => curve.Update(.3));
                apply("duration", Bits(-1), () => { curve.Duration = -1; curve.OnViewportChanged(); });
                apply("update", Bits(.1), () => curve.Update(.1));
            });
        foreach (var throws in new[] { false, true })
            Run("curve", 0, (apply, provider) => {
                var curve = (CustomCurveMotionProvider)provider;
                apply("duration", Bits(.1), () => { curve.Duration = .1; curve.OnViewportChanged(); });
                apply("looping", false, () => { curve.IsLooping = false; curve.OnIsLoopingChanged(); });
                apply("range", new[] { Bits(.2), Bits(.8) }, () => { provider.Minimum = .2; provider.Maximum = .8; });
                apply("syncThrows", throws, () => { });
                for (var index = 0; index < 3; index++) apply("update", Bits(.2), () => provider.Update(.2));
                apply("reset", null, curve.Reset);
                apply("syncOnEnd", false, () => curve.SyncOnEnd = false);
                for (var index = 0; index < 3; index++) apply("update", Bits(.2), () => provider.Update(.2));
            });
        var sources = new[] {
            "{actions:[{at:0,pos:20},{at:500,pos:80},{at:1000,pos:20}]}",
            "{actions:[{at:200,pos:10},{at:700,pos:90}]}",
            "{actions:[{at:0,pos:50}]}", "{actions:[]}", "broken",
            "{axes:[{id:'R0',actions:[{at:0,pos:10},{at:1000,pos:90}]},{id:'L0',actions:[{at:0,pos:80},{at:1000,pos:20}]}]}"
        };
        foreach (var source in sources)
        foreach (var interpolation in Enum.GetValues<InterpolationType>())
            Run("script", 0, (apply, provider) => {
                var script = (LoopingScriptMotionProvider)provider;
                apply("interpolation", interpolation.ToString(), () => script.InterpolationType = interpolation);
                void Load(string text) => apply("source", text, () => {
                    var path = Path.GetTempFileName();
                    try { File.WriteAllText(path, text); script.SourceFile = new FileInfo(path); script.OnSourceFileChanged(); }
                    finally { File.Delete(path); }
                });
                apply("update", Bits(.1), () => provider.Update(.1));
                Load(source);
                for (var index = 0; index < 14; index++) apply("update", Bits(.137), () => provider.Update(.137));
                apply("speed", Bits(-1), () => provider.Speed = -1);
                apply("update", Bits(.5), () => provider.Update(.5));
                Load(sources[0]);
                for (var index = 0; index < 3; index++) apply("update", Bits(.1), () => provider.Update(.1));
            });
        return cases.ToArray();
    }
}
