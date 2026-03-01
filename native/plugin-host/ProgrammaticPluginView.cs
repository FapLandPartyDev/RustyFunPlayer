using System.Globalization;
using System.Text.Json;
using System.Windows;
using System.Windows.Controls;
using MultiFunPlayer.Plugin;

namespace Rfp.PluginHost;

internal sealed class ProgrammaticPluginView : IDisposable
{
    private readonly ApplicationCalls _application;
    private readonly Dictionary<string, Control> _controls = new(StringComparer.Ordinal);
    private readonly Dictionary<string, JsonElement> _values = new(StringComparer.Ordinal);
    private bool _started;

    internal ProgrammaticPluginView(PluginViewBase root, ApplicationCalls application)
    {
        _application = application;
        var toolbar = ProjectContent(root.ToolBarContent, 0);
        var content = ProjectContent(root.Content, 0);
        var status = root.StatusContent is null ? null : "status";
        if (status is not null)
        {
            _values[status] = JsonSerializer.SerializeToElement(root.StatusContent?.ToString());
        }
        Markup = new ViewMarkup(status, null, [], toolbar, content);
    }

    internal ViewMarkup Markup { get; }

    internal void Start()
    {
        foreach (var (id, control) in _controls)
        {
            control.Changed = () => control.Element.Dispatcher.Invoke(() => Update(id, control.Element));
            control.Element.Changed += control.Changed;
            _values[id] = Read(control.Element);
        }
        _started = true;
        _application.ViewChanged(_values);
    }

    internal bool Invoke(string id)
    {
        if (_controls.GetValueOrDefault(id)?.Element is not Button { IsEnabled: true } button)
        {
            return false;
        }
        button.RaiseClick();
        return true;
    }

    internal bool ToggleCheckBox(string id)
    {
        if (_controls.GetValueOrDefault(id)?.Element is not CheckBox { IsEnabled: true } box)
        {
            return false;
        }
        box.Toggle();
        return true;
    }

    internal bool SetValue(string id, JsonElement value)
    {
        switch (_controls.GetValueOrDefault(id)?.Element)
        {
            case ComboBox { IsEnabled: true } combo when value.TryGetInt32(out var index)
                && index >= -1 && index < combo.Items.Count:
                combo.SelectedIndex = index;
                return true;
            case Slider { IsEnabled: true } slider when value.TryGetDouble(out var position) && double.IsFinite(position):
                slider.MoveTo(position);
                return true;
            default:
                return false;
        }
    }

    private void Update(string id, FrameworkElement element)
    {
        var value = Read(element);
        if (_started && !JsonElement.DeepEquals(value, _values[id]))
        {
            _values[id] = value;
            _application.ViewChanged(new Dictionary<string, JsonElement>(StringComparer.Ordinal) { [id] = value });
        }
    }

    private static JsonElement Read(FrameworkElement element) => element switch
    {
        CheckBox box => JsonSerializer.SerializeToElement(box.IsChecked?.ToString()),
        TextBlock text => JsonSerializer.SerializeToElement(text.Text),
        Slider slider => JsonSerializer.SerializeToElement(new ViewRange(slider.Minimum, slider.Maximum,
            slider.Value, slider.IsSnapToTickEnabled ? slider.TickFrequency : 0), WireJson.Default.ViewRange),
        ComboBox combo => JsonSerializer.SerializeToElement(new ViewSelection(combo.SelectedIndex,
            [.. combo.Items.Select(item => item?.ToString() ?? "")]), WireJson.Default.ViewSelection),
        _ => JsonSerializer.SerializeToElement<string?>(null),
    };

    private ViewElement[] ProjectContent(object? content, int depth) => content switch
    {
        null => [],
        FrameworkElement control => [Project(control, depth)],
        UIElement control => throw new NotSupportedException($"Unsupported plugin view control: {control.GetType().FullName}"),
        _ => [new ViewElement("text") { Text = content.ToString() }],
    };

    private ViewElement Project(FrameworkElement element, int depth)
    {
        if (depth >= 32)
        {
            throw new InvalidDataException("Plugin view contains too many nested controls");
        }
        var id = _controls.Count.ToString(CultureInfo.InvariantCulture);
        _controls.Add(id, new Control(element));
        var projected = element switch
        {
            StackPanel stack => new ViewElement("stack")
            {
                Orientation = stack.Orientation.ToString(),
                Children = [.. stack.Children.SelectMany(child => ProjectContent(child, depth + 1))],
            },
            TextBlock text => new ViewElement("text") { Binding = id, FontSize = text.FontSize },
            Button button => new ViewElement("button")
            { Action = id, Children = ProjectContent(button.Content, depth + 1) },
            CheckBox box => new ViewElement("checkbox")
            { Binding = id, ThreeState = box.IsThreeState, Children = ProjectContent(box.Content, depth + 1) },
            Slider => new ViewElement("slider") { Binding = id },
            ComboBox => new ViewElement("select") { Binding = id },
            _ => throw new NotSupportedException($"Unsupported plugin view control: {element.GetType().FullName}"),
        };
        return projected with
        {
            Width = double.IsFinite(element.Width) ? element.Width : null,
            Height = double.IsFinite(element.Height) ? element.Height : null,
            Margin = element.Margin == default ? null : [element.Margin.Left, element.Margin.Top, element.Margin.Right, element.Margin.Bottom],
            Alignment = element.HorizontalAlignment.ToString(),
            ToolTip = element.ToolTip?.ToString(),
        };
    }

    public void Dispose()
    {
        _started = false;
        foreach (var control in _controls.Values)
        {
            control.Element.Changed -= control.Changed;
        }
    }

    private sealed record Control(FrameworkElement Element)
    {
        internal Action? Changed { get; set; }
    }
}

internal sealed record ViewSelection(int Index, string[] Items);
internal sealed record ViewRange(double Minimum, double Maximum, double Value, double Step);
internal sealed record ViewInput(string Binding, JsonElement Value);
