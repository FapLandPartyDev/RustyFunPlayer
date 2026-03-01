using System.Collections;
using System.ComponentModel;
using System.Text.Json;
using System.Reflection;
using MultiFunPlayer.Plugin;
using NLog;

namespace Rfp.PluginHost;

internal sealed class ManagedPluginView : IDisposable
{
    private static readonly Logger Logger = LogManager.GetCurrentClassLogger();
    private readonly PluginBase _plugin;
    private readonly ApplicationCalls _application;
    private readonly Dictionary<string, PropertyInfo> _properties = new(StringComparer.Ordinal);
    private readonly HashSet<(string Binding, bool ThreeState)> _checkboxes = [];
    private readonly Dictionary<string, (PropertyInfo Items, PropertyInfo Selected)> _selections = new(StringComparer.Ordinal);
    private readonly Dictionary<string, MethodInfo> _actions = new(StringComparer.Ordinal);
    private readonly Lock _gate = new();
    private bool _disposed;

    internal ManagedPluginView(PluginBase plugin, ApplicationCalls application, ViewMarkup markup)
    {
        _plugin = plugin;
        _application = application;
        AddProperty(markup.Status);
        Markup = markup with
        {
            Toolbar = [.. markup.Toolbar.Select(BindElement)],
            Content = [.. markup.Content.Select(BindElement)],
        };
    }

    internal ViewMarkup Markup { get; }

    internal void Start()
    {
        lock (_gate)
        {
            _plugin.PropertyChanged += PropertyChanged;
            Publish(null);
        }
    }

    internal bool Invoke(string action)
    {
        if (!_actions.TryGetValue(action, out var method))
        {
            return false;
        }
        if (method.Invoke(_plugin, null) is Task task)
        {
            _ = ObserveActionAsync(task);
        }
        return true;
    }

    internal bool ToggleCheckBox(string name, bool threeState)
    {
        if (!_checkboxes.Contains((name, threeState)))
        {
            return false;
        }
        var property = _properties[name];
        var current = (bool?)property.GetValue(_plugin);
        bool? next = current switch
        {
            false => true,
            true when threeState => null,
            _ => false,
        };
        property.SetValue(_plugin, next);
        lock (_gate)
        {
            if (!_disposed)
            {
                Publish(name);
            }
        }
        return true;
    }

    private static async Task ObserveActionAsync(Task action)
    {
        try
        {
            await action.ConfigureAwait(false);
        }
        catch (Exception error)
        {
            Logger.Error(error, "Plugin view action failed");
        }
    }

    internal bool SetValue(string binding, JsonElement value)
    {
        if (!_selections.TryGetValue(binding, out var selection) || !value.TryGetInt32(out var index))
        {
            return false;
        }
        var items = Items(selection.Items);
        if (index < 0 || index >= items.Length)
        {
            return false;
        }
        selection.Selected.SetValue(_plugin, items[index]);
        lock (_gate)
        {
            if (!_disposed)
            {
                Publish(selection.Selected.Name);
            }
        }
        return true;
    }

    private ViewElement BindElement(ViewElement element)
    {
        AddProperty(element.Binding);
        AddProperty(element.VisibilityBinding);
        if (element is { Kind: "select", Binding: { } selected, ItemsBinding: { } items })
        {
            AddProperty(items);
            var selectedProperty = _properties[selected];
            if (selectedProperty.SetMethod?.IsPublic != true || !typeof(IEnumerable).IsAssignableFrom(_properties[items].PropertyType))
            {
                throw new InvalidDataException($"Plugin combo box requires a writable selection and enumerable items: {selected}");
            }
            var id = $"select:{_selections.Count}";
            _selections.Add(id, (_properties[items], selectedProperty));
            return element with { Binding = id, ItemsBinding = null };
        }
        if (element.Kind == "checkbox" && element.Binding is { } name)
        {
            var property = _properties[name];
            if (property.SetMethod?.IsPublic != true
                || (property.PropertyType != typeof(bool) && property.PropertyType != typeof(bool?)))
            {
                throw new InvalidDataException($"Plugin checkbox binding requires a writable Boolean: {name}");
            }
            if (element.ThreeState && property.PropertyType != typeof(bool?))
            {
                throw new InvalidDataException($"Three-state plugin checkbox requires a nullable Boolean: {name}");
            }
            _checkboxes.Add((name, element.ThreeState));
        }
        if (element.Action is { } action && !_actions.ContainsKey(action))
        {
            var method = _plugin.GetType().GetMethod(action, Type.EmptyTypes);
            if (method is null || method.IsStatic || (method.ReturnType != typeof(void) && !typeof(Task).IsAssignableFrom(method.ReturnType)))
            {
                throw new NotSupportedException($"Plugin view action must be a public parameterless void or Task method: {action}");
            }
            _actions.Add(action, method);
        }
        return element with { Children = [.. element.Children.Select(BindElement)] };
    }

    private void AddProperty(string? name)
    {
        if (name is null || _properties.ContainsKey(name))
        {
            return;
        }
        var property = _plugin.GetType().GetProperty(name, BindingFlags.Instance | BindingFlags.Public);
        if (property?.GetMethod is null || property.GetIndexParameters().Length != 0)
        {
            throw new InvalidDataException($"Plugin view binding cannot read {name}");
        }
        _properties.Add(name, property);
    }

    private void PropertyChanged(object? sender, PropertyChangedEventArgs change)
    {
        lock (_gate)
        {
            if (_disposed)
            {
                return;
            }
            try
            {
                Publish(change.PropertyName);
            }
            catch (Exception error)
            {
                Logger.Warn(error, "Cannot publish plugin view binding");
            }
        }
    }

    private void Publish(string? name)
    {
        var all = string.IsNullOrEmpty(name);
        var values = _properties.Where(property => all || property.Key == name)
            .ToDictionary(property => property.Key, property => Display(property.Value), StringComparer.Ordinal);
        foreach (var (id, (itemsProperty, selectedProperty)) in _selections)
        {
            if (all || itemsProperty.Name == name || selectedProperty.Name == name)
            {
                var items = Items(itemsProperty);
                var selected = Array.IndexOf(items, selectedProperty.GetValue(_plugin));
                values[id] = JsonSerializer.SerializeToElement(new ViewSelection(selected,
                    [.. items.Select(item => item?.ToString() ?? "")]), WireJson.Default.ViewSelection);
            }
        }
        if (values.Count > 0)
        {
            _application.ViewChanged(values);
        }
    }

    private object?[] Items(PropertyInfo property) =>
        (property.GetValue(_plugin) as IEnumerable)?.Cast<object?>().ToArray() ?? [];

    private JsonElement Display(PropertyInfo property) => JsonSerializer.SerializeToElement(property.GetValue(_plugin)?.ToString());

    public void Dispose()
    {
        lock (_gate)
        {
            _disposed = true;
            _plugin.PropertyChanged -= PropertyChanged;
        }
    }
}
