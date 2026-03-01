// Generated from unchanged MIT upstream source (Yoooi); do not edit.
using MultiFunPlayer.Common;
using Newtonsoft.Json;
using Newtonsoft.Json.Linq;

internal sealed partial class MpvOracle
{
    private bool nextPositionChangedIsSeek;
    internal void ReadLine(string message)
    {
        do
        {
                try
                {
                    var document = JObject.Parse(message);
                    if (!document.TryGetValue<string>("event", out var eventType))
                        continue;

                    if (string.Equals(eventType, "property-change", StringComparison.OrdinalIgnoreCase))
                    {
                        if (!document.TryGetValue<string>("name", out var propertyName) || !document.TryGetValue("data", out var dataToken))
                            continue;

                        switch (propertyName)
                        {
                            case "path":
                                if (dataToken.TryToObject<string>(out var path) && !string.IsNullOrWhiteSpace(path))
                                    PublishMessage(new MediaPathChangedMessage(path));
                                else
                                    PublishMessage(new MediaResetMessage());
                                break;
                            case "pause":
                                if (dataToken.TryToObject<string>(out var paused))
                                    PublishMessage(new MediaPlayingChangedMessage(!string.Equals(paused, "yes", StringComparison.OrdinalIgnoreCase)));
                                break;
                            case "duration":
                                if (dataToken.TryToObject<double>(out var duration) && duration >= 0)
                                    PublishMessage(new MediaDurationChangedMessage(TimeSpan.FromSeconds(duration)));
                                break;
                            case "time-pos":
                                if (dataToken.TryToObject<double>(out var position) && position >= 0)
                                {
                                    PublishMessage(new MediaPositionChangedMessage(TimeSpan.FromSeconds(position), ForceSeek: nextPositionChangedIsSeek));
                                    nextPositionChangedIsSeek = false;
                                }

                                break;
                            case "speed":
                                if (dataToken.TryToObject<double>(out var speed) && speed > 0)
                                    PublishMessage(new MediaSpeedChangedMessage(speed));
                                break;
                        }
                    }
                    else if (string.Equals(eventType, "seek", StringComparison.OrdinalIgnoreCase))
                    {
                        nextPositionChangedIsSeek = true;
                    }
                }
                catch (JsonException) { }
        } while (false);
    }
}
internal static class MpvWireOracle
{
    internal static string Format(object message)
    {
        static string CreateMessage(params string[] arguments)
        {
            var argumentsString = string.Join(", ", arguments.Select(s => $"\"{s}\""));
            return $"{{ \"command\": [{argumentsString}] }}";
        }

                return message switch
                {
                    MediaPlayPauseMessage playPauseMessage => CreateMessage("set_property", "pause", !playPauseMessage.ShouldBePlaying ? "yes" : "no"),
                    MediaSeekMessage seekMessage => CreateMessage("set_property", "time-pos", seekMessage.Position.TotalSeconds.ToString("F4").Replace(',', '.')),
                    MediaChangePathMessage changePathMessage => CreateMessage("loadfile", changePathMessage.Path.Replace('\\', '/')),
                    MediaChangeSpeedMessage changeSpeedMessage => CreateMessage("set_property", "speed", changeSpeedMessage.Speed.ToString("F4").Replace(',', '.')),
                    _ => null
                };
    }
}
namespace MultiFunPlayer.Common
{
internal static class MpvJsonExtensions
{
    public static bool TryToObject<T>(this JToken token, out T value) => TryToObject(token, JsonSerializer.CreateDefault(), out value);
    public static bool TryToObject<T>(this JToken token, JsonSerializerSettings settings, out T value) => TryToObject(token, JsonSerializer.CreateDefault(settings), out value);
    public static bool TryToObject<T>(this JToken token, JsonSerializer serializer, out T value)
    {
        value = default;

        try
        {
            if (token.Type == JTokenType.Null)
                return false;

#pragma warning disable CA2263 // Prefer generic overload when type is known
            if (token.ToObject(typeof(T), serializer) is T result)
            {
                value = result;
                return true;
            }
            else
            {
                value = default;
                return false;
            }
#pragma warning restore CA2263 // Prefer generic overload when type is known
        }
        catch (JsonException)
        {
            return false;
        }
    }

    public static bool TryGetValue<T>(this JObject o, string propertyName, out T value) => TryGetValue(o, propertyName, JsonSerializer.CreateDefault(), out value);
    public static bool TryGetValue<T>(this JObject o, string propertyName, JsonSerializerSettings settings, out T value) => TryGetValue(o, propertyName, JsonSerializer.CreateDefault(settings), out value);
    public static bool TryGetValue<T>(this JObject o, string propertyName, JsonSerializer serializer, out T value)
    {
        value = default;
        return o.TryGetValue(propertyName, out var token) && token.TryToObject(serializer, out value);
    }

}
}
