using System.Globalization;
using System.Text.Json.Serialization;
using System.Xml;
using System.Xml.Linq;

namespace Rfp.PluginHost;

internal sealed record ViewMarkup(string? Status, string? DefaultForeground,
    Dictionary<string, string> StatusForegrounds, ViewElement[] Toolbar, ViewElement[] Content);

internal sealed record ViewElement(string Kind)
{
    public ViewElement[] Children { get; init; } = [];
    public string? Orientation { get; init; }
    public string? Alignment { get; init; }
    public string? Text { get; init; }
    public string? Binding { get; init; }
    public string? VisibilityBinding { get; init; }
    public double? FontSize { get; init; }
    public bool Bold { get; init; }
    [JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingDefault)]
    public bool ThreeState { get; init; }
    public string? Action { get; init; }
    public string? ToolTip { get; init; }
    public double? Padding { get; init; }
    public string? Icon { get; init; }
    public double? Width { get; init; }
    public double? Height { get; init; }
    public double[]? Margin { get; init; }
    [JsonIgnore]
    public string? ItemsBinding { get; init; }
}

// Project WPF's declarative view into a data model. No WPF framework types are
// initialized in the native helper.
internal static class PluginViewMarkup
{
    internal static ViewMarkup Load(string path)
    {
        using var reader = XmlReader.Create(path, new XmlReaderSettings
        {
            DtdProcessing = DtdProcessing.Prohibit,
            MaxCharactersInDocument = 16 * 1024 * 1024,
        });
        var root = XDocument.Load(reader).Root;
        if (root is null || root.Name.LocalName != "PluginViewBase")
        {
            throw new InvalidDataException("The companion view must start with PluginViewBase");
        }

        var status = Binding(Read(root, "StatusContent"));
        var style = PropertyElements(root, "PluginViewBase.Style").SingleOrDefault();
        var defaultForeground = style is null ? null : StatusForeground(style);
        var foregrounds = new Dictionary<string, string>(StringComparer.Ordinal);
        if (style is not null)
        {
            foreach (var trigger in PropertyElements(style, "Style.Triggers"))
            {
                if (trigger.Name.LocalName != "DataTrigger" || Binding(Read(trigger, "Binding")) != status
                    || Read(trigger, "Value") is not { } value || StatusForeground(trigger) is not { } foreground)
                {
                    throw new NotSupportedException("Expected a status foreground data trigger");
                }
                foregrounds.Add(value, foreground);
            }
        }
        return new ViewMarkup(status, defaultForeground, foregrounds,
            [.. PropertyElements(root, "PluginViewBase.ToolBarContent").Select(element => ReadElement(element, 0))],
            [.. root.Elements().Where(element => !element.Name.LocalName.StartsWith("PluginViewBase.", StringComparison.Ordinal))
                               .Select(element => ReadElement(element, 0))]);
    }

    private static ViewElement ReadElement(XElement element, int depth)
    {
        if (depth >= 32)
        {
            throw new InvalidDataException("Plugin view contains too many nested controls");
        }
        return element.Name.LocalName switch
        {
            "StackPanel" => new ViewElement("stack")
            {
                Orientation = Read(element, "Orientation") ?? "Vertical",
                Alignment = Read(element, "HorizontalAlignment"),
                Children = [.. element.Elements().Select(child => ReadElement(child, depth + 1))],
            },
            "Label" when !element.HasElements => new ViewElement("text") { Text = Read(element, "Content") ?? element.Value },
            "ComboBox" when !element.HasElements => new ViewElement("select")
            {
                Binding = TwoWayBinding(Read(element, "SelectedItem"))
                    ?? throw new NotSupportedException("Plugin combo box requires a SelectedItem binding"),
                ItemsBinding = Binding(Read(element, "ItemsSource"))
                    ?? throw new NotSupportedException("Plugin combo box requires an ItemsSource binding"),
            },
            "TextBlock" when !element.HasElements => ReadText(element),
            "Button" => ReadButton(element, depth),
            "CheckBox" => ReadCheckBox(element, depth),
            "PackIcon" when !element.HasElements => new ViewElement("icon")
            {
                Icon = Read(element, "Kind") ?? throw new InvalidDataException("PackIcon has no Kind"),
                Width = Length(element, "Width"),
                Height = Length(element, "Height"),
            },
            _ => throw new NotSupportedException($"Unsupported plugin view control: {element.Name.LocalName}"),
        };
    }

    private static string? TwoWayBinding(string? expression) =>
        Binding(expression?.Replace(", Mode=TwoWay", "", StringComparison.Ordinal));

    private static ViewElement ReadText(XElement element)
    {
        var text = Read(element, "Text");
        var binding = Binding(text);
        var visibility = Read(element, "Visibility");
        if (visibility is not null
            && !visibility.EndsWith(", Converter={StaticResource NullableToVisibilityConverter}}", StringComparison.Ordinal))
        {
            throw new NotSupportedException("Unsupported plugin text visibility");
        }
        return new ViewElement("text")
        {
            Text = binding is null ? text ?? element.Value : null,
            Binding = binding,
            VisibilityBinding = Binding(visibility),
            Alignment = Read(element, "TextAlignment"),
            FontSize = Length(element, "FontSize"),
            Bold = Read(element, "FontWeight") == "Bold",
        };
    }

    private static ViewElement ReadButton(XElement element, int depth)
    {
        var action = Extension(Read(element, "Click"), "{s:Action ")
            ?? throw new NotSupportedException("Plugin button requires a Stylet action");
        return new ViewElement("button")
        {
            Action = action,
            ToolTip = Read(element, "ToolTip"),
            Padding = Length(element, "Padding"),
            Children = [.. element.Elements().Select(child => ReadElement(child, depth + 1))],
        };
    }

    private static ViewElement ReadCheckBox(XElement element, int depth)
    {
        var expression = Extension(Read(element, "IsChecked"), "{Binding ")
            ?? throw new NotSupportedException("Plugin checkbox requires an IsChecked binding");
        var mode = Read(element, "IsThreeState");
        var threeState = false;
        if (mode is not null && !bool.TryParse(mode, out threeState))
        {
            throw new NotSupportedException("Plugin checkbox IsThreeState requires a Boolean value");
        }
        return new ViewElement("checkbox")
        {
            Binding = CheckBoxBinding(expression),
            ThreeState = threeState,
            Text = Read(element, "Content"),
            ToolTip = Read(element, "ToolTip"),
            Children = [.. element.Elements().Select(child => ReadElement(child, depth + 1))],
        };
    }

    private static string CheckBoxBinding(string expression)
    {
        string? path = null;
        foreach (var member in expression.Split(',', StringSplitOptions.TrimEntries))
        {
            var parts = member.Split('=', 2, StringSplitOptions.TrimEntries);
            if (parts is ["Mode", "Default" or "TwoWay"]
                or ["UpdateSourceTrigger", "Default" or "PropertyChanged"])
            {
                continue;
            }
            var candidate = parts switch
            {
                [var positional] => positional,
                ["Path", var named] => named,
                _ => null,
            };
            if (path is not null || string.IsNullOrEmpty(candidate))
            {
                throw new NotSupportedException("Plugin checkbox requires a direct two-way IsChecked binding");
            }
            path = candidate;
        }
        return path ?? throw new NotSupportedException("Plugin checkbox binding has no property path");
    }

    private static string? StatusForeground(XElement element) =>
        Extension(
            element.Elements().SingleOrDefault(child =>
                child.Name.LocalName == "Setter" && Read(child, "Property") == "StatusForeground")
            ?.Attribute("Value")?.Value,
            "{DynamicResource ");

    private static IEnumerable<XElement> PropertyElements(XElement parent, string name) =>
        parent.Elements().Where(element => element.Name.LocalName == name)
            .SelectMany(element => element.Elements());

    private static string? Read(XElement element, string name) => element.Attribute(name)?.Value;

    private static string? Extension(string? value, string prefix) =>
        value is not null && value.StartsWith(prefix, StringComparison.Ordinal) && value.EndsWith('}')
            ? value[prefix.Length..^1].Trim()
            : null;

    private static string? Binding(string? value) =>
        Extension(value, "{Binding ")?.Split(',', 2)[0].Trim();

    private static double? Length(XElement element, string name)
    {
        if (Read(element, name) is not { } text)
        {
            return null;
        }
        if (double.TryParse(text, NumberStyles.Float, CultureInfo.InvariantCulture, out var length)
            && double.IsFinite(length) && length >= 0 && length <= float.MaxValue)
        {
            return length;
        }
        throw new InvalidDataException($"Invalid plugin view length for {name}");
    }
}
