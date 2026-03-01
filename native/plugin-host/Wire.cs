using System.Buffers.Binary;
using System.Text.Json;
using System.Text.Json.Serialization;

namespace Rfp.PluginHost;

[JsonPolymorphic(TypeDiscriminatorPropertyName = "kind")]
[JsonDerivedType(typeof(Request), "request")]
[JsonDerivedType(typeof(Result), "result")]
[JsonDerivedType(typeof(Failure), "error")]
internal abstract record Frame;
internal sealed record Request(ulong Id, string Method, JsonElement Params) : Frame;
internal sealed record Result(ulong Id, JsonElement Value) : Frame;
internal sealed record Failure(ulong Id, int Code, string Message) : Frame;
internal sealed record ApplicationEndpoint(ushort Port, string Token);
internal sealed record ApplicationArguments(JsonElement Payload, ulong? SourceGeneration,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] ScriptAssignmentToken? ScriptAssignment = null);
internal sealed record Startup(ushort Port, string Token, ApplicationEndpoint? Application = null, bool AxisAccess = false, bool ViewAccess = false);
internal sealed record AxisDescription(string Name, string? FriendlyName, ulong DefaultValueBits, string?[]? FunscriptNames);
internal sealed record AxisTransitionRequest(string Axis, ulong TargetBits, ulong DurationBits);
internal sealed record PlaybackControl(ulong? Generation, bool? Playing, long? SeekTicks, ulong? SpeedBits);
internal sealed record ClockPosition(long Ticks, bool ForceSeek);
internal sealed record ScriptParameterRequest(string Axis, ulong ValueBits);
internal sealed record ReadScriptFileRequest(ushort[] Path, ulong[] Released);
internal sealed record ReadScriptFileResult(ushort[]? Name, ushort[]? Source, ulong? Handle, Dictionary<string, ulong>? Axes);
internal sealed record AssignScriptRequest(string Axis, ulong? Handle,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] ScriptData? Data = null);
internal sealed record ScriptAssignment(ushort[]? Name, ushort[]? Source, bool Linked);
internal sealed record ScriptAssignmentToken(string Axis, ulong Revision);
internal sealed record ScriptObservation(ulong? Generation, string Axis, ulong Revision, ScriptAssignment? Script);
internal sealed record ScriptSearchObservation(ulong? Generation, int PathType, ushort[]? ModifiedPath,
    ushort[]? OriginalPath, ushort[]? Source, ushort[]? Name, Dictionary<string, ScriptAssignment?>? Scripts);
internal sealed record RuntimeInfo(uint Protocol, string Upstream, string FrameworkVersion,
    string Architecture, string OperatingSystem, string[] Capabilities);

[JsonSourceGenerationOptions(PropertyNamingPolicy = JsonKnownNamingPolicy.CamelCase,
    UnmappedMemberHandling = JsonUnmappedMemberHandling.Disallow, AllowOutOfOrderMetadataProperties = true)]
[JsonSerializable(typeof(Frame))]
[JsonSerializable(typeof(Startup))]
[JsonSerializable(typeof(RuntimeInfo))]
[JsonSerializable(typeof(PluginManifest))]
[JsonSerializable(typeof(ushort[]))]
[JsonSerializable(typeof(ApplicationArguments))]
[JsonSerializable(typeof(ShortcutActionInfo[]))]
[JsonSerializable(typeof(ShortcutRequest))]
[JsonSerializable(typeof(AxisDescription[]))]
[JsonSerializable(typeof(AxisTransitionRequest))]
[JsonSerializable(typeof(ScriptParameterRequest))]
[JsonSerializable(typeof(ClockPosition))]
[JsonSerializable(typeof(PlaybackControl))]
[JsonSerializable(typeof(ReadScriptFileRequest))]
[JsonSerializable(typeof(ReadScriptFileResult))]
[JsonSerializable(typeof(AssignScriptRequest[]))]
[JsonSerializable(typeof(ScriptData))]
[JsonSerializable(typeof(ScriptObservation))]
[JsonSerializable(typeof(ScriptSearchObservation))]
[JsonSerializable(typeof(ViewMarkup))]
[JsonSerializable(typeof(ViewInput))]
[JsonSerializable(typeof(ViewRange))]
[JsonSerializable(typeof(ViewSelection))]
[JsonSerializable(typeof(Dictionary<string, JsonElement>))]
internal sealed partial class WireJson : JsonSerializerContext;

/// <summary>Borrowed stream; the runtime-control owner serializes reads and writes.</summary>
internal sealed class FrameStream(Stream stream)
{
    private const int MaxFrame = 16 * 1024 * 1024;

    internal async ValueTask<Frame?> ReadAsync(CancellationToken cancellationToken)
    {
        var header = new byte[4];
        if (await stream.ReadAsync(header.AsMemory(0, 1), cancellationToken).ConfigureAwait(false) == 0)
        {
            return null;
        }
        await stream.ReadExactlyAsync(header.AsMemory(1), cancellationToken).ConfigureAwait(false);
        var length = BinaryPrimitives.ReadUInt32LittleEndian(header);
        if (length is 0 or > MaxFrame)
        {
            throw new InvalidDataException("Invalid control frame length");
        }
        var bytes = new byte[length];
        await stream.ReadExactlyAsync(bytes, cancellationToken).ConfigureAwait(false);
        return JsonSerializer.Deserialize(bytes, WireJson.Default.Frame)
            ?? throw new InvalidDataException("Null control frame");
    }

    internal async ValueTask WriteAsync(Frame frame, CancellationToken cancellationToken)
    {
        var bytes = JsonSerializer.SerializeToUtf8Bytes(frame, WireJson.Default.Frame);
        if (bytes.Length > MaxFrame)
        {
            throw new InvalidDataException("Control frame exceeds size limit");
        }
        var header = new byte[4];
        BinaryPrimitives.WriteUInt32LittleEndian(header, (uint)bytes.Length);
        await stream.WriteAsync(header, cancellationToken).ConfigureAwait(false);
        await stream.WriteAsync(bytes, cancellationToken).ConfigureAwait(false);
        await stream.FlushAsync(cancellationToken).ConfigureAwait(false);
    }
}
