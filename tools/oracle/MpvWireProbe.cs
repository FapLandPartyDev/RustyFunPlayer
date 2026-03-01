using System.Globalization;
using System.Text.Json;
using MultiFunPlayer.Common;

internal static class MpvWireProbe
{
    private static string Text(JsonElement value) => value.ValueKind == JsonValueKind.Null ? null :
        new string(value.EnumerateArray().Select(unit => (char)unit.GetUInt16()).ToArray());
    private static int[] Units(string text) => text.Select(unit => (int)unit).ToArray();

    internal static async Task Run(string input, string output)
    {
        using var result = new StreamWriter(output, false, new System.Text.UTF8Encoding(false));
        foreach (var line in File.ReadLines(input))
        {
            using var document = JsonDocument.Parse(line);
            var value = document.RootElement;
            var culture = (CultureInfo)CultureInfo.GetCultureInfo(value.GetProperty("Culture").GetString()).Clone();
            var format = culture.NumberFormat;
            if (value.TryGetProperty("Custom", out var custom))
            {
                format.NegativeSign = Text(custom.GetProperty("Negative"));
                format.NumberDecimalSeparator = Text(custom.GetProperty("Decimal"));
                format.NaNSymbol = Text(custom.GetProperty("NaN"));
                format.PositiveInfinitySymbol = Text(custom.GetProperty("PositiveInfinity"));
                format.NegativeInfinitySymbol = Text(custom.GetProperty("NegativeInfinity"));
            }
            CultureInfo.CurrentCulture = culture;
            object message = value.GetProperty("Kind").GetString() switch {
                "load" => new MediaChangePathMessage(Text(value.GetProperty("Path"))),
                "pause" => new MediaPlayPauseMessage(value.GetProperty("Playing").GetBoolean()),
                "seek" => new MediaSeekMessage(TimeSpan.FromTicks(value.GetProperty("Ticks").GetInt64())),
                "speed" => new MediaChangeSpeedMessage(BitConverter.UInt64BitsToDouble(ulong.Parse(value.GetProperty("Bits").GetString(), NumberStyles.HexNumber, CultureInfo.InvariantCulture))),
                _ => throw new InvalidOperationException("Unknown wire fixture message")
            };
            using var stream = new MemoryStream();
            var writer = new StreamWriter(stream) { AutoFlush = true };
            if (value.TryGetProperty("Newline", out var newline)) writer.NewLine = Text(newline);
            string error = null;
            string disposeError = null;
            try { await writer.WriteLineAsync(MpvWireOracle.Format(message).AsMemory()); }
            catch (Exception exception) { error = exception.GetType().Name; }
            var before = Convert.ToHexString(stream.ToArray());
            try { await writer.DisposeAsync(); } catch (Exception exception) { disposeError = exception.GetType().Name; }
            result.WriteLine(JsonSerializer.Serialize(new {
                Symbols = new { Negative = Units(format.NegativeSign), Decimal = Units(format.NumberDecimalSeparator), NaN = Units(format.NaNSymbol),
                    PositiveInfinity = Units(format.PositiveInfinitySymbol), NegativeInfinity = Units(format.NegativeInfinitySymbol) },
                Newline = Units(writer.NewLine),
                Result = new { Hex = before, AfterDisposeHex = Convert.ToHexString(stream.ToArray()), Error = error, DisposeError = disposeError }
            }));
        }
    }
}
