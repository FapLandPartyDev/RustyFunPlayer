using MultiFunPlayer.Common;
using System.Globalization;
using System.Text;

internal static class TCodeSymbolsFixtures
{
    // Explicit NumberFormatInfo avoids depending on the host's NLS/ICU locale
    // database. Selecting the application's live culture remains a separate gate.
    internal static object Generate()
    {
        (string Name, string Negative, string Nan, string PositiveInfinity, string NegativeInfinity)[] symbols =
        [
            ("invariant", "-", "NaN", "Infinity", "-Infinity"),
            ("observed-finnish-icu72", "\u2212", "ep\u00e4luku", "\u221e", "\u2212\u221e"),
            ("bidi", "\u061c-", "\u0644\u064a\u0633", "\u221e", "\u061c-\u221e"),
            ("empty", "", "", "", ""),
            ("ascii", "NEG", "not-a-number", "plus-inf", "minus-inf"),
            ("surrogates", "\ud83d\ude00", "\ud800", "\udc00", "\ud800\ud800\udc00\udc00"),
            ("controls", "\0-\t", "\nNaN", " \r+", "\t\n-"),
        ];
        double[] values = [-0d, 0d, -.5, .5, -.0005, .0005, -double.Epsilon, double.Epsilon,
            double.NaN, double.NegativeInfinity, double.PositiveInfinity, double.MinValue, double.MaxValue];
        double?[] intervals = [null, -100, -0d, 0d, .25, 10, double.NaN, double.NegativeInfinity, double.PositiveInfinity];
        var saved = CultureInfo.CurrentCulture;
        try
        {
            return symbols.Select(symbol =>
            {
                var culture = (CultureInfo)CultureInfo.InvariantCulture.Clone();
                culture.NumberFormat.NegativeSign = symbol.Negative;
                culture.NumberFormat.NaNSymbol = symbol.Nan;
                culture.NumberFormat.PositiveInfinitySymbol = symbol.PositiveInfinity;
                culture.NumberFormat.NegativeInfinitySymbol = symbol.NegativeInfinity;
                CultureInfo.CurrentCulture = culture;
                var axis = DeviceAxis.Parse("L0");
                var commands = values.SelectMany(value => intervals.Select(interval =>
                {
                    KeyValuePair<DeviceAxis, double>[] frame = [new(axis, value)];
                    var text = interval.HasValue ? DeviceAxis.ToString(frame, interval.Value) : DeviceAxis.ToString(frame);
                    return new
                    {
                        Value = OutputFixtures.Bits(value),
                        Interval = interval.HasValue ? OutputFixtures.Bits(interval.Value) : null,
                        Utf16 = Units(text),
                        Ascii = Convert.ToHexString(Encoding.ASCII.GetBytes(text)),
                    };
                })).ToArray();
                return new
                {
                    symbol.Name,
                    NegativeSign = Units(symbol.Negative),
                    Nan = Units(symbol.Nan),
                    PositiveInfinity = Units(symbol.PositiveInfinity),
                    NegativeInfinity = Units(symbol.NegativeInfinity),
                    Commands = commands,
                };
            }).ToArray();
        }
        finally
        {
            CultureInfo.CurrentCulture = saved;
        }
    }

    private static int[] Units(string text) => text.Select(character => (int)character).ToArray();
}
