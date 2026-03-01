using System.Globalization;
using System.Text.Json;
using System.Text.Json.Serialization;

/// <summary>UIAutomation can return NaN for ordinary progress-bar step values.</summary>
internal sealed class DoubleBitsConverter : JsonConverter<double>
{
    public override double Read(ref Utf8JsonReader reader, Type type, JsonSerializerOptions options) =>
        throw new NotSupportedException("Capture records are write-only");

    public override void Write(Utf8JsonWriter writer, double value, JsonSerializerOptions options)
    {
        writer.WriteStartObject();
        writer.WriteString("Bits", BitConverter.DoubleToUInt64Bits(value).ToString("x16", CultureInfo.InvariantCulture));
        writer.WriteString("Text", value.ToString("R", CultureInfo.InvariantCulture));
        writer.WriteEndObject();
    }
}
