using System.Net;
using System.Net.Sockets;
using System.Runtime.InteropServices;
using System.Text;
using System.Text.Json;
using MultiFunPlayer.Common;
using MultiFunPlayer.MediaSource.MediaResource;
using MultiFunPlayer.Script;
using NLog;
using NLog.Config;
using NLog.Targets;

namespace Rfp.PluginHost;

internal static class RuntimeControl
{
    private static readonly Logger Logger = LogManager.GetCurrentClassLogger();

    internal static async Task RunAsync()
    {
        using var startupTimeout = new CancellationTokenSource(TimeSpan.FromSeconds(30));
        using var input = Console.OpenStandardInput();
        // Console.In.ReadLineAsync can block synchronously in .NET 9. The
        // bootstrap owns one bounded background read; timeout exits the helper
        // even when its parent leaves the pipe open without completing a line.
        var configuration = await Task.Run(() => ReadBootstrap(input)).WaitAsync(startupTimeout.Token).ConfigureAwait(false);
        var startup = JsonSerializer.Deserialize(configuration, WireJson.Default.Startup)
            ?? throw new InvalidDataException("Null bootstrap configuration");
        var token = Convert.FromHexString(startup.Token);
        if (token.Length != 32 || startup.Port == 0)
        {
            throw new InvalidDataException("Invalid bootstrap configuration");
        }
        using var client = new TcpClient(AddressFamily.InterNetwork) { NoDelay = true };
        await client.ConnectAsync(IPAddress.Loopback, startup.Port, startupTimeout.Token).ConfigureAwait(false);
        await using var stream = client.GetStream();
        await stream.WriteAsync(token, startupTimeout.Token).ConfigureAwait(false);
        var frames = new FrameStream(stream);
        using var application = startup.Application is { } endpoint
            ? await ApplicationCalls.ConnectAsync(endpoint, startupTimeout.Token).ConfigureAwait(false)
            : null;
        FunscriptReader.Application = startup.AxisAccess ? application : null;
        using var notifications = new CancellationTokenSource();
        using var plugins = new HeadlessPlugins(application, startup.AxisAccess, startup.ViewAccess);
        var monitoringNotifications = false;
        var logs = new LoggingConfiguration();
        logs.AddRule(LogLevel.Info, LogLevel.Fatal, new ConsoleTarget { StdErr = true, Layout = "${level} ${message} ${exception:format=tostring}" });
        LogManager.Configuration = logs;
        while (await frames.ReadAsync(CancellationToken.None).ConfigureAwait(false) is { } frame)
        {
            if (frame is not Request request || request.Id == 0)
            {
                throw new InvalidDataException("Expected runtime control request");
            }
            switch (request.Method)
            {
                case "runtime.describe":
                    string[] capabilities = application is null
                        ? ["runtime-control", "plugin-inspection", "plugin-headless-lifecycle"]
                        : ["runtime-control", "plugin-inspection", "plugin-headless-lifecycle", "plugin-media-path", "plugin-media-control", "plugin-media-control-events", "plugin-position-events", "plugin-shortcut-actions", "plugin-action-updates"];
                    if (startup.AxisAccess && application is not null)
                    {
                        capabilities = [.. capabilities, "plugin-axis-motion", "plugin-script-assignments", "plugin-script-search"];
                    }
                    if (startup.ViewAccess && application is not null)
                    {
                        capabilities = [.. capabilities, "plugin-xaml-view"];
                    }
                    var information = new RuntimeInfo(1, "36c08fbb99ac9398a63ff1cca1bbf68cd2228a94",
                        Environment.Version.ToString(), RuntimeInformation.ProcessArchitecture.ToString(),
                        OperatingSystem.IsLinux() ? "linux" : OperatingSystem.IsWindows() ? "windows" : OperatingSystem.IsMacOS() ? "macos" : "unknown",
                        capabilities);
                    await frames.WriteAsync(new Result(request.Id,
                        JsonSerializer.SerializeToElement(information, WireJson.Default.RuntimeInfo)), CancellationToken.None).ConfigureAwait(false);
                    break;
                case "plugin.inspect":
                    await frames.WriteAsync(InspectPlugin(request), CancellationToken.None).ConfigureAwait(false);
                    break;
                case "plugin.load":
                    await frames.WriteAsync(LoadPlugin(request, plugins), CancellationToken.None).ConfigureAwait(false);
                    break;
                case "plugin.activate":
                case "plugin.deactivate":
                    await frames.WriteAsync(PluginStateChange(request,
                        () => plugins.SetActive(request.Method == "plugin.activate")), CancellationToken.None).ConfigureAwait(false);
                    break;
                case "plugin.stop":
                    await frames.WriteAsync(PluginStateChange(request, plugins.Stop), CancellationToken.None).ConfigureAwait(false);
                    break;
                case "plugin.position-subscribed":
                case "plugin.script-subscribed":
                case "plugin.search-subscribed":
                    var subscribed = application is not null && request.Method switch
                    {
                        "plugin.position-subscribed" => plugins.HandlesMediaPosition,
                        "plugin.script-subscribed" => plugins.HandlesScriptChanges,
                        _ => plugins.HandlesScriptSearch,
                    };
                    if (subscribed && !monitoringNotifications)
                    {
                        monitoringNotifications = true;
                        _ = Task.Run(() => MonitorNotificationLifetime(input, notifications));
                    }
                    await frames.WriteAsync(PluginStateChange(request, () => subscribed), CancellationToken.None).ConfigureAwait(false);
                    break;
                case "plugin.control-subscribed":
                    await frames.WriteAsync(PluginStateChange(request, () => plugins.HandlesMediaControls),
                        CancellationToken.None).ConfigureAwait(false);
                    break;
                case "plugin.control":
                    await frames.WriteAsync(await NotifyMediaControlAsync(request, plugins).ConfigureAwait(false),
                        CancellationToken.None).ConfigureAwait(false);
                    break;
                case "plugin.position":
                    await frames.WriteAsync(await NotifyPositionAsync(request, plugins, notifications.Token).ConfigureAwait(false), CancellationToken.None).ConfigureAwait(false);
                    break;
                case "plugin.script-changed":
                    await frames.WriteAsync(await NotifyScriptAsync(request, plugins, notifications.Token).ConfigureAwait(false), CancellationToken.None).ConfigureAwait(false);
                    break;
                case "plugin.script-search":
                    await frames.WriteAsync(await NotifyScriptSearchAsync(request, plugins, notifications.Token).ConfigureAwait(false), CancellationToken.None).ConfigureAwait(false);
                    break;
                case "plugin.watch-actions":
                    await frames.WriteAsync(PluginStateChange(request, plugins.WatchShortcutActions),
                        CancellationToken.None).ConfigureAwait(false);
                    break;
                case "plugin.actions":
                    await frames.WriteAsync(new Result(request.Id,
                        JsonSerializer.SerializeToElement(plugins.DescribeActions(), WireJson.Default.ShortcutActionInfoArray)), CancellationToken.None).ConfigureAwait(false);
                    break;
                case "plugin.action-invoke":
                    await frames.WriteAsync(await InvokeActionAsync(request, plugins).ConfigureAwait(false), CancellationToken.None).ConfigureAwait(false);
                    break;
                case "plugin.view":
                    await frames.WriteAsync(new Result(request.Id,
                        JsonSerializer.SerializeToElement(plugins.DescribeView(), WireJson.Default.ViewMarkup!)), CancellationToken.None).ConfigureAwait(false);
                    break;
                case "plugin.view-action":
                    var action = request.Params.ValueKind == JsonValueKind.String ? request.Params.GetString() : null;
                    await frames.WriteAsync(action is { Length: > 0 }
                        ? PluginStateChange(request, () => plugins.InvokeViewAction(action))
                        : new Failure(request.Id, -32602, "Expected a plugin view action"), CancellationToken.None).ConfigureAwait(false);
                    break;
                case "plugin.view-toggle-checkbox":
                case "plugin.view-cycle-checkbox":
                    var threeState = request.Method == "plugin.view-cycle-checkbox";
                    var binding = request.Params.ValueKind == JsonValueKind.String ? request.Params.GetString() : null;
                    await frames.WriteAsync(binding is { Length: > 0 }
                        ? PluginStateChange(request, () => plugins.ToggleViewCheckBox(binding, threeState))
                        : new Failure(request.Id, -32602, "Expected a plugin checkbox binding"), CancellationToken.None).ConfigureAwait(false);
                    break;
                case "plugin.view-value":
                    var inputValue = ParseViewInput(request.Params);
                    await frames.WriteAsync(inputValue is { Binding.Length: > 0, Value.ValueKind: JsonValueKind.Number }
                        ? PluginStateChange(request, () => plugins.SetViewValue(inputValue.Binding, inputValue.Value))
                        : new Failure(request.Id, -32602, "Expected a plugin control binding and numeric value"),
                        CancellationToken.None).ConfigureAwait(false);
                    break;
                case "runtime.shutdown":
                    var stopped = PluginStateChange(request, plugins.Stop);
                    await frames.WriteAsync(stopped is Failure ? stopped : new Result(request.Id, JsonSerializer.SerializeToElement(true)),
                        CancellationToken.None).ConfigureAwait(false);
                    return;
                default:
                    await frames.WriteAsync(new Failure(request.Id, -32601, "Unknown runtime control method"), CancellationToken.None).ConfigureAwait(false);
                    break;
            }
        }
    }

    private static ViewInput? ParseViewInput(JsonElement parameters)
    {
        try
        {
            return parameters.Deserialize(WireJson.Default.ViewInput);
        }
        catch (JsonException)
        {
            return null;
        }
    }

    private static void MonitorNotificationLifetime(Stream input, CancellationTokenSource notifications)
    {
        try
        {
            _ = input.ReadByte();
        }
        catch (ObjectDisposedException) { }
        catch (IOException) { }

        try
        {
            notifications.Cancel();
        }
        catch (ObjectDisposedException) { }
        catch (AggregateException error)
        {
            Logger.Warn(error, "Plugin notification cancellation handler failed");
        }
    }

    private static async ValueTask<Frame> NotifyMediaControlAsync(Request request, HeadlessPlugins plugins)
    {
        PlaybackControl? control;
        try
        {
            control = request.Params.Deserialize(WireJson.Default.PlaybackControl);
        }
        catch (JsonException)
        {
            control = null;
        }
        if (control is null || control.Generation == 0
            || (control.Playing.HasValue ? 1 : 0) + (control.SeekTicks.HasValue ? 1 : 0) + (control.SpeedBits.HasValue ? 1 : 0) != 1)
        {
            return new Failure(request.Id, -32602, "Expected one playback command");
        }
        await plugins.NotifyMediaControlAsync(control).ConfigureAwait(false);
        return new Result(request.Id, JsonSerializer.SerializeToElement(true));
    }

    private static async ValueTask<Frame> NotifyPositionAsync(Request request, HeadlessPlugins plugins, CancellationToken token)
    {
        var parameters = request.Params;
        if (parameters.ValueKind != JsonValueKind.Object
            || !parameters.TryGetProperty("ticks", out var time) || time.ValueKind != JsonValueKind.Number || !time.TryGetInt64(out var ticks)
            || !parameters.TryGetProperty("forceSeek", out var seek) || seek.ValueKind is not (JsonValueKind.True or JsonValueKind.False)
            || !parameters.TryGetProperty("generation", out var source) || source.ValueKind != JsonValueKind.Number || !source.TryGetUInt64(out var generation) || generation == 0)
        {
            return new Failure(request.Id, -32602, "Expected an observed media position and source generation");
        }
        await plugins.NotifyMediaPositionAsync(new MediaPositionChangedMessage(TimeSpan.FromTicks(ticks), seek.GetBoolean()), generation, token).ConfigureAwait(false);
        return new Result(request.Id, JsonSerializer.SerializeToElement(true));
    }

    private static async ValueTask<Frame> NotifyScriptAsync(Request request, HeadlessPlugins plugins, CancellationToken token)
    {
        ScriptObservation? observation;
        try
        {
            observation = request.Params.Deserialize(WireJson.Default.ScriptObservation);
        }
        catch (JsonException)
        {
            return new Failure(request.Id, -32602, "Expected a script assignment");
        }
        if (observation is not { Axis.Length: > 0, Revision: > 0 }
            || !DeviceAxis.TryParse(observation.Axis, out var axis))
        {
            return new Failure(request.Id, -32602, "Expected a configured script axis");
        }
        IScriptResource? script = null;
        if (observation.Script is { } assignment)
        {
            script = new ScriptResource(FromUnits(assignment.Name), FromUnits(assignment.Source));
            if (assignment.Linked)
            {
                script = new LinkedScriptResource(script);
            }
        }
        await plugins.NotifyScriptChangedAsync(new ScriptChangedMessage(axis, script), observation.Generation,
            new ScriptAssignmentToken(observation.Axis, observation.Revision), token).ConfigureAwait(false);
        return new Result(request.Id, JsonSerializer.SerializeToElement(true));
    }

    internal static string? FromUnits(ushort[]? units) => units is null ? null
        : string.Create(units.Length, units, static (characters, text) =>
        {
            for (var index = 0; index < characters.Length; index++)
            {
                characters[index] = (char)text[index];
            }
        });

    private static async ValueTask<Frame> NotifyScriptSearchAsync(Request request, HeadlessPlugins plugins, CancellationToken stopped)
    {
        ScriptSearchObservation? observation;
        try
        {
            observation = request.Params.Deserialize(WireJson.Default.ScriptSearchObservation);
        }
        catch (JsonException)
        {
            return new Failure(request.Id, -32602, "Expected completed script search results");
        }
        if (observation?.Scripts is null)
        {
            return new Failure(request.Id, -32602, "Expected completed script search results");
        }
        var media = new MediaResourceInfo((MediaResourcePathType)observation.PathType,
            FromUnits(observation.ModifiedPath), FromUnits(observation.OriginalPath), FromUnits(observation.Source),
            FromUnits(observation.Name), null);
        var scripts = new Dictionary<DeviceAxis, IScriptResource>();
        foreach (var (name, script) in observation.Scripts)
        {
            if (script is null || !DeviceAxis.TryParse(name, out var axis))
            {
                return new Failure(request.Id, -32602, "Expected a configured script axis");
            }
            var resource = new ScriptResource(FromUnits(script.Name), FromUnits(script.Source));
            scripts.Add(axis, script.Linked ? new LinkedScriptResource(resource) : resource);
        }
        await plugins.NotifyScriptSearchAsync(new PostScriptSearchMessage(media, scripts), observation.Generation, stopped)
            .ConfigureAwait(false);
        return new Result(request.Id, JsonSerializer.SerializeToElement(true));
    }

    private static async ValueTask<Frame> InvokeActionAsync(Request request, HeadlessPlugins plugins)
    {
        if (request.Params.ValueKind != JsonValueKind.Object)
        {
            return new Failure(request.Id, -32602, "Expected a shortcut invocation object");
        }
        ShortcutRequest? invocation;
        try
        {
            invocation = request.Params.Deserialize(WireJson.Default.ShortcutRequest);
        }
        catch (JsonException error)
        {
            return new Failure(request.Id, -32602, error.Message);
        }
        if (invocation is null || string.IsNullOrWhiteSpace(invocation.Name))
        {
            return new Failure(request.Id, -32602, "Expected a shortcut action name");
        }
        try
        {
            var invoked = await plugins.InvokeActionAsync(invocation).ConfigureAwait(false);
            return new Result(request.Id, JsonSerializer.SerializeToElement(invoked));
        }
        catch (Exception error)
        {
            return new Failure(request.Id, -32003, error.GetBaseException().Message);
        }
    }

    private static string? SourcePath(JsonElement parameters) =>
        parameters.ValueKind == JsonValueKind.Object &&
        parameters.TryGetProperty("path", out var element) &&
        element.ValueKind == JsonValueKind.String &&
        element.GetString() is { Length: > 0 } path &&
        string.Equals(Path.GetExtension(path), ".cs", StringComparison.OrdinalIgnoreCase)
            ? path
            : null;

    private static Frame LoadPlugin(Request request, HeadlessPlugins plugins)
    {
        if (SourcePath(request.Params) is not { } path)
        {
            return new Failure(request.Id, -32602, "Expected a C# source path");
        }
        try
        {
            var manifest = plugins.Load(path);
            return new Result(request.Id, JsonSerializer.SerializeToElement(manifest, WireJson.Default.PluginManifest));
        }
        catch (Exception error)
        {
            return new Failure(request.Id, -32002, error.GetBaseException().Message);
        }
    }

    private static Frame PluginStateChange(Request request, Func<bool> execute)
    {
        try
        {
            return new Result(request.Id, JsonSerializer.SerializeToElement(execute()));
        }
        catch (Exception error)
        {
            return new Failure(request.Id, -32003, error.GetBaseException().Message);
        }
    }

    private static Frame InspectPlugin(Request request)
    {
        if (SourcePath(request.Params) is not { } path)
        {
            return new Failure(request.Id, -32602, "Expected a C# source path");
        }

        try
        {
            var manifest = PluginManifest.Read(path);
            return new Result(request.Id, JsonSerializer.SerializeToElement(manifest, WireJson.Default.PluginManifest));
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException or ArgumentException)
        {
            return new Failure(request.Id, -32001, error.Message);
        }
    }

    private static string ReadBootstrap(Stream input)
    {
        var buffer = new byte[1024];
        for (var index = 0; index < buffer.Length; index++)
        {
            var next = input.ReadByte();
            if (next < 0)
            {
                throw new InvalidDataException("Incomplete bootstrap configuration");
            }
            if (next == '\n')
            {
                return new UTF8Encoding(false, true).GetString(buffer, 0, index);
            }
            buffer[index] = (byte)next;
        }
        throw new InvalidDataException("Bootstrap configuration exceeds size limit");
    }
}
