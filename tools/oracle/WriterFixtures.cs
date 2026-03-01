using System.Globalization;
using MultiFunPlayer.Script;

internal static class WriterFixtures
{
    internal static object[] Generate()
    {
        var numbers = new List<double> { -0d, 0, .1, .5, 1, -1, .00001, .0001, .00009999999999999999,
            1e15, 1e16, 1e17, 1e18, .0005, .0015, .0025, -.0005, -.0015, double.Epsilon, double.MaxValue, double.MinValue,
            double.NaN, double.PositiveInfinity, double.NegativeInfinity };
        // Original-writer regressions from the independent shortest-decimal audit.
        foreach (var bits in new[] { "42eee28cd9104c64", "c31373bab96c4d1d", "42ed6b7d1f3557e4", "430c6bf526340002", "0410000000000000", "03a47ae147ae147b", "3df47ae147ae147b" })
            numbers.Add(BitConverter.UInt64BitsToDouble(ulong.Parse(bits, NumberStyles.HexNumber, CultureInfo.InvariantCulture)));
        // Exercise both signs of every binary power, including subnormals.
        // This guards the pinned .NET 9 Dragon4 unequal-margin regression.
        for (var exponent = -1074; exponent <= 1023; exponent++) {
            var value = Math.ScaleB(1d, exponent);
            numbers.Add(value);
            numbers.Add(-value);
        }
        var random = new Random(154265);
        for (var index = 0; index < 1024; index++) {
            var bytes = new byte[8]; random.NextBytes(bytes);
            numbers.Add(BitConverter.ToDouble(bytes));
        }
        var cases = new List<object>();
        foreach (var value in numbers) {
            var position = value;
            string csv, funscript;
            var path = Path.Join(Path.GetTempPath(), "mfp-writer-" + Guid.NewGuid().ToString("N"));
            try {
                using (var writer = new CsvWriter(path)) writer.Write(position, value);
                csv = File.ReadAllText(path); File.Delete(path);
                using (var writer = new FunscriptWriter(path)) writer.Write(position, value);
                funscript = File.ReadAllText(path);
            } finally { File.Delete(path); }
            cases.Add(new {
                Position = BitConverter.DoubleToUInt64Bits(position).ToString("x16", CultureInfo.InvariantCulture),
                Value = BitConverter.DoubleToUInt64Bits(value).ToString("x16", CultureInfo.InvariantCulture),
                Csv = csv, Funscript = funscript
            });
        }
        return cases.ToArray();
    }
    internal static object[] Sequences()
    {
        double[][][] sequences = [ [], [[0, .2], [.02, .8], [.04, .2]],
            [[-.0005, -0d], [.0005, .25], [.0015, .75], [.0025, 1], [10, double.NaN]] ];
        return sequences.Select(samples => {
            string csv, funscript;
            var path = Path.Join(Path.GetTempPath(), "mfp-writer-sequence-" + Guid.NewGuid().ToString("N"));
            try {
                using (var writer = new CsvWriter(path)) foreach (var sample in samples) writer.Write(sample[0], sample[1]);
                csv = File.ReadAllText(path); File.Delete(path);
                using (var writer = new FunscriptWriter(path)) foreach (var sample in samples) writer.Write(sample[0], sample[1]);
                funscript = File.ReadAllText(path);
            } finally { File.Delete(path); }
            return (object)new {
                Samples = samples.Select(sample => sample.Select(value => BitConverter.DoubleToUInt64Bits(value).ToString("x16", CultureInfo.InvariantCulture)).ToArray()).ToArray(),
                Csv = csv, Funscript = funscript
            };
        }).ToArray();
    }

}
