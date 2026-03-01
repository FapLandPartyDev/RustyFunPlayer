using System.Net;
using System.Net.Sockets;
using System.Text.Json;
using MultiFunPlayer.Common;
using MultiFunPlayer.Script;
using NLog;

namespace Rfp.PluginHost;

// Plugins publish synchronously, including from startup and shutdown hooks.
// A separate connection leaves these calls independent of lifecycle replies.
internal sealed class ApplicationCalls(TcpClient client) : IDisposable
{
    private readonly FrameStream _frames = new(client.GetStream());
    private readonly Lock _gate = new();
    private static readonly Logger Logger = LogManager.GetCurrentClassLogger();
    private readonly AsyncLocal<ulong?> _sourceGeneration = new();
    private readonly AsyncLocal<ScriptCallback?> _scriptCallback = new();
    private readonly Dictionary<ulong, WeakReference<ReadScriptResource>> _assets = [];
    private ulong _requestId;

    internal static async Task<ApplicationCalls> ConnectAsync(ApplicationEndpoint endpoint, CancellationToken token)
    {
        var secret = Convert.FromHexString(endpoint.Token);
        if (secret.Length != 32 || endpoint.Port == 0)
        {
            throw new InvalidDataException("Invalid application endpoint");
        }
        var client = new TcpClient(AddressFamily.InterNetwork) { NoDelay = true };
        try
        {
            await client.ConnectAsync(IPAddress.Loopback, endpoint.Port, token).ConfigureAwait(false);
            await client.GetStream().WriteAsync(secret, token).ConfigureAwait(false);
            return new ApplicationCalls(client);
        }
        catch
        {
            client.Dispose();
            throw;
        }
    }

    internal void ChangePath(string? path)
    {
        var units = path?.Select(character => (ushort)character).ToArray();
        Call("media.change-path", JsonSerializer.SerializeToElement(units, WireJson.Default.UInt16Array));
    }

    internal ScriptReaderResult ReadFunscript(string path)
    {
        lock (_gate)
        {
            ulong[] released = [.. _assets.Where(pair => !pair.Value.TryGetTarget(out _)).Select(pair => pair.Key)];
            var request = new ReadScriptFileRequest([.. path.Select(character => (ushort)character)], released);
            var result = Call("script.read-funscript",
                JsonSerializer.SerializeToElement(request, WireJson.Default.ReadScriptFileRequest))
                .Deserialize(WireJson.Default.ReadScriptFileResult);
            foreach (var id in released)
            {
                _assets.Remove(id);
            }
            if (result is null)
            {
                return new ScriptReaderResult(null, null, null, null);
            }

            var name = RuntimeControl.FromUnits(result.Name);
            var source = RuntimeControl.FromUnits(result.Source);
            if (result.Handle is { } handle)
            {
                return new ScriptReaderResult(name, source, Open(handle), null);
            }
            var resources = new Dictionary<DeviceAxis, IScriptResource>();
            if (result.Axes is { } axes)
            {
                foreach (var (axisName, id) in axes)
                {
                    if (DeviceAxis.TryParse(axisName, out var axis))
                    {
                        resources.Add(axis, Open(id));
                    }
                }
            }
            return new ScriptReaderResult(name, source, null, resources);

            ReadScriptResource Open(ulong id)
            {
                var resource = new ReadScriptResource(name, source, id, this);
                _assets.Add(id, new WeakReference<ReadScriptResource>(resource));
                return resource;
            }
        }
    }

    internal ScriptResource ReadScriptData(ulong handle) =>
        (Call("script.data", JsonSerializer.SerializeToElement(handle)).Deserialize(WireJson.Default.ScriptData)
            ?? throw new InvalidDataException("Expected script data from the application")).ToResource();

    internal void AssignScripts(IReadOnlyDictionary<DeviceAxis, IScriptResource?>? scripts)
    {
        if (scripts is null || scripts.Count == 0)
        {
            return;
        }
        var assignments = scripts.Select(pair => pair.Value switch
        {
            null => new AssignScriptRequest(pair.Key.Name, null),
            ReadScriptResource resource when resource.Owner == this => new AssignScriptRequest(pair.Key.Name, resource.Handle),
            { } resource => new AssignScriptRequest(pair.Key.Name, null, ScriptData.FromResource(resource)),
        }).ToArray();
        Call("script.assign", JsonSerializer.SerializeToElement(assignments, WireJson.Default.AssignScriptRequestArray));
        // A concurrent reader can relinquish unreferenced handles to Rust.
        GC.KeepAlive(scripts);
    }

    internal void Play(bool playing) => Call("media.play", JsonSerializer.SerializeToElement(playing));

    internal void Seek(TimeSpan position) => Call("media.seek", JsonSerializer.SerializeToElement(position.Ticks));

    internal void Speed(double speed) => Call("media.speed", JsonSerializer.SerializeToElement(BitConverter.DoubleToUInt64Bits(speed)));

    internal ulong ReadMediaProperty(string name) => Call("media.property", JsonSerializer.SerializeToElement(name)).GetUInt64();

    internal void UpdateMedia(string method, long value) => Call(method, JsonSerializer.SerializeToElement(value));

    internal void UpdateMedia(string method, ulong value) => Call(method, JsonSerializer.SerializeToElement(value));

    internal void SetMediaPlaying(bool playing) => Call("media.observed-playing", JsonSerializer.SerializeToElement(playing));

    internal void SetMediaPosition(MediaPositionChangedMessage message) => Call("media.observed-position",
        JsonSerializer.SerializeToElement(new ClockPosition(message.Position.Ticks, message.ForceSeek), WireJson.Default.ClockPosition));

    internal AxisDescription[] Axes() =>
        Call("axis.catalog", JsonSerializer.SerializeToElement<object?>(null))
            .Deserialize(WireJson.Default.AxisDescriptionArray)
        ?? throw new InvalidDataException("Null axis catalog from application");

    internal double AxisValue(DeviceAxis axis) =>
        BitConverter.UInt64BitsToDouble(Call("axis.value", JsonSerializer.SerializeToElement(axis.Name)).GetUInt64());

    internal void SetAxis(DeviceAxis axis, double target, double duration) =>
        Call("axis.transition", JsonSerializer.SerializeToElement(
            new AxisTransitionRequest(axis.Name, BitConverter.DoubleToUInt64Bits(target), BitConverter.DoubleToUInt64Bits(duration)),
            WireJson.Default.AxisTransitionRequest));

    internal ValueTask SetScriptParameterAsync(string method, DeviceAxis axis, double value, bool invokeDirectly)
    {
        var parameters = JsonSerializer.SerializeToElement(
            new ScriptParameterRequest(axis.Name, BitConverter.DoubleToUInt64Bits(value)),
            WireJson.Default.ScriptParameterRequest);
        var callback = _scriptCallback.Value;
        if (callback is not null)
        {
            var pending = callback.Enqueue(() => Call(method, parameters));
            if (!invokeDirectly)
            {
                return new ValueTask(pending);
            }
            pending.GetAwaiter().GetResult();
        }
        else
        {
            Call(method, parameters);
        }
        return ValueTask.CompletedTask;
    }

    internal void ShortcutActionsChanged() =>
        Call("shortcut.actions-changed", JsonSerializer.SerializeToElement<object?>(null));

    internal void ViewChanged(Dictionary<string, JsonElement> values) =>
        Call("view.values", JsonSerializer.SerializeToElement(values, WireJson.Default.DictionaryStringJsonElement));

    internal async ValueTask WithSourceAsync(ulong? generation, Func<ValueTask> handler)
    {
        var previous = _sourceGeneration.Value;
        _sourceGeneration.Value = generation;
        try
        {
            await handler().ConfigureAwait(false);
        }
        finally
        {
            _sourceGeneration.Value = previous;
        }
    }

    internal async ValueTask WithScriptAsync(ulong? generation, ScriptAssignmentToken assignment,
        Func<ValueTask> handler, CancellationToken stopped)
    {
        var previous = _scriptCallback.Value;
        var callback = new ScriptCallback(assignment, stopped);
        _scriptCallback.Value = callback;
        try
        {
            await WithSourceAsync(generation, async () =>
            {
                try
                {
                    await handler().ConfigureAwait(false);
                }
                finally
                {
                    try
                    {
                        // Plugins may discard a returned ValueTask. Join
                        // admitted work before acknowledging the assignment.
                        await callback.Close().ConfigureAwait(false);
                    }
                    catch (Exception error)
                    {
                        Logger.Warn(error, "Applying a plugin script adjustment failed");
                    }
                }
            }).ConfigureAwait(false);
        }
        finally
        {
            _scriptCallback.Value = previous;
        }
    }

    private JsonElement Call(string method, JsonElement parameters)
    {
        lock (_gate)
        {
            _requestId = checked(_requestId + 1);
            var arguments = new ApplicationArguments(parameters, _sourceGeneration.Value,
                _scriptCallback.Value?.Assignment);
            var request = new Request(_requestId, method,
                JsonSerializer.SerializeToElement(arguments, WireJson.Default.ApplicationArguments));
            using var deadline = new CancellationTokenSource(TimeSpan.FromSeconds(3));
            Frame? response;
            try
            {
                response = SendAsync(request, deadline.Token).GetAwaiter().GetResult();
            }
            catch
            {
                Dispose();
                throw;
            }
            if (response is Result accepted && accepted.Id == _requestId)
            {
                return accepted.Value;
            }
            if (response is Failure rejected && rejected.Id == _requestId)
            {
                throw new InvalidOperationException(rejected.Message);
            }
            Dispose();
            throw new InvalidDataException("Unmatched application reply");
        }
    }

    private async Task<Frame?> SendAsync(Frame frame, CancellationToken token)
    {
        await _frames.WriteAsync(frame, token).ConfigureAwait(false);
        return await _frames.ReadAsync(token).ConfigureAwait(false);
    }

    public void Dispose() => client.Dispose();

    private sealed class ScriptCallback(ScriptAssignmentToken assignment, CancellationToken stopped)
    {
        private readonly Lock _gate = new();
        private Task _tail = Task.CompletedTask;
        private bool _closed;
        public ScriptAssignmentToken Assignment { get; } = assignment;

        public Task Enqueue(Action action)
        {
            lock (_gate)
            {
                if (_closed || stopped.IsCancellationRequested)
                {
                    return Task.CompletedTask;
                }
                _tail = _tail.ContinueWith(previous =>
                {
                    // Observe earlier failures while retaining submission order.
                    if (previous.IsFaulted)
                    {
                        Logger.Warn(previous.Exception, "Applying a plugin script adjustment failed");
                    }
                    if (!stopped.IsCancellationRequested)
                    {
                        action();
                    }
                }, CancellationToken.None, TaskContinuationOptions.None, TaskScheduler.Default);
                return _tail;
            }
        }

        public Task Close()
        {
            lock (_gate)
            {
                _closed = true;
                return _tail;
            }
        }
    }
}
