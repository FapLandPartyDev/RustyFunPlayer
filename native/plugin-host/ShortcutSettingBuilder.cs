using Rfp.PluginHost;

#pragma warning disable IDE0130 // Existing plugin sources bind this namespace.
namespace MultiFunPlayer.Shortcut;

/// <summary>Configures the user-editable argument of a registered action.</summary>
public interface IShortcutSettingBuilder<T>
{
    /// <summary>Sets the initial value of a new action binding.</summary>
    IShortcutSettingBuilder<T> WithDefaultValue(T value);

    /// <summary>Sets a factory for the initial value.</summary>
    IShortcutSettingBuilder<T> WithDefaultValue(Func<T> defaultValueFactory);

    /// <summary>Sets the visible field label.</summary>
    IShortcutSettingBuilder<T> WithLabel(string label);

    /// <summary>Sets the field help text.</summary>
    IShortcutSettingBuilder<T> WithDescription(string description);

    /// <summary>Configures the bounds, step, and visible format of a numeric field.</summary>
    IShortcutSettingBuilder<T> AsNumericUpDown(double minimum = double.MinValue, double maximum = double.MaxValue,
        double interval = 1, string? stringFormat = null);
}

internal sealed class ShortcutSettingBuilder<T> : IShortcutSettingBuilder<T>
{
    private Func<T>? _defaultValue;
    private string? _label;
    private string? _description;
    private (double Minimum, double Maximum, double Interval, string? Format) _number =
        (double.MinValue, double.MaxValue, 1, null);

    public IShortcutSettingBuilder<T> WithDefaultValue(T value) => WithDefaultValue(() => value);

    public IShortcutSettingBuilder<T> WithDefaultValue(Func<T> defaultValueFactory)
    {
        ArgumentNullException.ThrowIfNull(defaultValueFactory);
        _defaultValue = defaultValueFactory;
        return this;
    }

    public IShortcutSettingBuilder<T> WithLabel(string label)
    {
        _label = label;
        return this;
    }

    public IShortcutSettingBuilder<T> WithDescription(string description)
    {
        _description = description;
        return this;
    }

    public IShortcutSettingBuilder<T> AsNumericUpDown(double minimum, double maximum, double interval, string? stringFormat)
    {
        if (!double.IsFinite(minimum) || !double.IsFinite(maximum) || minimum > maximum)
        {
            throw new ArgumentException("Expected finite numeric action bounds in increasing order");
        }
        if (!double.IsFinite(interval) || interval <= 0)
        {
            throw new ArgumentOutOfRangeException(nameof(interval));
        }
        _number = (minimum, maximum, interval, stringFormat);
        return this;
    }

    internal (NumericActionSetting Setting, Func<double, T> Convert) Build()
    {
        var (minimum, maximum, interval, format) = _number;
        Func<double, T> convert;
        if (typeof(T) == typeof(double))
        {
            convert = value => (T)(object)value;
        }
        else if (typeof(T) == typeof(int))
        {
            minimum = Math.Max(minimum, int.MinValue);
            maximum = Math.Min(maximum, int.MaxValue);
            format ??= "{0:F0}";
            convert = value => (T)(object)Convert.ToInt32(value);
        }
        else
        {
            throw new NotSupportedException($"Shortcut action argument type {typeof(T).Name} has no native editor");
        }
        var value = _defaultValue is null ? 0 : Convert.ToDouble(_defaultValue(), System.Globalization.CultureInfo.InvariantCulture);
        if (!double.IsFinite(value))
        {
            throw new InvalidOperationException("Expected a finite shortcut action default");
        }
        var coerced = Convert.ToDouble(convert(Math.Clamp(value, minimum, maximum)), System.Globalization.CultureInfo.InvariantCulture);
        return (new NumericActionSetting(_label, _description, coerced, minimum, maximum, interval, format), convert);
    }
}
