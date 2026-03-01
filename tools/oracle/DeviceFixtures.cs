using System.Collections.Immutable;
using System.Globalization;
using System.Reflection;
using MultiFunPlayer.Common;

internal static class DeviceFixtures
{
    private static string Bits(double value) => BitConverter.DoubleToUInt64Bits(value).ToString("x16", CultureInfo.InvariantCulture);

    private static object Snapshot(DeviceSettings device) => new
    {
        device.Name, device.IsDefault, device.OutputPrecision,
        Axes = device.Axes?.Select(axis => axis == null ? null : new
        {
            axis.Name, axis.FriendlyName, FunscriptNames = axis.FunscriptNames?.ToArray(),
            DefaultValue = Bits(axis.DefaultValue), axis.Enabled
        }).ToArray()
    };

    private static object Defaults(DeviceAxis axis)
    {
        var settings = new MultiFunPlayer.UI.Controls.ViewModels.AxisSettings(axis);
        return new {
            SmartLimitTarget = Bits(settings.SmartLimitTargetValue),
            AutoHomeTarget = Bits(settings.AutoHomeTargetValue),
            AutoHomeDelay = Bits(settings.AutoHomeDelay),
            AutoHomeDuration = Bits(settings.AutoHomeDuration),
            UpdateWithoutScript = settings.UpdateMotionProviderWithoutScript,
            UpdateWithAxis = settings.UpdateMotionProviderWithAxis?.Name,
            SelectedProvider = settings.SelectedMotionProvider
        };
    }

    internal static object Generate()
    {
        var presets = DeviceSettings.DefaultDevices.Select(Snapshot).ToArray();
        var clones = DeviceSettings.DefaultDevices.Select(original =>
        {
            var clone = original.Clone("native custom");
            var before = Snapshot(clone);
            var independent = !ReferenceEquals(clone.Axes, original.Axes)
                && clone.Axes.Zip(original.Axes).All(pair => !ReferenceEquals(pair.First, pair.Second)
                    && !ReferenceEquals(pair.First.FunscriptNames, pair.Second.FunscriptNames));
            clone.Axes[0].FriendlyName = "Changed";
            clone.Axes[0].FunscriptNames.Add("custom-alias");
            clone.Axes[0].DefaultValue = -.25;
            clone.Axes[0].Enabled = false;
            clone.Axes.RemoveAt(clone.Axes.Count - 1);
            return new { Before = before, Independent = independent, After = Snapshot(clone), Original = Snapshot(original) };
        }).ToArray();
        var defaults = Snapshot(new DeviceSettings());
        var axisDefaults = Snapshot(new DeviceSettings { Axes = [new DeviceAxisSettings()] });

        List<string> names = [null, "", "L0", "L0\n", "L0\r\n", "L0\n\n", "l0", "L00", " L0", "L0 ", "R2\n", "V0\n", "K0", "İ0", "L٠", "L０", "\0L0", "L0\0"];
        foreach (var letter in Enumerable.Range('A', 26))
        foreach (var digit in Enumerable.Range('0', 10))
        foreach (var suffix in new[] { "", "\n", "\r", "\r\n", "\u0085", "\u2028", "\0" })
            names.Add($"{(char)letter}{(char)digit}{suffix}");
        var nameCases = names.Select(name => Initialize(new DeviceSettings
        {
            Name = "name probe", OutputPrecision = 4,
            Axes = [new DeviceAxisSettings { Name = name, Enabled = true, FriendlyName = "Probe", DefaultValue = .375, FunscriptNames = ["alias", null] }]
        })).ToArray();
        var configurations = new[]
        {
            new DeviceSettings { Axes = [] },
            new DeviceSettings { Axes = [new DeviceAxisSettings { Name = null, Enabled = false }] },
            new DeviceSettings { Axes = [null] },
            new DeviceSettings { Axes = null },
            new DeviceSettings { OutputPrecision = -1, Axes = [] },
            new DeviceSettings { Axes = [new() { Name = "L0", Enabled = true }, new() { Name = "L0", Enabled = true, DefaultValue = 1 }, new() { Name = "L0\n", Enabled = true }] },
            new DeviceSettings { Axes = [new() { Name = "l0", Enabled = true }, new() { Name = "L0", Enabled = true }, new() { Name = "R0", Enabled = false }] },
            new DeviceSettings { Axes = [new() { Name = "R0", Enabled = true, FunscriptNames = null }] },
            new DeviceSettings { Axes = [new() { Name = "L0\n", Enabled = true }, new() { Name = "R0", Enabled = true }, new() { Name = "V0\n", Enabled = true }] },
            new DeviceSettings { Axes = [new() { Name = "L0", Enabled = true }, new() { Name = "R0\n", Enabled = true }, new() { Name = "R0", Enabled = true }] },
        }.Concat(DeviceSettings.DefaultDevices).Select(Initialize).ToArray();
        var cloneErrors = new[]
        {
            new DeviceSettings { Axes = null },
            new DeviceSettings { Axes = [null] },
            new DeviceSettings { Axes = [new() { FunscriptNames = null }] },
            new DeviceSettings { Axes = [new() { FunscriptNames = [null] }] },
        }.Select(device =>
        {
            string error = null;
            object result = null;
            try { result = Snapshot(device.Clone(null)); }
            catch (Exception exception) { error = exception.GetType().Name; }
            return new { Input = Snapshot(device), Result = result, Error = error };
        }).ToArray();
        return new { Defaults = defaults, AxisDefaults = axisDefaults, Presets = presets, Clones = clones, Names = nameCases, Configurations = configurations, CloneErrors = cloneErrors };
    }

    private static object Initialize(DeviceSettings device)
    {
        // Reset only fixture-global state between independent startup cases.
        // Both initial and repeated initialization call the unchanged original method.
        const BindingFlags flags = BindingFlags.Static | BindingFlags.NonPublic;
        foreach (var field in new[] { "_count", "_outputMaximum" })
            typeof(DeviceAxis).GetField(field, flags).SetValue(null, 0);
        foreach (var field in new[] { "_outputFormat", "_axisNameMap" })
            typeof(DeviceAxis).GetField(field, flags).SetValue(null, null);
        typeof(DeviceAxis).GetProperty("All").SetValue(null, default(ImmutableArray<DeviceAxis>));
        string error = null;
        object[] axes = null;
        try
        {
            DeviceAxis.InitializeFromDevice(device);
            axes = DeviceAxis.All.Select(axis => (object)new
            {
                axis.Name, axis.FriendlyName, DefaultValue = Bits(axis.DefaultValue),
                FunscriptNames = axis.FunscriptNames?.ToArray(),
                Settings = Defaults(axis),
                Wire = DeviceAxis.ToString(axis, .5), Parsed = ReferenceEquals(axis, DeviceAxis.Parse(axis.Name))
            }).ToArray();
        }
        catch (Exception exception) { error = exception.GetType().Name; }
        string repeatedError = null;
        try { DeviceAxis.InitializeFromDevice(DeviceSettings.DefaultDevices[1]); }
        catch (Exception exception) { repeatedError = exception.GetType().Name; }
        return new { Input = Snapshot(device), Axes = axes, Error = error, RepeatedError = repeatedError };
    }
}
