using System.Globalization;
using System.Reflection;
using System.Windows;
using MultiFunPlayer.Common;
using MultiFunPlayer.Script;
using MultiFunPlayer.UI.Controls.ViewModels;
using Newtonsoft.Json;

// The provider is an explicitly controlled input. This fixture tests the update engine,
// not the Random/Noise/Pattern/Script provider implementations or broadcast scheduling.
internal static class EngineTickFixtures
{
    internal static object[] Generate()
    {
        var configurations = new (string Name, Action<EngineOracle> Configure)[] {
            ("pchip", engine => { }),
            ("initial-nan-state", engine => { }),
            ("startup-zero-elapsed", engine => { }),
            ("vibration-home", engine => {
                engine.AxisSettings[Axis("V0")].AutoHomeEnabled = true;
                engine.AxisStates[Axis("V0")].Value = .7;
            }),
            ("speed-limit-active", engine => {
                engine.SyncSettings.Duration = 0;
                engine.AxisSettings[Axis("L0")].SpeedLimitEnabled = true;
                engine.AxisSettings[Axis("L0")].SpeedLimitUnitsPerSecond = .05;
            }),
            ("linear", engine => engine.AxisSettings[Axis("L0")].InterpolationType = InterpolationType.Linear),
            ("makima", engine => engine.AxisSettings[Axis("L0")].InterpolationType = InterpolationType.Makima),
            ("step", engine => engine.AxisSettings[Axis("L0")].InterpolationType = InterpolationType.Step),
            ("inverted-scaled-offset", engine => {
                var settings = engine.AxisSettings[Axis("L0")];
                settings.InvertScript = true; settings.ScriptScale = 1.4; settings.Offset = .08;
                engine.GlobalOffset = -.03;
            }),
            ("provider-blend", engine => {
                var settings = engine.AxisSettings[Axis("R0")];
                settings.SelectedMotionProvider = "controlled"; settings.MotionProviderBlend = .65;
                settings.UpdateMotionProviderWithAxis = null;
            }),
            ("provider-gap-fill", engine => {
                var settings = engine.AxisSettings[Axis("L0")];
                settings.SelectedMotionProvider = "controlled"; settings.MotionProviderFillGaps = true;
                settings.MotionProviderMinimumGapDuration = .1;
            }),
            ("provider-axis-gate", engine => {
                var settings = engine.AxisSettings[Axis("R0")];
                settings.SelectedMotionProvider = "controlled"; settings.MotionProviderBlend = 1;
                settings.UpdateMotionProviderWithAxis = Axis("L0");
                settings.MotionProviderSpeedLimitWithAxis = false;
            }),
            ("provider-axis-speed", engine => {
                var settings = engine.AxisSettings[Axis("R0")];
                settings.SelectedMotionProvider = "controlled"; settings.MotionProviderBlend = 1;
                settings.UpdateMotionProviderWithAxis = Axis("L0");
            }),
            ("provider-paused-without-script", engine => {
                engine.SetRawScript(Axis("R0"), null);
                var settings = engine.AxisSettings[Axis("R0")];
                settings.SelectedMotionProvider = "controlled"; settings.UpdateMotionProviderWhenPaused = true;
                settings.UpdateMotionProviderWithAxis = null;
            }),
            ("auto-home", engine => {
                engine.SetRawScript(Axis("L0"), null);
                var settings = engine.AxisSettings[Axis("L0")];
                settings.AutoHomeEnabled = true; settings.AutoHomeDelay = .08;
                settings.AutoHomeDuration = .2; settings.AutoHomeTargetValue = .25;
            }),
            ("auto-home-inside", engine => {
                var settings = engine.AxisSettings[Axis("L0")];
                settings.AutoHomeEnabled = true; settings.AutoHomeInsideScript = true;
                settings.AutoHomeDelay = 0; settings.AutoHomeDuration = .1; settings.AutoHomeTargetValue = .5;
            }),
            ("smart-value", engine => {
                var settings = engine.AxisSettings[Axis("R0")];
                settings.SmartLimitInputAxis = Axis("L0"); settings.SmartLimitTargetValue = .2;
            }),
            ("smart-speed", engine => {
                var settings = engine.AxisSettings[Axis("R0")];
                settings.SmartLimitInputAxis = Axis("L0"); settings.SmartLimitMode = SmartLimitMode.Speed;
            }),
            ("speed-limit", engine => {
                var settings = engine.AxisSettings[Axis("L0")];
                settings.SpeedLimitEnabled = true; settings.SpeedLimitUnitsPerSecond = .35;
            }),
            ("no-end-sync", engine => engine.SyncSettings.SyncOnScriptEnd = false),
            ("no-sync", engine => {
                engine.SyncSettings.Duration = 0; engine.SyncSettings.SyncOnScriptStart = false;
                engine.SyncSettings.SyncOnScriptEnd = false; engine.SyncSettings.SyncOnAutoHomeStartEnd = false;
            }),
            ("transition-without-script", engine => engine.SetRawScript(Axis("L0"), null)),
            ("transition-bypasses", engine => {
                var settings = engine.AxisSettings[Axis("L0")];
                settings.BypassScript = true; settings.BypassMotionProvider = true;
                settings.SelectedMotionProvider = "controlled";
            }),
            ("transition-suppressed", engine => {
                engine.SetRawScript(Axis("L0"), null); engine.AxisSettings[Axis("L0")].BypassTransition = true;
            }),
        };
        return configurations.Select(configuration => {
            var engine = new EngineOracle();
            foreach (var axis in DeviceAxis.All) {
                engine.AxisSettings[axis].AutoHomeEnabled = false;
                engine.AxisSettings[axis].SelectedMotionProvider = null;
                if (configuration.Name is not ("initial-nan-state" or "startup-zero-elapsed"))
                    engine.AxisStates[axis].Value = axis.DefaultValue;
            }
            engine.SetRawScript(Axis("L0"), Script([new(0, .2), new(.2, .8), new(.4, .8), new(1, .1), new(1.2, .9)]));
            engine.SetRawScript(Axis("R0"), Script([new(.1, .9), new(.3, .1), new(1, .9)]));
            configuration.Configure(engine);
            var axes = DeviceAxis.All.Select(axis => new {
                Id = axis.Name, Default = Bits(axis.DefaultValue), Settings = Settings(engine.AxisSettings[axis]),
                Frames = engine.AxisKeyframes[axis]?.Select(Frame).ToArray(), Initial = State(engine.AxisStates[axis])
            }).ToArray();
            var sync = Settings(engine.SyncSettings);
            var steps = new List<object>();
            var speedLimitActivated = false;
            for (var tick = 0; tick < 50; tick++) {
                var elapsed = configuration.Name == "startup-zero-elapsed" && tick == 0 ? 0 : .04;
                var position = tick % 5 == 0 ? (double?)(tick == 35 ? .15 : tick * .04 - .1) : null;
                if (configuration.Name == "startup-zero-elapsed" && tick == 0) position = 0;
                if (position.HasValue) engine.SetRawMediaPosition(position.Value);
                engine.IsPlaying = tick % 17 < 12;
                engine.PlaybackSpeed = tick < 15 ? 1 : tick < 30 ? .5 : 2;
                var provider = Math.Sin(tick * .31) * .35 + .5;
                foreach (var axis in DeviceAxis.All) engine.MotionProviderManager.Next[axis] = provider;
                var operations = new List<object>();
                if (configuration.Name.StartsWith("transition")) {
                    if (tick == 0 || tick == 25) {
                        var from = tick == 0 ? .5 : .7; var to = tick == 0 ? .8 : .1;
                        engine.AxisStates[Axis("L0")].ExternalTransition.Set(from, to, .3);
                        operations.Add(new { Axis = "L0", Operation = "set", Arguments = new[] { from, to, .3 }.Select(Bits).ToArray() });
                    }
                    if (tick == 5) {
                        engine.AxisStates[Axis("L0")].ExternalTransition.Append(-.2, .1);
                        operations.Add(new { Axis = "L0", Operation = "append", Arguments = new[] { -.2, .1 }.Select(Bits).ToArray() });
                    }
                }
                var dirty = engine.Tick(elapsed);
                speedLimitActivated |= engine.AxisStates[Axis("L0")].IsSpeedLimited;
                steps.Add(new {
                    Elapsed = Bits(elapsed), Position = position.HasValue ? Bits(position.Value) : null,
                    Playing = engine.IsPlaying, Speed = Bits(engine.PlaybackSpeed), Provider = Bits(provider), Operations = operations,
                    Dirty = dirty, MediaPosition = Bits(engine.MediaPosition),
                    ProviderCalls = engine.MotionProviderManager.Calls.ToArray(),
                    States = DeviceAxis.All.Select(axis => new {
                        Axis = axis.Name, State = State(engine.AxisStates[axis]), ProviderUpdated = engine.MotionProviderManager.Updated.Contains(axis)
                    }).ToArray()
                });
            }
            if (configuration.Name == "speed-limit-active" && !speedLimitActivated)
                throw new InvalidOperationException("Speed-limit fixture never activated the clamp");
            return (object)new { configuration.Name, Axes = axes, Sync = sync, GlobalOffset = Bits(engine.GlobalOffset), Steps = steps };
        }).ToArray();
    }

    internal static object State(AxisState state) => new {
        state.Index, Value = Bits(state.Value), ScriptValue = Bits(state.ScriptValue),
        MotionProviderValue = Bits(state.MotionProviderValue), TransitionValue = Bits(state.TransitionValue),
        Speed = Bits(state.Speed), state.InsideGap, state.IsDirty, state.IsAutoHoming,
        state.IsSpeedLimited, state.IsSmartLimited, SyncTime = Bits(state.SyncTime),
        AutoHomeTime = Bits(state.AutoHomeTime), AutoHomeStartValue = Bits(state.AutoHomeStartValue),
        EventCount = state.BroadcastEvent.Count, Event = Event(state.BroadcastEvent.Value)
    };

    private static object Event(DeviceAxisValueEvent value) => value == null ? null : new {
        Kind = value.GetType().Name,
        SpeedLimit = value is DeviceAxisSpeedLimitedScriptEvent speedLimited ? Bits(speedLimited.SpeedLimitUnitsPerSecond) : null,
        Target = Bits(value.TargetValue), Duration = Bits(value.Duration),
        From = value is DeviceAxisScriptEvent script ? Frame(script.From) : value is DeviceAxisSpeedLimitedScriptEvent limited ? Frame(limited.Event.From) : null,
        To = value is DeviceAxisScriptEvent script2 ? Frame(script2.To) : value is DeviceAxisSpeedLimitedScriptEvent limited2 ? Frame(limited2.Event.To) : null
    };

    private static Dictionary<string, object> Settings(object value) => value.GetType().GetProperties()
        .Where(property => property.GetCustomAttribute<JsonPropertyAttribute>() != null)
        .ToDictionary(property => property.Name, property => property.GetValue(value) switch {
            double number => (object)Bits(number), DeviceAxis axis => axis.Name,
            InterpolationType mode => mode.ToString(), SmartLimitMode mode => mode.ToString(),
            IEnumerable<Point> points => points.Select(point => new { Input = Bits(point.X), Output = Bits(point.Y) }).ToArray(),
            var other => other
        });
    private static ScriptResource Script(Keyframe[] frames) => new("fixture", "oracle", new(frames), null, null);
    private static DeviceAxis Axis(string name) => DeviceAxis.Parse(name);
    private static object Frame(Keyframe frame) => frame == null ? null : new { Position = Bits(frame.Position), Value = Bits(frame.Value) };
    private static string Bits(double value) => BitConverter.DoubleToUInt64Bits(value).ToString("x16", CultureInfo.InvariantCulture);
}
