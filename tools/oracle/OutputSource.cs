// Generated from unchanged MIT upstream source (Yoooi); do not edit.
using MultiFunPlayer.Common;
using NLog;
using MultiFunPlayer.UI.Controls.ViewModels;

namespace MultiFunPlayer.OutputTarget
{
internal partial class OutputOracle
{
    protected double GetValue(DeviceAxis axis)
    {
        var value = _valueProvider.GetValue(axis);
        if (!double.IsFinite(value))
            return axis.DefaultValue;
        return value;
    }

    protected void GetValues(Dictionary<DeviceAxis, double> values, Func<double, double> coerceValue = null)
    {
        foreach (var axis in DeviceAxis.All)
        {
            var value = GetValue(axis);
            if (coerceValue != null)
                value = coerceValue(value);

            var settings = AxisSettings[axis];
            values[axis] = MathUtils.Lerp(settings.Minimum, settings.Maximum, value);
        }
    }

internal void Fixed(OutputSerialBoundary serialPort, TCodeThreadFixedUpdateContext context, double elapsed)
{
                    var values = context.SendDirtyValuesOnly ? currentValues.Where(x => DeviceAxis.IsValueDirty(x.Value, lastSentValues[x.Key])) : currentValues;
                    values = values.Where(x => AxisSettings[x.Key].Enabled);

                    var commands = context.OffloadElapsedTime ? DeviceAxis.ToString(values) : DeviceAxis.ToString(values, elapsed * 1000);
                    if (serialPort.IsOpen && !string.IsNullOrWhiteSpace(commands))
                    {
                        Logger.Trace("Sending \"{0}\" to \"{1}\"", commands.Trim(), SelectedSerialPortDeviceId);

                        serialPort.Write(commands);
                        lastSentValues.Merge(values);
                    }
}
internal void Polled(OutputSerialBoundary serialPort, DeviceAxis axis, DeviceAxisValueEvent axisEvent)
{
                    var settings = AxisSettings[axis];
                    if (!settings.Enabled)
                        return;
                    if (!double.IsFinite(axisEvent.TargetValue))
                        return;

                    var value = MathUtils.Lerp(settings.Minimum, settings.Maximum, axisEvent.TargetValue);
                    var duration = axisEvent.Duration;

                    var command = DeviceAxis.ToString(axis, value, duration * 1000);
                    if (serialPort.IsOpen && !string.IsNullOrWhiteSpace(command))
                    {
                        Logger.Trace("Sending \"{0}\" to \"{1}\"", command, SelectedSerialPortDeviceId);

                        serialPort.Write($"{command}\n");
                    }
}
}
}
namespace MultiFunPlayer.Common
{
internal static class OutputMergeOracle
{
    public static void Merge<TKey, TValue>(this IDictionary<TKey, TValue> dictionary, IEnumerable<KeyValuePair<TKey, TValue>> other)
    {
        foreach (var (key, value) in other)
            dictionary[key] = value;
    }

}
}
