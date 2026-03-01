using System.Globalization;
using System.Text.Json;

namespace MultiFunPlayer.Common
{
    internal sealed record MediaPathChangedMessage(string Path, bool ReloadScripts = true, object Context = null);
    internal sealed record MediaResetMessage;
    internal sealed record MediaDurationChangedMessage(TimeSpan Duration);
    internal sealed record MediaPlayPauseMessage(bool ShouldBePlaying);
    internal sealed record MediaSeekMessage(TimeSpan Position);
    internal sealed record MediaChangePathMessage(string Path);
    internal sealed record MediaChangeSpeedMessage(double Speed);
}

internal sealed partial class MpvOracle
{
    internal List<object> Messages { get; } = [];
    private void PublishMessage(object message) => Messages.Add(message switch
    {
        MultiFunPlayer.Common.MediaPathChangedMessage value => new { Kind = "path", Value = value.Path },
        MultiFunPlayer.Common.MediaResetMessage => new { Kind = "reset" },
        MultiFunPlayer.Common.MediaPlayingChangedMessage value => new { Kind = "playing", Value = value.IsPlaying },
        MultiFunPlayer.Common.MediaDurationChangedMessage value => new { Kind = "duration", Value = Bits(value.Duration.TotalSeconds) },
        MultiFunPlayer.Common.MediaPositionChangedMessage value => new { Kind = "position", Value = Bits(value.Position.TotalSeconds), value.ForceSeek },
        MultiFunPlayer.Common.MediaSpeedChangedMessage value => new { Kind = "speed", Value = Bits(value.Speed) },
        _ => throw new InvalidOperationException("Unexpected original mpv message")
    });
    private static string Bits(double value) => BitConverter.DoubleToUInt64Bits(value).ToString("x16", CultureInfo.InvariantCulture);
}

internal static class MpvFixtures
{
    internal static object SeekTimes()
    {
        var random = new Random(318772);
        List<long> ticks = [long.MinValue, long.MaxValue, 0, 1, -1, 500, -500, 12345678];
        for (var index = 0; index < 4096; index++)
            ticks.Add(unchecked((long)((ulong)random.NextInt64() | ((ulong)(index % 2) << 63))));
        return ticks.Select(input => {
            var time = TimeSpan.FromTicks(input);
            return new { Ticks = input, Seconds = Bits(time.TotalSeconds),
                Text = time.TotalSeconds.ToString("F4").Replace(',', '.') };
        }).ToArray();
    }

    internal static object TimeSpans()
    {
        List<double> values = [double.NaN, double.PositiveInfinity, double.NegativeInfinity, -0d, 0d, double.Epsilon, -double.Epsilon, double.MaxValue, -double.MaxValue];
        foreach (var boundary in new[] { (double)long.MaxValue / 10000000, (double)long.MinValue / 10000000, 0.0000001, -0.0000001, 0.00005, -0.00005 })
            values.AddRange([Math.BitDecrement(boundary), boundary, Math.BitIncrement(boundary)]);
        var random = new Random(321879);
        for (var index = 0; index < 8192; index++)
            values.Add(BitConverter.UInt64BitsToDouble((ulong)random.NextInt64() | ((ulong)(index % 2) << 63)));
        return values.Select(input =>
        {
            string error = null;
            long? ticks = null;
            string seconds = null;
            string secondsF4 = null;
            try { var result = TimeSpan.FromSeconds(input); ticks = result.Ticks; seconds = Bits(result.TotalSeconds); secondsF4 = result.TotalSeconds.ToString("F4").Replace(',', '.'); }
            catch (Exception exception) { error = exception.GetType().Name; }
            return new { Input = Bits(input), InputF4 = input.ToString("F4").Replace(',', '.'), Ticks = ticks, Seconds = seconds, SecondsF4 = secondsF4, Error = error };
        }).ToArray();
    }
    private static string Bits(double value) => BitConverter.DoubleToUInt64Bits(value).ToString("x16", CultureInfo.InvariantCulture);

    internal static object Generate()
    {
        List<string[]> inputs = [
            ["{\"event\":\"seek\"}", "{\"event\":\"property-change\",\"name\":\"time-pos\",\"data\":\"-1\"}", "{\"event\":\"property-change\",\"name\":\"time-pos\",\"data\":\"1.23456789\"}", "{\"event\":\"property-change\",\"name\":\"time-pos\",\"data\":\"1.23456789\"}"],
            ["broken", "[]", "null", "{}", "{\"event\":\"seek\"}", "{\"event\":\"property-change\",\"name\":\"time-pos\"}", "{\"event\":\"property-change\",\"name\":\"time-pos\",\"data\":0}"],
            ["{\"event\":\"SeEk\"}", "{\"event\":\"PROPERTY-CHANGE\",\"name\":\"path\",\"data\":\"   \"}", "{\"event\":\"property-change\",\"name\":\"time-pos\",\"data\":0}"],
        ];
        string[] values = ["null", "true", "false", "0", "-0.0", "1", "-1", "1.23456789", "1e309", "NaN", "Infinity", "-Infinity", "{}", "[]", "\"\"", "\" \"", "\"yes\"", "\"YES\"", "\"no\"", "\"true\"", "\"1.23456789\"", "\"1,234.5\"", "\"-0\"", "\"NaN\"", "\"Infinity\"", "\"-Infinity\"", "\"nan\"", "\"1e309\"", "\"00:00:01\"", "\"α.mp4\"", "\"2026-11-17T12:34:56Z\"", "\"922337203685.4776\"", "\"922337203685.4777\""];
        foreach (var property in new[] { "path", "pause", "duration", "time-pos", "speed", "TIME-POS", "unknown" })
            foreach (var value in values)
                inputs.Add([$"{{\"event\":\"property-change\",\"name\":\"{property}\",\"data\":{value}}}"]);
        var protocolStart = inputs.Count;
        var random = new Random(842109);
        for (var index = 0; index < 1024; index++)
        {
            var number = index < 24 ? Math.ScaleB(1, index - 10) : random.NextDouble() * 500000;
            foreach (var property in new[] { "duration", "time-pos", "speed" })
                inputs.Add([$"{{\"event\":\"property-change\",\"name\":\"{property}\",\"data\":\"{number:R}\"}}"]);
        }
        return inputs.Select((lines, index) =>
        {
            var oracle = new MpvOracle();
            var steps = new List<object>();
            foreach (var line in lines)
            {
                oracle.Messages.Clear();
                string error = null;
                try { oracle.ReadLine(line); }
                catch (Exception exception) { error = exception.GetType().Name; }
                steps.Add(new { Line = line, Messages = oracle.Messages.ToArray(), Error = error });
                if (error != null) break;
            }
            return new { Kind = index < 3 || index >= protocolStart ? "protocol" : "conversion", Steps = steps };
        }).ToArray();
    }
}
