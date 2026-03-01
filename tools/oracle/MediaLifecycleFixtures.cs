using System.Globalization;
using MultiFunPlayer.Common;
using MultiFunPlayer.MediaSource.MediaResource;
using MultiFunPlayer.Script;
using MultiFunPlayer.UI.Controls.ViewModels;

internal static class MediaLifecycleFixtures
{
    private sealed record Context(int Id);
    private static string Bits(double value) => BitConverter.DoubleToUInt64Bits(value).ToString("x16", CultureInfo.InvariantCulture);
    private static int[] Units(string value) => value?.Select(unit => (int)unit).ToArray();
    private static object Media(MediaResourceInfo value) => value == null ? null : new {
        Type = (int)value.PathType, OriginalPath = Units(value.OriginalPath), ModifiedPath = Units(value.ModifiedPath),
        Source = Units(value.Source), Name = Units(value.Name), Context = (value.Context as Context)?.Id
    };

    internal static object Generate()
    {
        var cases = new List<object>();
        foreach (var sync in new[] { false, true })
        foreach (var mode in new[] { "normal", "locked", "linked", "observer-throws", "reload-throws", "observer-reenters", "reload-reenters", "observer-forwards-linked", "observer-nested-path" })
        {
            var engine = new EngineOracle();
            engine.ResetClock();
            engine.SyncSettings.SyncOnMediaResourceChanged = sync;
            var script = new ScriptResource("seed", "oracle", new KeyframeCollection { { 0, .2 }, { 1, .8 } }, null, null);
            var events = new List<object>();
            var reloads = new List<object>();
            var steps = new List<object>();
            var axis = DeviceAxis.Parse("L0");
            if (mode == "locked") engine.AxisSettings[axis].LockScript = true;
            if (mode is "linked" or "observer-forwards-linked") engine.AxisSettings[DeviceAxis.Parse("R0")].LinkAxis = axis;
            engine.Events.Callback = change => {
                events.Add(new { Axis = change.Axis.Name, Name = change.Script?.Name, Linked = change.Script is LinkedScriptResource,
                    MediaContext = (engine.MediaResource?.Context as Context)?.Id, Bypass = engine.SyncBypass });
                if (mode == "observer-reenters") engine.MediaResource = null;
                if (mode == "observer-nested-path" && change.Axis == axis && change.Script == null)
                    engine.Handle(new MediaPathChangedMessage("mfp-fixture-media-inner.ext", false, new Context(99)));
                if (mode == "observer-forwards-linked" && change.Axis == axis && change.Script == null)
                {
                    var target = DeviceAxis.Parse("L1");
                    engine.AssignScript(target, engine.AxisModels[DeviceAxis.Parse("R0")].Script);
                    engine.AxisSettings[target].LockScript = true;
                }
            };
            engine.Events.Throw = mode == "observer-throws";
            engine.ReloadBoundary = current => {
                reloads.Add(new { MediaContext = (current.MediaResource?.Context as Context)?.Id, Bypass = current.SyncBypass });
                if (mode == "reload-throws") throw new InvalidOperationException("Fixture reload failure");
                if (mode == "reload-reenters") current.MediaResource = null;
            };
            void Apply(string operation, object input, Action action, object resolved = null)
            {
                string error = null;
                try { action(); } catch (Exception exception) { error = exception.GetType().Name; }
                steps.Add(new {
                    Operation = operation, Input = input, Resolved = resolved, Error = error,
                    Media = Media(engine.MediaResource), Bypass = engine.SyncBypass,
                    Playing = engine.IsPlaying, Position = Bits(engine.MediaPosition), Internal = Bits(engine.InternalPosition),
                    Duration = Bits(engine.MediaDuration), Speed = Bits(engine.PlaybackSpeed),
                    LoopStart = engine.MediaLoopSegment.StartPosition is double start ? Bits(start) : null,
                    LoopEnd = engine.MediaLoopSegment.EndPosition is double end ? Bits(end) : null,
                    Events = events.ToArray(), Reloads = reloads.ToArray(),
                    Axes = engine.AxisModels.Select(pair => new { Axis = pair.Key.Name, Name = pair.Value.Script?.Name,
                        Linked = pair.Value.Script is LinkedScriptResource, Index = pair.Value.State.Index,
                        Sync = Bits(pair.Value.State.SyncTime) }).ToArray()
                });
            }
            void Seed() => Apply("seed", null, () => {
                engine.SetRawScript(axis, script);
                if (mode == "observer-forwards-linked") engine.SetRawScript(DeviceAxis.Parse("R0"), ScriptResource.LinkTo(script));
                engine.IsPlaying = true; engine.MediaDuration = 30; engine.PlaybackSpeed = 1.25;
                engine.SetRawMediaPosition(1.5);
                engine.MediaLoopSegment.StartPosition = .5; engine.MediaLoopSegment.EndPosition = 2;
                foreach (var state in engine.AxisStates.Values) { state.Index = 123; state.SyncTime = .25; }
            });
            void Path(string path, bool reload, int contextId)
            {
                var context = new Context(contextId);
                var builder = new MediaResourceInfoBuilder(path);
                builder.WithModifiers(engine.MediaPathModifiers); builder.WithContext(context);
                var resolved = Media(builder.Build());
                Apply("path", new { Path = path, Reload = reload, Context = contextId },
                    () => engine.Handle(new MediaPathChangedMessage(path, reload, context)), resolved);
            }
            Seed();
            Apply("reset", null, () => engine.Handle(new MediaResetMessage()));
            Path("mfp-fixture-media-a.ext", true, 1);
            Seed();
            Path("mfp-fixture-media-a.ext", true, 2);
            Path("mfp-fixture-media-a.ext", false, 3);
            Path("mfp-fixture-media-b.ext", false, 4);
            Seed();
            Apply("reset", null, () => engine.Handle(new MediaResetMessage()));
            Apply("reset", null, () => engine.Handle(new MediaResetMessage()));
            Path("mfp-fixture-media-c.ext", true, 5);
            Path(null, true, 6);
            Path(null, false, 7);
            cases.Add(new { Sync = sync, Mode = mode, Steps = steps });
        }
        return cases;
    }
}
