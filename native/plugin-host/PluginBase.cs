using System.ComponentModel;
using System.Diagnostics.CodeAnalysis;
using System.Reflection;
using System.Runtime.CompilerServices;
using Rfp.PluginHost;
using MultiFunPlayer.Common;
using MultiFunPlayer.Input;
using MultiFunPlayer.Shortcut;
using Newtonsoft.Json;
using Newtonsoft.Json.Linq;
using Newtonsoft.Json.Serialization;
using NLog;

#pragma warning disable IDE0130 // Existing plugin sources bind these namespaces.
namespace MultiFunPlayer.Plugin;

/// <summary>Managed lifecycle and settings contract for headless source plugins.</summary>
[JsonObject(MemberSerialization.OptIn)]
[SuppressMessage("Design", "CA1001:Types that own disposable fields should be disposable",
    Justification = "The helper owns the lifecycle and always joins workers through DisposeWorkers.")]
public abstract class PluginBase : INotifyPropertyChanged
{
    private static readonly Logger Logger = LogManager.GetCurrentClassLogger();
    private readonly Lock _gate = new();
    private readonly CancellationTokenSource _cancellation = new();
    private readonly HashSet<Task> _tasks = [];
    private readonly HashSet<Thread> _threads = [];
    private Task? _applicationActions = Task.CompletedTask;
    internal PluginActions Actions { get; } = new();
    private ApplicationCalls? _application;
    private CancellationTokenSource? _notificationLifetime;
    private volatile bool _stopping;
    private bool _active;
    private bool _activatedBefore;

    /// <summary>Initializes a plugin instance.</summary>
    protected PluginBase() => CancellationToken = _cancellation.Token;

    /// <summary>Signals shutdown to plugin work.</summary>
    protected CancellationToken CancellationToken { get; }

    /// <summary>Indicates that worker cancellation and disposal have begun.</summary>
    protected bool IsDisposing => _stopping;

    /// <summary>Raised when a property bound to a plugin view changes.</summary>
    public event PropertyChangedEventHandler? PropertyChanged;

    /// <summary>Assigns a changed property and notifies its view bindings.</summary>
    protected bool SetAndNotify<T>(ref T field, T value, [CallerMemberName] string propertyName = "")
    {
        if (EqualityComparer<T>.Default.Equals(field, value))
        {
            return false;
        }
        field = value;
        PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(propertyName));
        return true;
    }

    private ApplicationCalls ApplicationService => _application
        ?? throw new InvalidOperationException("Application media service is unavailable");

    /// <summary>Registers a shortcut action with no editable arguments.</summary>
    protected void RegisterAction(string actionName, Func<ValueTask> action) => Actions.Register(actionName, action);

    /// <summary>Registers a synchronous shortcut action with no editable arguments.</summary>
    protected void RegisterAction(string actionName, Action action)
    {
        ArgumentNullException.ThrowIfNull(action);
        RegisterAction(actionName, () =>
        {
            action();
            return ValueTask.CompletedTask;
        });
    }

    /// <summary>Registers a shortcut action with one user-editable argument.</summary>
    protected void RegisterAction<T>(string actionName,
        Func<IShortcutSettingBuilder<T>, IShortcutSettingBuilder<T>> settings0, Func<T, ValueTask> action) =>
        Actions.Register(actionName, settings0, action);

    /// <summary>Registers a synchronous shortcut action with one user-editable argument.</summary>
    protected void RegisterAction<T>(string actionName,
        Func<IShortcutSettingBuilder<T>, IShortcutSettingBuilder<T>> settings0, Action<T> action)
    {
        ArgumentNullException.ThrowIfNull(action);
        RegisterAction(actionName, settings0, value =>
        {
            action(value);
            return ValueTask.CompletedTask;
        });
    }

    /// <summary>Registers an asynchronous shortcut action that receives gesture data.</summary>
    protected void RegisterAction<TGesture>(string actionName, Func<TGesture, ValueTask> action)
        where TGesture : IInputGestureData => Actions.Register(actionName, action);

    /// <summary>Registers a synchronous shortcut action that receives gesture data.</summary>
    protected void RegisterAction<TGesture>(string actionName, Action<TGesture> action)
        where TGesture : IInputGestureData
    {
        ArgumentNullException.ThrowIfNull(action);
        RegisterAction<TGesture>(actionName, gesture =>
        {
            action(gesture);
            return ValueTask.CompletedTask;
        });
    }

    /// <summary>Registers an asynchronous gesture action with one editable argument.</summary>
    protected void RegisterAction<TGesture, T>(string actionName,
        Func<IShortcutSettingBuilder<T>, IShortcutSettingBuilder<T>> settings, Func<TGesture, T, ValueTask> action)
        where TGesture : IInputGestureData => Actions.Register(actionName, settings, action);

    /// <summary>Registers a synchronous gesture action with one editable argument.</summary>
    protected void RegisterAction<TGesture, T>(string actionName,
        Func<IShortcutSettingBuilder<T>, IShortcutSettingBuilder<T>> settings, Action<TGesture, T> action)
        where TGesture : IInputGestureData
    {
        ArgumentNullException.ThrowIfNull(action);
        RegisterAction<TGesture, T>(actionName, settings, (gesture, value) =>
        {
            action(gesture, value);
            return ValueTask.CompletedTask;
        });
    }

    /// <summary>Removes a registered action and its managed delegate.</summary>
    protected void UnregisterAction(string actionName) => Actions.Unregister(actionName);

    /// <summary>Reads a strongly typed property from the playback owner.</summary>
    protected T ReadProperty<T>(string propertyName)
    {
        if (propertyName == "Media::PlayPause" && typeof(T) == typeof(bool))
        {
            return (T)(object)(ApplicationService.ReadMediaProperty(propertyName) != 0);
        }
        if (typeof(T) == typeof(double) && propertyName is
            "Media::Position" or "Media::Duration" or "Media::Speed" or "Media::ScriptOffset")
        {
            return (T)(object)BitConverter.UInt64BitsToDouble(ApplicationService.ReadMediaProperty(propertyName));
        }
        throw new InvalidOperationException($"Unsupported application property: {propertyName}");
    }

    /// <summary>Invokes a typed media action on the playback owner.</summary>
    protected void InvokeAction<T>(string actionName, T argument, bool invokeDirectly = false)
        => InvokeActionAsync(actionName, argument, invokeDirectly).AsTask().GetAwaiter().GetResult();

    /// <summary>Invokes a typed media action and waits for the playback owner to apply it.</summary>
    protected ValueTask InvokeActionAsync<T>(string actionName, T argument, bool invokeDirectly = false)
    {
        if (actionName != "Media::ScriptOffset::Set")
        {
            throw new InvalidOperationException($"Unsupported application action: {actionName}");
        }
        if (typeof(T) != typeof(double) || argument is not double value)
        {
            return ValueTask.CompletedTask;
        }
        var application = ApplicationService;
        return QueueApplicationAction(() => application.UpdateMedia("media.set-script-offset",
            BitConverter.DoubleToUInt64Bits(value)), invokeDirectly) is { } pending
            ? new ValueTask(pending)
            : ValueTask.CompletedTask;
    }

    /// <summary>Reads a property of a configured device axis.</summary>
    protected TOut ReadProperty<T0, TOut>(string propertyName, T0 argument)
    {
        if (propertyName == "Axis::Value" && argument is DeviceAxis axis && typeof(TOut) == typeof(double))
        {
            return (TOut)(object)ApplicationService.AxisValue(axis);
        }
        throw new InvalidOperationException($"Unsupported application property: {propertyName}");
    }

    /// <summary>Invokes an application action with three arguments.</summary>
    protected void InvokeAction<T0, T1, T2>(string actionName, T0 arg0, T1 arg1, T2 arg2, bool invokeDirectly = false)
        => InvokeAxisTransition(actionName, arg0, arg1, arg2, invokeDirectly)?.GetAwaiter().GetResult();

    /// <summary>Queues a timed axis transition and awaits acknowledgement from the motion owner.</summary>
    protected ValueTask InvokeActionAsync<T0, T1, T2>(string actionName, T0 arg0, T1 arg1, T2 arg2, bool invokeDirectly = false)
        => InvokeAxisTransition(actionName, arg0, arg1, arg2, invokeDirectly) is { } pending
            ? new ValueTask(pending)
            : ValueTask.CompletedTask;

    private Task? InvokeAxisTransition<T0, T1, T2>(string actionName, T0 arg0, T1 arg1, T2 arg2, bool invokeDirectly)
    {
        if (actionName != "Axis::Value::Set")
        {
            throw new InvalidOperationException($"Unsupported application action: {actionName}");
        }
        if (typeof(T0) != typeof(DeviceAxis) || typeof(T1) != typeof(double) || typeof(T2) != typeof(double)
            || arg0 is not DeviceAxis axis || arg1 is not double target || arg2 is not double duration)
        {
            return null;
        }
        var application = ApplicationService;
        return QueueApplicationAction(() => application.SetAxis(axis, target, duration), invokeDirectly);
    }

    private Task? QueueApplicationAction(Action apply, bool invokeDirectly)
    {
        if (invokeDirectly)
        {
            apply();
            return null;
        }
        lock (_gate)
        {
            if (_applicationActions is null)
            {
                return null;
            }
            _applicationActions = _applicationActions.ContinueWith(previous =>
            {
                if (previous.IsFaulted)
                {
                    Logger.Warn(previous.Exception, "An earlier plugin application action failed");
                }
                apply();
            }, CancellationToken.None, TaskContinuationOptions.None, TaskScheduler.Default);
            return _applicationActions;
        }
    }

    private void JoinApplicationActions()
    {
        Task? pending;
        lock (_gate)
        {
            pending = _applicationActions;
            _applicationActions = null;
        }
        try
        {
            pending?.GetAwaiter().GetResult();
        }
        catch (Exception error)
        {
            Logger.Warn(error, "Applying a plugin application action failed");
        }
    }

    /// <summary>Invokes a typed script adjustment through the native playback owner.</summary>
    protected ValueTask InvokeActionAsync<T0, T1>(string actionName, T0 arg0, T1 arg1, bool invokeDirectly = false)
    {
        if (arg0 is not DeviceAxis axis || arg1 is not double value)
        {
            throw new ArgumentException("Expected a device axis and numeric script adjustment");
        }
        var method = actionName switch
        {
            "Axis::ScriptScale::Set" => "axis.script-scale",
            "Axis::ScriptOffset::Set" => "axis.script-offset",
            _ => throw new InvalidOperationException($"Unsupported application action: {actionName}"),
        };
        return ApplicationService.SetScriptParameterAsync(method, axis, value, invokeDirectly);
    }

    /// <summary>Updates the application's playback clock without commanding a media source.</summary>
    protected void PublishMessage(MediaPlayingChangedMessage message) =>
        ApplicationService.SetMediaPlaying(message.IsPlaying);

    /// <summary>Updates the application's playback clock duration.</summary>
    protected void PublishMessage(MediaDurationChangedMessage message) =>
        ApplicationService.UpdateMedia("media.observed-duration", message.Duration.Ticks);

    /// <summary>Updates the application's playback clock position.</summary>
    protected void PublishMessage(MediaPositionChangedMessage message) =>
        ApplicationService.SetMediaPosition(message);

    /// <summary>Updates the application's playback clock speed.</summary>
    protected void PublishMessage(MediaSpeedChangedMessage message) =>
        ApplicationService.UpdateMedia("media.observed-speed", BitConverter.DoubleToUInt64Bits(message.Speed));

    /// <summary>Receives an application play or pause command.</summary>
    protected virtual void HandleMessage(MediaPlayPauseMessage message) { }

    /// <summary>Receives an application seek command.</summary>
    protected virtual void HandleMessage(MediaSeekMessage message) { }

    /// <summary>Receives an application playback speed command.</summary>
    protected virtual void HandleMessage(MediaChangeSpeedMessage message) { }

    /// <summary>Send a path change to the application's active media source.</summary>
    protected void PublishMessage(MediaChangePathMessage message)
    {
        ArgumentNullException.ThrowIfNull(message);
        ApplicationService.ChangePath(message.Path);
    }

    /// <summary>Send play or pause to the application's active media source.</summary>
    protected void PublishMessage(MediaPlayPauseMessage message)
    {
        ArgumentNullException.ThrowIfNull(message);
        ApplicationService.Play(message.ShouldBePlaying);
    }

    /// <summary>Send a seek to the application's active media source.</summary>
    protected void PublishMessage(MediaSeekMessage message)
    {
        ArgumentNullException.ThrowIfNull(message);
        ApplicationService.Seek(message.Position);
    }

    /// <summary>Send a speed change to the application's active media source.</summary>
    protected void PublishMessage(MediaChangeSpeedMessage message)
    {
        ArgumentNullException.ThrowIfNull(message);
        ApplicationService.Speed(message.Speed);
    }

    /// <summary>Assign or clear scripts through the application's playback owner.</summary>
    protected void PublishMessage(ChangeScriptMessage message)
    {
        ArgumentNullException.ThrowIfNull(message);
        ApplicationService.AssignScripts(message.Scripts);
    }

    /// <summary>Observe which scripts the repository found for the media resource.</summary>
    protected virtual void HandleMessage(PostScriptSearchMessage message)
    {
    }

    /// <summary>Observe the completed search after the synchronous handler.</summary>
    protected virtual ValueTask HandleMessageAsync(PostScriptSearchMessage message, CancellationToken cancellationToken) => ValueTask.CompletedTask;

    /// <summary>Handle an observed position on the active media source.</summary>
    protected virtual void HandleMessage(MediaPositionChangedMessage message)
    {
    }

    /// <summary>Handle an observed position asynchronously after the synchronous handler.</summary>
    protected virtual ValueTask HandleMessageAsync(MediaPositionChangedMessage message, CancellationToken cancellationToken) => ValueTask.CompletedTask;

    /// <summary>Handle an assigned, linked or cleared script.</summary>
    protected virtual void HandleMessage(ScriptChangedMessage message)
    {
    }

    /// <summary>Handle an assigned script after the synchronous observer.</summary>
    protected virtual ValueTask HandleMessageAsync(ScriptChangedMessage message, CancellationToken cancellationToken) => ValueTask.CompletedTask;

    internal bool HandlesMediaControls => Overrides(nameof(HandleMessage), [typeof(MediaPlayPauseMessage)])
        || Overrides(nameof(HandleMessage), [typeof(MediaSeekMessage)])
        || Overrides(nameof(HandleMessage), [typeof(MediaChangeSpeedMessage)]);

    internal void NotifyMediaControl(PlaybackControl control)
    {
        try
        {
            switch (control)
            {
                case { Playing: { } playing }:
                    HandleMessage(new MediaPlayPauseMessage(playing));
                    break;
                case { SeekTicks: { } ticks }:
                    HandleMessage(new MediaSeekMessage(TimeSpan.FromTicks(ticks)));
                    break;
                case { SpeedBits: { } speed }:
                    HandleMessage(new MediaChangeSpeedMessage(BitConverter.UInt64BitsToDouble(speed)));
                    break;
            }
        }
        catch (Exception error)
        {
            Logger.Warn(error, "Plugin media control handler failed");
        }
    }

    internal bool HandlesMediaPosition => Overrides(nameof(HandleMessage), [typeof(MediaPositionChangedMessage)])
        || Overrides(nameof(HandleMessageAsync), [typeof(MediaPositionChangedMessage), typeof(CancellationToken)]);

    internal bool HandlesScriptChanges => Overrides(nameof(HandleMessage), [typeof(ScriptChangedMessage)])
        || Overrides(nameof(HandleMessageAsync), [typeof(ScriptChangedMessage), typeof(CancellationToken)]);

    internal bool HandlesScriptSearch => Overrides(nameof(HandleMessage), [typeof(PostScriptSearchMessage)])
        || Overrides(nameof(HandleMessageAsync), [typeof(PostScriptSearchMessage), typeof(CancellationToken)]);

    internal async ValueTask NotifyScriptSearchAsync(PostScriptSearchMessage message, CancellationToken stopped)
    {
        if (stopped.IsCancellationRequested || IsDisposing)
        {
            return;
        }
        _notificationLifetime ??= CancellationTokenSource.CreateLinkedTokenSource(CancellationToken, stopped);
        var token = _notificationLifetime.Token;
        try
        {
            HandleMessage(message);
        }
        catch (Exception error)
        {
            Logger.Warn(error, "Plugin script search handler failed");
        }
        if (token.IsCancellationRequested)
        {
            return;
        }
        try
        {
            await HandleMessageAsync(message, token).ConfigureAwait(false);
        }
        catch (OperationCanceledException) when (token.IsCancellationRequested) { }
        catch (Exception error)
        {
            Logger.Warn(error, "Async plugin script search handler failed");
        }
    }

    private bool Overrides(string method, Type[] arguments) =>
        GetType().GetMethod(method, BindingFlags.Instance | BindingFlags.NonPublic, binder: null, arguments, modifiers: null)
            is { } implementation
        && implementation.DeclaringType != typeof(PluginBase)
        && implementation.GetBaseDefinition().DeclaringType == typeof(PluginBase);

    internal async ValueTask NotifyMediaPositionAsync(MediaPositionChangedMessage message, CancellationToken stopped)
    {
        if (stopped.IsCancellationRequested || IsDisposing)
        {
            return;
        }
        _notificationLifetime ??= CancellationTokenSource.CreateLinkedTokenSource(CancellationToken, stopped);
        var token = _notificationLifetime.Token;
        try
        {
            HandleMessage(message);
        }
        catch (Exception error)
        {
            Logger.Warn(error, "Plugin media position handler failed");
        }
        try
        {
            await HandleMessageAsync(message, token).ConfigureAwait(false);
        }
        catch (OperationCanceledException) when (token.IsCancellationRequested) { }
        catch (Exception error)
        {
            Logger.Warn(error, "Async plugin media position handler failed");
        }
    }

    internal async ValueTask NotifyScriptChangedAsync(ScriptChangedMessage message, CancellationToken stopped)
    {
        if (stopped.IsCancellationRequested || IsDisposing)
        {
            return;
        }
        _notificationLifetime ??= CancellationTokenSource.CreateLinkedTokenSource(CancellationToken, stopped);
        var token = _notificationLifetime.Token;
        try
        {
            HandleMessage(message);
        }
        catch (Exception error)
        {
            Logger.Warn(error, "Plugin script change handler failed");
        }
        try
        {
            await HandleMessageAsync(message, token).ConfigureAwait(false);
        }
        catch (OperationCanceledException) when (token.IsCancellationRequested) { }
        catch (Exception error)
        {
            Logger.Warn(error, "Async plugin script change handler failed");
        }
    }

    /// <summary>Called before loading settings.</summary>
    protected virtual void OnInitialize()
    {
    }

    /// <summary>Called after loading settings.</summary>
    protected virtual void OnLaunch()
    {
    }

    /// <summary>Called the first time this plugin is activated.</summary>
    protected virtual void OnInitialActivate()
    {
    }

    /// <summary>Called whenever this plugin becomes active.</summary>
    protected virtual void OnActivate()
    {
    }

    /// <summary>Called whenever the active plugin becomes inactive.</summary>
    protected virtual void OnDeactivate()
    {
    }

    /// <summary>Called before saving settings.</summary>
    protected virtual void OnClose()
    {
    }

    /// <summary>Called after the tracked workers have returned.</summary>
    protected virtual void OnDispose()
    {
    }

    /// <summary>Runs tracked work on the thread pool.</summary>
    protected void StartTask(Func<CancellationToken, Task> action)
    {
        ArgumentNullException.ThrowIfNull(action);
        lock (_gate)
        {
            if (!_stopping)
            {
                var task = Task.Run(async () =>
                {
                    try
                    {
                        await action(CancellationToken).ConfigureAwait(false);
                    }
                    catch (OperationCanceledException) when (CancellationToken.IsCancellationRequested)
                    {
                    }
                    catch (Exception error)
                    {
                        Logger.Error(error, "Plugin task failed");
                    }
                });
                _tasks.Add(task);
                _ = task.ContinueWith(completed =>
                {
                    lock (_gate)
                    {
                        _tasks.Remove(completed);
                    }
                }, CancellationToken.None, TaskContinuationOptions.ExecuteSynchronously, TaskScheduler.Default);
            }
        }
    }

    /// <summary>Starts a dedicated tracked worker.</summary>
    protected void StartThread(Action<CancellationToken> action)
    {
        ArgumentNullException.ThrowIfNull(action);
        lock (_gate)
        {
            if (!_stopping)
            {
                var thread = new Thread(() =>
                {
                    try
                    {
                        action(CancellationToken);
                    }
                    catch (OperationCanceledException) when (CancellationToken.IsCancellationRequested)
                    {
                    }
                    catch (Exception error)
                    {
                        Logger.Error(error, "Plugin thread failed");
                    }
                    finally
                    {
                        ThreadPool.QueueUserWorkItem(completed =>
                        {
                            completed.Join();
                            lock (_gate)
                            {
                                _threads.Remove(completed);
                            }
                        }, Thread.CurrentThread, preferLocal: false);
                    }
                })
                { IsBackground = true };
                thread.Start();
                _threads.Add(thread);
            }
        }
    }

    /// <summary>Loads or saves properties marked with <see cref="JsonPropertyAttribute"/>.</summary>
    public virtual void HandleSettings(JObject settings, SettingsAction action)
    {
        ArgumentNullException.ThrowIfNull(settings);
        // A fresh resolver owns the metadata cache for this operation. A
        // global resolver would retain types from the collectible context.
        var serializer = JsonSerializer.Create(new JsonSerializerSettings { ContractResolver = new DefaultContractResolver() });
        if (action == SettingsAction.Loading)
        {
            using var reader = settings.CreateReader();
            serializer.Populate(reader, this);
        }
        else
        {
            settings.Merge(JObject.FromObject(this, serializer), new JsonMergeSettings
            {
                MergeArrayHandling = MergeArrayHandling.Replace,
                MergeNullValueHandling = MergeNullValueHandling.Merge,
            });
        }
    }

    /// <summary>Creates a managed view before plugin initialization.</summary>
    public virtual System.Windows.UIElement? CreateView() => null;

    internal void Start(JObject settings, ApplicationCalls? application)
    {
        _application = application;
        OnInitialize();
        TryHandleSettings(settings, SettingsAction.Loading);
        OnLaunch();
    }

    /// <summary>Runs <see cref="HandleSettings"/> like the original container: a failure is logged and the plugin keeps running.</summary>
    internal bool TryHandleSettings(JObject settings, SettingsAction action)
    {
        try
        {
            HandleSettings(settings, action);
            return true;
        }
        catch (Exception error)
        {
            Logger.Warn(error, "Plugin settings failed with exception [Action: {0}]", action);
            return false;
        }
    }

    internal bool SetActive(bool active)
    {
        if (_active == active)
        {
            return false;
        }

        if (!active)
        {
            OnDeactivate();
        }
        else
        {
            if (!_activatedBefore)
            {
                OnInitialActivate();
                _activatedBefore = true;
            }
            OnActivate();
        }
        _active = active;
        return true;
    }

    internal void Close() => OnClose();

    internal void DisposeWorkers()
    {
        Task[] tasks;
        Thread[] threads;
        lock (_gate)
        {
            if (_stopping)
            {
                return;
            }

            _stopping = true;
            tasks = [.. _tasks];
            threads = [.. _threads.Where(static thread => thread.IsAlive)];
            _tasks.Clear();
            _threads.Clear();
        }

        try
        {
            _cancellation.Cancel();
        }
        finally
        {
            Actions.Clear();
            try
            {
                try
                {
                    Task.WhenAll(tasks).GetAwaiter().GetResult();
                }
                finally
                {
                    foreach (var thread in threads)
                    {
                        thread.Join();
                    }
                }
            }
            finally
            {
                _notificationLifetime?.Dispose();
                _cancellation.Dispose();
                try
                {
                    System.Windows.Application.Current.Dispatcher.Invoke(OnDispose);
                }
                finally
                {
                    JoinApplicationActions();
                }
            }
        }
    }
}
