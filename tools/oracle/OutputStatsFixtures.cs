using MultiFunPlayer.Common;
using MultiFunPlayer.OutputTarget;
using MultiFunPlayer.UI.Controls.ViewModels;

internal static class OutputStatsFixtures
{
    internal static object Generate()
    {
        var random = new Random(126493);
        double[] special = [-0d, 0d, .001, .01, .25, Math.BitIncrement(.25), -.1,
            double.PositiveInfinity, double.NegativeInfinity, double.NaN,
            BitConverter.UInt64BitsToDouble(0x7ff8000000000042), BitConverter.UInt64BitsToDouble(0xfff8000000000100)];
        var fixedCases = new List<object>();
        foreach (var interval in new[] { 0, 1, 3, 10, 33, 200, -1, int.MaxValue }) {
            var context = new ThreadFixedUpdateContext();
            var steps = new List<object>();
            for (var index = 0; index < 256; index++) {
                context.UpdateInterval = index % 7 == 0 ? 10 : interval;
                var elapsed = index < 128 ? random.NextDouble() * .04 : special[index % special.Length];
                context.UpdateStats(elapsed);
                steps.Add(new { Elapsed = OutputFixtures.Bits(elapsed), Interval = context.UpdateInterval, Rate = context.AverageUpdateRate, Jitter = context.UpdateRateJitter });
            }
            fixedCases.Add(new { Steps = steps });
        }
        double[][] boundaries = [
            [.25], [Math.BitIncrement(.25)], [.125, .125], [.125, .125, 1e-16],
            [.4], [2d / 7], [0d, .3], [-0d, .3], [1e-310, .251],
            [double.PositiveInfinity], [double.NegativeInfinity, .3], [double.NaN, .3],
            [-double.MaxValue, double.MaxValue, .3]
        ];
        foreach (var interval in new[] { 0, 10, 20, -1 })
        foreach (var elapsed in boundaries)
            fixedCases.Add(CaptureFixed(interval, elapsed));
        var polledCases = new List<object>();
        for (var scenario = 0; scenario < 32; scenario++) {
            var context = new ThreadPolledUpdateContext();
            var steps = new List<object>();
            for (var index = 0; index < 96; index++) {
                var axis = DeviceAxis.All[index % 3];
                var elapsed = scenario == 0 ? -0d : scenario < 16 ? random.NextDouble() : special[(index + scenario) % special.Length];
                var duration = scenario == 0 ? 0d : scenario < 16 ? random.NextDouble() : special[(index + scenario * 3) % special.Length];
                context.UpdateStats(axis, new DeviceAxisAutoHomeEvent(.5, duration), elapsed);
                steps.Add(new { Axis = axis.Name, Duration = OutputFixtures.Bits(duration), Elapsed = OutputFixtures.Bits(elapsed), Average = OutputFixtures.Bits(context.AverageUpdateError) });
            }
            polledCases.Add(new { Steps = steps });
        }
        var recovery = new ThreadPolledUpdateContext();
        var recoverySteps = new List<object>();
        for (var index = 0; index < 32; index++) {
            var elapsed = index == 1 ? special[10] : index == 2 ? special[11] : .1;
            var axis = DeviceAxis.All[0];
            recovery.UpdateStats(axis, new DeviceAxisAutoHomeEvent(.5, .1), elapsed);
            recoverySteps.Add(new { Axis = axis.Name, Duration = OutputFixtures.Bits(.1), Elapsed = OutputFixtures.Bits(elapsed), Average = OutputFixtures.Bits(recovery.AverageUpdateError) });
        }
        if (recovery.AverageUpdateError != 0)
            throw new InvalidOperationException("Polling error never recovered after the NaNs aged out");
        polledCases.Add(new { Steps = recoverySteps });
        return new { Fixed = fixedCases, Polled = polledCases };
    }

    private static object CaptureFixed(int interval, IEnumerable<double> inputs)
    {
        var context = new ThreadFixedUpdateContext { UpdateInterval = interval };
        var steps = new List<object>();
        foreach (var elapsed in inputs) {
            context.UpdateStats(elapsed);
            steps.Add(new { Elapsed = OutputFixtures.Bits(elapsed), Interval = interval, Rate = context.AverageUpdateRate, Jitter = context.UpdateRateJitter });
        }
        return new { Steps = steps };
    }
}
