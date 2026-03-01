using System.Net.Sockets;
using System.Text.Json.Serialization;
using MultiFunPlayer.Input;
using MultiFunPlayer.Shortcut;
using NLog;

namespace Rfp.PluginHost;

internal sealed record ShortcutActionInfo(string Name, NumericActionSetting? Setting,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] string? Gesture = null);
internal sealed record NumericActionSetting(string? Label, string? Description, double DefaultValue,
    double Minimum, double Maximum, double Interval, string? Format);

internal sealed class PluginActions
{
    private readonly Lock _gate = new();
    private readonly Dictionary<string, (ShortcutActionInfo Info, Func<double?, IInputGestureData, ValueTask> Invoke)> _actions =
        new(StringComparer.Ordinal);
    private static readonly Logger Logger = LogManager.GetCurrentClassLogger();
    private Action? _changed;
    private bool _closed;

    internal void ObserveChanges(Action? changed)
    {
        lock (_gate)
        {
            _changed = changed;
        }
    }

    internal void Register(string name, Func<ValueTask> action)
    {
        ArgumentNullException.ThrowIfNull(action);
        Register(new ShortcutActionInfo(name, null), (_, _) => action());
    }

    internal void Register<T>(string name, Func<IShortcutSettingBuilder<T>, IShortcutSettingBuilder<T>> settings,
        Func<T, ValueTask> action)
    {
        ArgumentNullException.ThrowIfNull(action);
        var (setting, convert) = Build(settings);
        Register(new ShortcutActionInfo(name, setting), (value, _) => action(convert(value ?? setting.DefaultValue)));
    }

    internal void Register<TGesture>(string name, Func<TGesture, ValueTask> action)
        where TGesture : IInputGestureData
    {
        ArgumentNullException.ThrowIfNull(action);
        Register(new ShortcutActionInfo(name, null, GestureKind<TGesture>()), (_, gesture) =>
            gesture is TGesture argument ? action(argument) : ValueTask.CompletedTask);
    }

    internal void Register<TGesture, T>(string name, Func<IShortcutSettingBuilder<T>, IShortcutSettingBuilder<T>> settings,
        Func<TGesture, T, ValueTask> action) where TGesture : IInputGestureData
    {
        ArgumentNullException.ThrowIfNull(action);
        var (setting, convert) = Build(settings);
        Register(new ShortcutActionInfo(name, setting, GestureKind<TGesture>()), (value, gesture) =>
            gesture is TGesture argument ? action(argument, convert(value ?? setting.DefaultValue)) : ValueTask.CompletedTask);
    }

    private static string GestureKind<TGesture>() where TGesture : IInputGestureData
    {
        var type = typeof(TGesture);
        if (type == typeof(IInputGestureData))
        {
            return "any";
        }
        if (type == typeof(IEmptyInputGestureData))
        {
            return "empty";
        }
        if (type == typeof(IToggleInputGestureData))
        {
            return "toggle";
        }
        return type == typeof(IAxisInputGestureData) ? "axis" : "unsupported";
    }

    private static (NumericActionSetting Setting, Func<double, T> Convert) Build<T>(
        Func<IShortcutSettingBuilder<T>, IShortcutSettingBuilder<T>> settings)
    {
        ArgumentNullException.ThrowIfNull(settings);
        if (settings(new ShortcutSettingBuilder<T>()) is not ShortcutSettingBuilder<T> builder)
        {
            throw new ArgumentException("Expected the supplied shortcut setting builder", nameof(settings));
        }
        return builder.Build();
    }

    private void Register(ShortcutActionInfo info, Func<double?, IInputGestureData, ValueTask> action)
    {
        ArgumentException.ThrowIfNullOrWhiteSpace(info.Name);
        Action? changed;
        lock (_gate)
        {
            if (_closed)
            {
                throw new InvalidOperationException("Plugin shortcut actions have stopped");
            }
            if (!_actions.TryAdd(info.Name, (info, action)))
            {
                throw new InvalidOperationException($"Shortcut action is already registered: {info.Name}");
            }
            changed = _changed;
        }
        PublishChange(changed);
    }

    internal void Unregister(string name)
    {
        Action? changed;
        lock (_gate)
        {
            changed = _actions.Remove(name) ? _changed : null;
        }
        PublishChange(changed);
    }

    private static void PublishChange(Action? changed)
    {
        try
        {
            changed?.Invoke();
        }
        catch (Exception error) when (error is IOException or SocketException or InvalidOperationException or OperationCanceledException)
        {
            Logger.Warn(error, "Cannot announce the updated shortcut actions");
        }
    }

    internal ShortcutActionInfo[] Describe()
    {
        lock (_gate)
        {
            return [.. _actions.Values.Select(action => action.Info)];
        }
    }

    internal async ValueTask<bool> InvokeAsync(string name, double? value, IInputGestureData gesture)
    {
        (ShortcutActionInfo Info, Func<double?, IInputGestureData, ValueTask> Invoke) action;
        lock (_gate)
        {
            if (!_actions.TryGetValue(name, out action))
            {
                return false;
            }
        }
        var compatible = action.Info.Gesture switch
        {
            null => gesture is not IAxisInputGestureData,
            "any" => true,
            "empty" => gesture is IEmptyInputGestureData,
            "toggle" => gesture is IToggleInputGestureData,
            "axis" => gesture is IAxisInputGestureData,
            _ => false
        };
        if (!compatible)
        {
            return false;
        }
        if (value is double number && (action.Info.Setting is not { } setting
            || !double.IsFinite(number) || number < setting.Minimum || number > setting.Maximum))
        {
            throw new ArgumentOutOfRangeException(nameof(value), "Value is outside the shortcut action bounds");
        }
        await action.Invoke(value, gesture).ConfigureAwait(false);
        return true;
    }

    internal void Clear()
    {
        lock (_gate)
        {
            _closed = true;
            _changed = null;
            _actions.Clear();
        }
    }
}
