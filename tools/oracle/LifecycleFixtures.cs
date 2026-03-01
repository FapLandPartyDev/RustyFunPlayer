using System.Globalization;
using MultiFunPlayer.Common;
using MultiFunPlayer.Script;
using MultiFunPlayer.UI.Controls.ViewModels;

internal static class LifecycleFixtures
{
    internal static object[] Generate()
    {
        var cases = new List<object>();
        static string Bits(double value) => BitConverter.DoubleToUInt64Bits(value).ToString("x16", CultureInfo.InvariantCulture);
        foreach (var observerThrows in new[] { false, true }) {
            var engine = new EngineOracle();
            engine.ResetClock();
            var resources = new Dictionary<string, IScriptResource>();
            var sharedFrames = new KeyframeCollection { { 0, .2 }, { 1, .8 } };
            foreach (var name in new[] { "A", "B", "C", "D" })
                resources[name] = new ScriptResource(name is "A" or "B" ? "same" : name, "oracle", sharedFrames, null, null);
            var identities = new Dictionary<object, int>(ReferenceEqualityComparer.Instance);
            int Identity(object value) {
                if (value == null) return 0;
                if (!identities.TryGetValue(value, out var id)) identities[value] = id = identities.Count + 1;
                return id;
            }
            var steps = new List<object>();
            void Apply(string operation, object input, Action action) {
                string error = null;
                try { action(); } catch (Exception exception) { error = exception.GetType().Name; }
                // Enumerate events before state so identities follow observable publication order.
                var events = engine.Events.Changes.Select(change => new {
                    Axis = change.Axis.Name, Resource = Identity(change.Script), Linked = change.Script is LinkedScriptResource
                }).ToArray();
                steps.Add(new {
                    Operation = operation, Input = input, Error = error,
                    Position = Bits(engine.MediaPosition), Internal = Bits(engine.InternalPosition),
                    Playing = engine.IsPlaying, Speed = Bits(engine.PlaybackSpeed), Duration = Bits(engine.MediaDuration),
                    LoopStart = engine.MediaLoopSegment.StartPosition is double start ? Bits(start) : null,
                    LoopEnd = engine.MediaLoopSegment.EndPosition is double end ? Bits(end) : null,
                    Events = events,
                    Axes = engine.AxisModels.Select(pair => new {
                        Axis = pair.Key.Name, Resource = Identity(pair.Value.Script),
                        Frames = Identity(pair.Value.Script?.Keyframes), Linked = pair.Value.Script is LinkedScriptResource,
                        Name = pair.Value.Script?.Name, Index = pair.Value.State.Index, Sync = Bits(pair.Value.State.SyncTime)
                    }).ToArray()
                });
            }
            DeviceAxis Axis(string name) => DeviceAxis.Parse(name);
            void Set(string axis, string resource) => Apply("script", new[] { axis, resource }, () => engine.AssignScript(Axis(axis), resource == null ? null : resources[resource]));
            void Link(string from, string to) => Apply("link", new[] { from, to }, () => engine.AxisSettings[Axis(from)].LinkAxis = to == null ? null : Axis(to));
            void Refresh(string name) => Apply("refresh", name, () => engine.RefreshLinks(Axis(name)));
            void Lock(string name, bool value) => Apply("lock", new object[] { name, value }, () => engine.AxisSettings[Axis(name)].LockScript = value);
            void Position(double value, bool force = false) {
                var position = TimeSpan.FromSeconds(value);
                Apply("position", new object[] { Bits(position.TotalSeconds), force }, () => engine.Handle(new MediaPositionChangedMessage(position, force)));
            }
            Apply("initial", null, () => { });
            Position(0); Position(.3); Position(1); Position(1.4); Position(-.2, true);
            Apply("loop", new[] { Bits(.1), Bits(.7) }, () => { engine.MediaLoopSegment.StartPosition = .1; engine.MediaLoopSegment.EndPosition = .7; });
            Position(.5, true); Position(1.69, true); Position(1.7, true);
            foreach (var value in new[] { false, true, true, false }) Apply("playing", value, () => engine.Handle(new MediaPlayingChangedMessage(value)));
            Apply("sync", new object[] { false, null }, () => engine.Synchronize(false, null));
            Apply("sync", new object[] { true, Array.Empty<string>() }, () => engine.Synchronize(true, []));
            Apply("sync", new object[] { true, new[] { "L0", "R1" } }, () => engine.Synchronize(true, Axis("L0"), Axis("R1")));
            Set("L0", "A"); Set("L0", "A"); Set("L0", "B");
            Link("R0", "L0"); Refresh("R0"); Link("R1", "R0"); Refresh("R1");
            Lock("R0", true); Set("L0", "C"); Set("R0", null); Lock("R0", false); Refresh("R0");
            Set("R0", "D"); Set("L0", "A");
            Apply("priority", new object[] { "R0", true }, () => engine.AxisSettings[Axis("R0")].LinkAxisHasPriority = true);
            Set("L0", "B"); Link("R0", null); Refresh("R0");
            Apply("bypass", true, () => engine.SetSyncBypassForFixture(true));
            Set("L0", "C"); Apply("sync", new object[] { false, null }, () => engine.Synchronize(false, null));
            Apply("bypass", false, () => engine.SetSyncBypassForFixture(false));
            Apply("sync", new object[] { false, null }, () => engine.Synchronize(false, null));
            Apply("seekSync", false, () => engine.SyncSettings.SyncOnSeek = false);
            Position(10, true);
            Apply("playSync", false, () => engine.SyncSettings.SyncOnMediaPlayPause = false);
            Apply("playing", true, () => engine.Handle(new MediaPlayingChangedMessage(true)));
            Apply("speed", Bits(1.5), () => engine.Handle(new MediaSpeedChangedMessage(1.5)));
            Apply("reset", null, engine.ResetClock);
            Position(5);
            Apply("observerThrows", observerThrows, () => engine.Events.Throw = observerThrows);
            Set("L0", "D");
            Apply("observerThrows", false, () => engine.Events.Throw = false);
            Set("L0", "D");
            cases.Add(new { Steps = steps });
        }
        return cases.ToArray();
    }
}
