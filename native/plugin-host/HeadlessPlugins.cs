using System.ComponentModel;
using System.Reflection;
using System.Text.Json;
using System.Windows;
using System.Runtime.Loader;
using MultiFunPlayer.Common;
using MultiFunPlayer.Plugin;
using Newtonsoft.Json.Linq;
using NLog;

namespace Rfp.PluginHost;

// Owns one source plugin per helper process.
internal sealed class HeadlessPlugins(ApplicationCalls? application, bool axisAccess, bool viewAccess) : IDisposable
{
    private static readonly Logger Logger = LogManager.GetCurrentClassLogger();
    private Session? _active;
    private bool _initializedAxes;

    internal PluginManifest Load(string path)
    {
        if (_active is not null)
        {
            throw new InvalidOperationException("Stop the active plugin before loading another");
        }

        path = Path.GetFullPath(path);
        var bytes = File.ReadAllBytes(path);
        var source = PluginCompiler.Parse(path, bytes);
        var manifest = PluginManifest.Read(path, bytes, source)
            ?? throw new InvalidDataException("Expected a plugin manifest or a legacy PluginBase class");
        var settingsPath = Path.ChangeExtension(path, ".config.json");
        if (axisAccess && !_initializedAxes && application is not null)
        {
            DeviceAxis.Initialize(application.Axes());
            _initializedAxes = true;
        }
        var dispatcher = Application.Current.Dispatcher;
        var (instance, context) = dispatcher.Invoke(() => PluginCompiler.Compile(source, manifest));
        ManagedPluginView? view = null;
        ProgrammaticPluginView? controls = null;
        try
        {
            dispatcher.Invoke(() =>
            {
                var root = instance.CreateView();
                if (root is not null)
                {
                    if (root is not PluginViewBase pluginView)
                    {
                        throw new InvalidDataException("Plugin view must extend PluginViewBase");
                    }
                    if (application is null || !viewAccess)
                    {
                        throw new NotSupportedException("Programmatic views require the GPUI plugin view bridge");
                    }
                    pluginView.DataContext = instance;
                    controls = new ProgrammaticPluginView(pluginView, application);
                }
                else if (manifest.ViewPath is { } viewPath)
                {
                    if (application is null || !viewAccess)
                    {
                        throw new NotSupportedException("Companion XAML requires the GPUI plugin view bridge");
                    }
                    view = new ManagedPluginView(instance, application, PluginViewMarkup.Load(viewPath));
                }
                instance.Start(ReadSettings(settingsPath), application);
                controls?.Start();
                view?.Start();
            });
            var loadedManifest = manifest with
            {
                Name = manifest.Name ?? instance.GetType().GetCustomAttribute<DisplayNameAttribute>()?.DisplayName,
            };
            _active = new Session(instance, context, settingsPath, view, controls);
            return loadedManifest;
        }
        catch
        {
            dispatcher.Invoke(() => { controls?.Dispose(); view?.Dispose(); });
            try
            {
                instance.DisposeWorkers();
            }
            catch (Exception error)
            {
                Logger.Error(error, "Plugin cleanup failed after a startup error");
            }
            finally
            {
                context.Unload();
            }
            throw;
        }
    }

    internal bool SetActive(bool active)
    {
        var session = _active ?? throw new InvalidOperationException("No plugin is running");
        return Application.Current.Dispatcher.Invoke(() => session.Instance.SetActive(active));
    }

    internal bool HandlesMediaControls => _active?.Instance.HandlesMediaControls == true;

    internal ValueTask NotifyMediaControlAsync(PlaybackControl control) =>
        _active is { } session && application is not null
            ? application.WithSourceAsync(control.Generation, () =>
            {
                session.Instance.NotifyMediaControl(control);
                return ValueTask.CompletedTask;
            })
            : ValueTask.CompletedTask;

    internal bool HandlesMediaPosition => _active?.Instance.HandlesMediaPosition == true;
    internal bool HandlesScriptChanges => _active?.Instance.HandlesScriptChanges == true;
    internal bool HandlesScriptSearch => _active?.Instance.HandlesScriptSearch == true;

    internal ViewMarkup? DescribeView() => _active?.Controls?.Markup ?? _active?.View?.Markup;

    internal bool InvokeViewAction(string action) => Application.Current.Dispatcher.Invoke(() =>
        _active?.Controls?.Invoke(action) ?? _active?.View?.Invoke(action) ?? false);

    internal bool ToggleViewCheckBox(string name, bool threeState) => Application.Current.Dispatcher.Invoke(() =>
        _active?.Controls?.ToggleCheckBox(name) ?? _active?.View?.ToggleCheckBox(name, threeState) ?? false);

    internal bool SetViewValue(string binding, JsonElement value) => Application.Current.Dispatcher.Invoke(() =>
        _active?.Controls?.SetValue(binding, value) ?? _active?.View?.SetValue(binding, value) ?? false);

    internal bool WatchShortcutActions()
    {
        if (_active is not { } session || application is null)
        {
            return false;
        }
        session.Instance.Actions.ObserveChanges(application.ShortcutActionsChanged);
        return true;
    }

    internal ShortcutActionInfo[] DescribeActions() => _active?.Instance.Actions.Describe() ?? [];

    internal ValueTask<bool> InvokeActionAsync(ShortcutRequest request) =>
        _active is { } session
            ? session.Instance.Actions.InvokeAsync(request.Name, request.Value,
                request.Gesture?.ToGestureData() ?? MultiFunPlayer.Input.EmptyInputGestureData.Default)
            : ValueTask.FromResult(false);

    internal async ValueTask NotifyMediaPositionAsync(MediaPositionChangedMessage message, ulong generation, CancellationToken stopped)
    {
        if (_active is { } session && application is not null)
        {
            await application.WithSourceAsync(generation, () => session.Instance.NotifyMediaPositionAsync(message, stopped))
                .ConfigureAwait(false);
        }
    }

    internal async ValueTask NotifyScriptChangedAsync(ScriptChangedMessage message, ulong? generation,
        ScriptAssignmentToken assignment, CancellationToken stopped)
    {
        if (_active is { } session && application is not null)
        {
            await application.WithScriptAsync(generation, assignment,
                () => session.Instance.NotifyScriptChangedAsync(message, stopped), stopped)
                .ConfigureAwait(false);
        }
    }

    internal async ValueTask NotifyScriptSearchAsync(PostScriptSearchMessage message, ulong? generation, CancellationToken stopped)
    {
        if (_active is { } session && application is not null)
        {
            await application.WithSourceAsync(generation, () => session.Instance.NotifyScriptSearchAsync(message, stopped))
                .ConfigureAwait(false);
        }
    }

    internal bool Stop()
    {
        if (_active is not { } session)
        {
            return false;
        }
        _active = null;
        session.Instance.Actions.ObserveChanges(null);
        try
        {
            try
            {
                Application.Current.Dispatcher.Invoke(() => session.Instance.SetActive(false));
            }
            finally
            {
                Application.Current.Dispatcher.Invoke(session.Instance.Close);
                var settings = ReadSettings(session.SettingsPath, out var readable);
                Application.Current.Dispatcher.Invoke(() =>
                    session.Instance.TryHandleSettings(settings, SettingsAction.Saving));
                // An unreadable file is kept unless the plugin saved values.
                if (settings.HasValues || (readable && File.Exists(session.SettingsPath)))
                {
                    SaveSettings(session.SettingsPath, settings);
                }
            }
        }
        finally
        {
            try
            {
                session.Instance.DisposeWorkers();
            }
            finally
            {
                Application.Current.Dispatcher.Invoke(() => { session.Controls?.Dispose(); session.View?.Dispose(); });
                session.Context.Unload();
            }
        }
        return true;
    }

    public void Dispose()
    {
        Stop();
    }

    private static JObject ReadSettings(string path) => ReadSettings(path, out _);

    // Like the original SettingsHelper.ReadOrEmpty, an empty or damaged file
    // starts the plugin with empty settings.
    private static JObject ReadSettings(string path, out bool readable)
    {
        readable = true;
        if (!File.Exists(path))
        {
            return [];
        }
        try
        {
            return JObject.Parse(File.ReadAllText(path));
        }
        catch (FileNotFoundException)
        {
            return [];
        }
        catch (Exception error)
        {
            Logger.Error(error, "Failed to read plugin settings from \"{0}\"", path);
            readable = false;
            return [];
        }
    }

    private static void SaveSettings(string path, JObject settings)
    {
        var temporary = Path.Join(Path.GetDirectoryName(path), $".{Guid.NewGuid():N}.tmp");
        var options = new FileStreamOptions { Mode = FileMode.CreateNew, Access = FileAccess.Write };
        if (!OperatingSystem.IsWindows())
        {
            options.UnixCreateMode = UnixFileMode.UserRead | UnixFileMode.UserWrite;
        }
        var created = false;
        try
        {
            using (var stream = new FileStream(temporary, options))
            using (var output = new StreamWriter(stream))
            {
                created = true;
                output.Write(settings.ToString());
                output.Flush();
                stream.Flush(flushToDisk: true);
            }
            File.Move(temporary, path, overwrite: true);
        }
        finally
        {
            if (created)
            {
                File.Delete(temporary);
            }
        }
    }

    private sealed record Session(PluginBase Instance, AssemblyLoadContext Context, string SettingsPath,
        ManagedPluginView? View, ProgrammaticPluginView? Controls);
}
