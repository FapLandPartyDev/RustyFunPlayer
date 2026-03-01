using System.Globalization;
using MultiFunPlayer.UI.Controls.ViewModels;

// Inputs are boundary operations; outputs come only from unchanged upstream declarations.
internal static class EngineFixtures
{
    internal static object Generate()
    {
        var transitions = new List<object>();
        foreach (var duration in new[] { -2d, -1d, -.5, -0d, 0d, .001, .1, 1d, double.PositiveInfinity, double.NaN })
        foreach (var target in new[] { -.2, -0d, .5, 1.2, double.NaN, double.PositiveInfinity })
        {
            var transition = new AxisValueTransition();
            var steps = new List<object>();
            void Apply(string operation, params double[] arguments)
            {
                double? result = null;
                switch (operation)
                {
                    case "set": transition.Set(arguments[0], arguments[1], arguments[2]); break;
                    case "append": transition.Append(arguments[0], arguments[1]); break;
                    case "update": result = transition.Update(arguments[0]); break;
                    default: throw new InvalidOperationException(operation);
                }
                steps.Add(new {
                    Operation = operation, Arguments = arguments.Select(Bits).ToArray(),
                    Value = result.HasValue ? Bits(result.Value) : null,
                    Initialized = transition.IsInitialized, Finished = transition.IsFinished
                });
            }
            Apply("update", .01);
            Apply("append", .2, .1);
            Apply("set", .25, target, duration);
            Apply("update", 0);
            Apply("update", .001);
            Apply("append", .1, .2);
            foreach (var elapsed in new[] { .001, .01, .1, .5, 1, -.1, double.NaN, 0 }) Apply("update", elapsed);
            Apply("set", target, .75, .3);
            Apply("update", .1);
            Apply("append", -.2, -.1);
            Apply("update", .2);
            Apply("update", .5);
            Apply("append", .1, .1);
            Apply("update", .1);
            transitions.Add(new { Steps = steps });
        }

        var loops = new List<object>();
        foreach (var value in new double?[] { null, -.5, -0d, 0d, .5, 1, 2, double.NaN, double.PositiveInfinity, double.NegativeInfinity })
        {
            var loop = new MediaLoopSegment();
            var steps = new List<object>();
            void Apply(string operation, double? argument = null)
            {
                switch (operation)
                {
                    case "start": loop.StartPosition = argument; break;
                    case "end": loop.EndPosition = argument; break;
                    case "clear": loop.Clear(); break;
                    default: throw new InvalidOperationException(operation);
                }
                steps.Add(new {
                    Operation = operation, Argument = argument.HasValue ? Bits(argument.Value) : null,
                    Start = loop.StartPosition.HasValue ? Bits(loop.StartPosition.Value) : null,
                    End = loop.EndPosition.HasValue ? Bits(loop.EndPosition.Value) : null, Valid = loop.IsValid
                });
            }
            Apply("end", 1); Apply("start", value); Apply("end", .5); Apply("start", 0);
            Apply("end", value); Apply("start", -.5); Apply("end", 1); Apply("start", value);
            Apply("clear"); Apply("start", value); Apply("end", value); Apply("clear");
            loops.Add(new { Steps = steps });
        }
        return new { Transitions = transitions, Loops = loops, Ticks = EngineTickFixtures.Generate(), Equality = EqualityFixtures.Generate(), Noise = NoiseFixtures.Generate(), Motion = MotionFixtures.Generate(), Lifecycle = LifecycleFixtures.Generate(), MediaLifecycle = MediaLifecycleFixtures.Generate(), TCodeInput = TCodeInputFixtures.Generate(), SerialInput = TCodeInputFixtures.Serial(), MotionManager = MotionManagerFixtures.Generate(), Writers = WriterFixtures.Generate(), WriterSequences = WriterFixtures.Sequences() };
    }

    private static string Bits(double value) => BitConverter.DoubleToUInt64Bits(value).ToString("x16", CultureInfo.InvariantCulture);
}
