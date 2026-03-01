using System.Globalization;
using System.Text.Json;
using MultiFunPlayer.Common;

// Every result comes from the unchanged original math declarations. Inputs
// deliberately include paired marked NaNs and generated invalid operations.
internal static class InterpolationFixtures
{
    internal static string[] Generate() => File.ReadLines("parity/fixtures/interpolation-inputs.jsonl")
        .Select(line => {
            using var document = JsonDocument.Parse(line);
            var input = document.RootElement;
            var values = input.GetProperty("args").EnumerateArray()
                .Select(value => BitConverter.UInt64BitsToDouble(ulong.Parse(value.GetString(), NumberStyles.HexNumber, CultureInfo.InvariantCulture)))
                .ToArray();
            var result = input.GetProperty("mode").GetString() switch {
                "hermite" => Interpolation.CubicHermite(values[0], values[1], values[2], values[3], values[4], values[5], values[6]),
                "pchip" => Interpolation.Pchip(values[0], values[1], values[2], values[3], values[4], values[5], values[6], values[7], values[8]),
                "linear" => Interpolation.Linear(values[0], values[1], values[2], values[3], values[4]),
                "makima" => Interpolation.Makima(values[0], values[1], values[2], values[3], values[4], values[5], values[6], values[7], values[8], values[9], values[10], values[11], values[12]),
                _ => throw new InvalidOperationException("Unknown interpolation fixture mode")
            };
            return BitConverter.DoubleToUInt64Bits(result).ToString("x16", CultureInfo.InvariantCulture);
        }).ToArray();
}
