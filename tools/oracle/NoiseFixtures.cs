using System.Globalization;
using MultiFunPlayer.Common;

internal static class NoiseFixtures
{
    internal static object[] Generate()
    {
        var coordinates = new List<(double X, double Y)> {
            (0, 0), (-0d, 0), (.25, .75), (-.25, -.75), (1, -1), (-1, 1),
            (100.5, -100.5), (2147483646.25, .5), (-2147483647.25, .5),
            (1e20, 1e20), (-1e20, -1e20), (double.MaxValue, double.MaxValue)
        };
        var random = new Random(23006);
        for (var index = 0; index < 64; index++)
            coordinates.Add((random.NextDouble() * 200 - 100, random.NextDouble() * 200 - 100));
        (int Octaves, double Persistence, double Lacunarity)[] parameters = [(1, 1, 1), (3, .5, 2),
            (4, .3, 1.7), (0, 1, 1), (-1, 1, 1), (2, -1, 1)];
        var cases = new List<object>();
        foreach (var seed in new[] { 0L, 1, -1, 42, 23006, -5000, long.MinValue, long.MaxValue }) {
            var noise = new OpenSimplex(seed);
            foreach (var (x, y) in coordinates)
            foreach (var (octaves, persistence, lacunarity) in parameters) {
                string value = null, error = null;
                try { value = Bits(noise.Calculate2D(x, y, octaves, persistence, lacunarity)); }
                catch (Exception exception) { error = exception.GetType().Name; }
                cases.Add(new {
                    Seed = seed.ToString(CultureInfo.InvariantCulture), X = Bits(x), Y = Bits(y),
                    Octaves = octaves, Persistence = Bits(persistence), Lacunarity = Bits(lacunarity),
                    Value = value, Error = error
                });
            }
        }
        return cases.ToArray();
    }

    private static string Bits(double value) => BitConverter.DoubleToUInt64Bits(value).ToString("x16", CultureInfo.InvariantCulture);
}
