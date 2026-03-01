// Generated from unchanged MIT upstream source (Yoooi); do not edit.
using System.Collections.Specialized;
using System.ComponentModel;
using System.IO;
using System.Reflection;
using System.Windows;
using MultiFunPlayer.Common;
using MultiFunPlayer.Script;
using Newtonsoft.Json;
using PropertyChanged;
using Stylet;

namespace MultiFunPlayer.MotionProvider;

internal sealed partial class MotionManagerOracle
{
    public IMotionProvider GetMotionProvider(DeviceAxis axis, string motionProviderName)
    {
        if (axis == null || motionProviderName == null)
            return null;

        var motionProviders = _motionProviders[axis];
        if (!motionProviders.TryGetValue(motionProviderName, out var motionProvider))
            return null;

        return motionProvider;
    }

    public T GetMotionProvider<T>(DeviceAxis axis) where T : class, IMotionProvider
        => GetMotionProvider(axis, _motionProviderNames[typeof(T)]) as T;

    public void Update(DeviceAxis axis, string motionProviderName, double deltaTime)
    {
        var motionProvider = GetMotionProvider(axis, motionProviderName);
        if (motionProvider == null)
            return;

        motionProvider.Update(deltaTime);
        _values[axis] = motionProvider.Value;
    }

    public double GetValue(DeviceAxis axis) => _values[axis];

}
